//! Static MATRIXPALETTE draw assembly for the verified rigid car subset.
use crate::{Result, fail, mesh::Mesh, pssg::Tree, range};
use std::collections::BTreeMap;

#[derive(Debug, Clone)]
pub struct Draw<'a> {
    pub id: &'a [u8],
    pub joint: &'a [u8],
    pub material: &'a [u8],
    pub source: usize,
    pub prototype: Option<&'a [u8]>,
    pub vertices: std::ops::Range<usize>,
    pub indices: Vec<u16>,
    /// File order is four rows; row-vector affine translation at 12..15.
    pub transform: [f32; 16],
}

pub fn transform_point(matrix: &[f32; 16], point: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|axis| {
        point[0] * matrix[axis]
            + point[1] * matrix[4 + axis]
            + point[2] * matrix[8 + axis]
            + matrix[12 + axis]
    })
}

/// Row-vector composition: a point traverses child first, then parent.
pub fn compose(child: &[f32; 16], parent: &[f32; 16]) -> [f32; 16] {
    std::array::from_fn(|i| {
        (0..4)
            .map(|k| child[(i / 4) * 4 + k] * parent[k * 4 + i % 4])
            .sum()
    })
}
const IDENTITY: [f32; 16] = [
    1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.,
];

/// Baked, axis-aligned authored box in the PSSG package's model frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AuthoredBounds {
    min: [f32; 3],
    max: [f32; 3],
}

impl AuthoredBounds {
    pub fn corners(self) -> [[f32; 3]; 8] {
        std::array::from_fn(|i| {
            std::array::from_fn(|axis| {
                if i & (1 << axis) == 0 { self.min[axis] } else { self.max[axis] }
            })
        })
    }

    pub fn union(self, other: Self) -> Self {
        Self {
            min: std::array::from_fn(|i| self.min[i].min(other.min[i])),
            max: std::array::from_fn(|i| self.max[i].max(other.max[i])),
        }
    }
}

/// Bake node-local boxes through their hierarchy (0xBA0FF0, 0x8FF1E0,
/// 0x8FFF30). Geometry and LOD draw selection play no part in this traversal.
pub fn read_authored_bounds(tree: &Tree<'_>) -> Result<Option<AuthoredBounds>> {
    read_authored_bounds_with(tree, |_, _| {})
}

/// Also report each box's owning node and baked model-space endpoints. The
/// cockpit loader uses exact exterior active-node IDs from its XML.
pub fn read_authored_bounds_with(
    tree: &Tree<'_>,
    mut keep_node: impl FnMut(usize, AuthoredBounds),
) -> Result<Option<AuthoredBounds>> {
    let mut bounds: Option<AuthoredBounds> = None;
    for (i, node) in tree.nodes.iter().enumerate() {
        if tree.name(i) != b"BOUNDINGBOX" {
            continue;
        }
        let Some(data) = node.data.filter(|data| data.len() == 24) else {
            return fail(node.offset, "expected six-float authored bounds");
        };
        let values = data.as_chunks::<4>().0;
        let min = std::array::from_fn(|axis| f32::from_be_bytes(values[axis]));
        let max = std::array::from_fn(|axis| f32::from_be_bytes(values[axis + 3]));
        if (0..3).any(|axis| !min[axis].is_finite() || !max[axis].is_finite() || min[axis] > max[axis]) {
            return fail(node.offset, "invalid authored bounds");
        }
        let Some(owner) = node.parent else {
            return fail(node.offset, "authored bounds have no owning node");
        };
        let mut transform = IDENTITY;
        let mut ancestor = Some(owner);
        while let Some(parent) = ancestor {
            let owner = &tree.nodes[parent];
            let mut transforms = owner
                .children
                .iter()
                .copied()
                .filter(|&j| tree.name(j) == b"TRANSFORM");
            if let Some(first) = transforms.next() {
                if transforms.next().is_some() {
                    return fail(owner.offset, "duplicate authored bounds transform");
                }
                let t = &tree.nodes[first];
                transform = compose(
                    &transform,
                    &decode_matrix(t.data.unwrap_or_default(), t.offset)?,
                );
            }
            ancestor = owner.parent;
        }
        let corners = (AuthoredBounds { min, max }).corners().map(|p| transform_point(&transform, p));
        if !corners.iter().flatten().all(|v| v.is_finite()) {
            return fail(node.offset, "nonfinite transformed authored bounds");
        }
        let first = AuthoredBounds { min: corners[0], max: corners[0] };
        let baked = corners[1..].iter().fold(first, |b, &p| b.union(AuthoredBounds { min: p, max: p }));
        keep_node(owner, baked);
        bounds = Some(bounds.map_or(baked, |previous| previous.union(baked)));
    }
    Ok(bounds)
}

#[cfg(test)]
mod authored_bounds_tests {
    use super::*;

    #[test]
    #[ignore = "requires GRID_GAME_ROOT"]
    fn authored_bounds_union_keeps_other_model_low_lod_and_independent_cockpit() {
        let root = std::path::PathBuf::from(std::env::var("GRID_GAME_ROOT").unwrap());
        let read = |file: &str| {
            let bytes = crate::game_fs::read(root.join(file)).unwrap();
            read_authored_bounds(&crate::pssg::read_tree(&bytes).unwrap())
                .unwrap()
                .unwrap()
        };
        let high = read("cars/bmw/bmw_highLOD.pssg");
        let low = read("cars/bmw/bmw_lowLOD.pssg");
        let all = high.union(low);
        let cockpit = read("interiors/bmw/int_bmw.pssg");
        // Independent installed-package census; the low-only nonzero extent
        // must survive even when LOD0 supplies the presentation geometry.
        assert!((all.min[1] - -1.267_894_1).abs() < 2e-6);
        assert!((all.max[2] - 2.264_241_8).abs() < 2e-6);
        assert!(all.min[1] < high.min[1] - 1.2);
        assert!((cockpit.max[2] - 1.188_305_9).abs() < 2e-6);
        assert_ne!(cockpit, all);
    }
}

/// Whole-source static instances, separate from the car palette subset.
pub fn read_static_draws<'a>(tree: &Tree<'a>, meshes: &[Mesh<'a>]) -> Result<Vec<Draw<'a>>> {
    read_scene_draws(tree, meshes, Subset::Static, None)
}
/// Conservative empty-package admission for OPTIONAL static supplements only.
/// Required geometry readers stay strict. Unknown content takes their normal
/// validation path; it is never reclassified from an error into an empty scene.
/// This authored metadata-only subset is not a universal PSSG schema claim.
pub fn is_empty_optional_static_package(tree: &Tree<'_>) -> Result<bool> {
    for (i, n) in tree.nodes.iter().enumerate() {
        let attributes: &[&[u8]] = match tree.name(i) {
            b"ROOT" | b"PSSGDATABASE" => &[b"creator", b"creationMachine", b"creationDate", b"scale", b"up"],
            b"LIBRARY" => &[b"type"],
            b"ROOTNODE" | b"NODE" => &[b"id", b"nickname", b"stopTraversal"],
            b"TRANSFORM" | b"BOUNDINGBOX" => &[],
            _ => return Ok(false),
        };
        for a in &n.attributes {
            let Some(name) = tree.framing.schema.iter().flat_map(|e| &e.attributes)
                .find(|d| d.id == a.id).map(|d| d.name) else {
                return Ok(false);
            };
            if !attributes.contains(&name) {
                return Ok(false);
            }
            // Type eligibility is checked without propagating malformed metadata:
            // later unsupported content must still delegate unchanged.
            if name == b"type" && tree.string(i, name).is_ok_and(|v| v != b"NODE") {
                return Ok(false);
            }
        }
    }
    // Only the FULLY eligible metadata-only subset gets extra validation.
    for (i, n) in tree.nodes.iter().enumerate() {
        for a in &n.attributes {
            let name = tree.framing.schema.iter().flat_map(|e| &e.attributes)
                .find(|d| d.id == a.id).unwrap().name;
            match name {
                b"scale" | b"up" => {
                    let data = tree.attribute(i, name)?;
                    if data.len() != 12 || data.as_chunks::<4>().0.iter()
                        .any(|b| !f32::from_be_bytes(*b).is_finite()) {
                        return fail(n.offset, "invalid empty-package vector metadata");
                    }
                }
                b"stopTraversal" => {
                    if tree.integer(i, name)? > 1 {
                        return fail(n.offset, "invalid empty-package traversal flag");
                    }
                }
                _ => {
                    tree.string(i, name)?;
                }
            }
        }
    }
    let mut roots = 0;
    for (i, n) in tree.nodes.iter().enumerate() {
        let parent = n.parent.map(|p| tree.name(p));
        match tree.name(i) {
            b"ROOT" | b"PSSGDATABASE" if i == 0 && parent.is_none() => {}
            b"LIBRARY" if matches!(parent, Some(b"ROOT" | b"PSSGDATABASE")) => {}
            b"ROOTNODE" | b"NODE" => {
                let rooted = tree.name(i) == b"ROOTNODE";
                if !(if rooted {
                    matches!(parent, Some(b"ROOT" | b"PSSGDATABASE" | b"LIBRARY"))
                } else {
                    matches!(parent, Some(b"ROOTNODE" | b"NODE"))
                }) {
                    return fail(n.offset, "invalid empty-package scene hierarchy");
                }
                roots += usize::from(rooted);
                tree.string(i, b"id")?;
                node_matrix(tree, i)?;
                if n.children.iter().filter(|&&c| tree.name(c) == b"BOUNDINGBOX").count() > 1 {
                    return fail(n.offset, "duplicate empty-package bounding box");
                }
            }
            b"TRANSFORM" if matches!(parent, Some(b"ROOTNODE" | b"NODE")) => {
                // node_matrix checks exactly one finite affine local transform.
            }
            b"BOUNDINGBOX" if matches!(parent, Some(b"ROOTNODE" | b"NODE")) => {
                let data = n.data.ok_or(crate::Error { offset: n.offset, message: "empty-package bounds absent" })?;
                if data.len() != 24 {
                    return fail(n.offset, "empty-package bounds must be six floats");
                }
                let bounds: [f32; 6] = std::array::from_fn(|j|
                    f32::from_be_bytes(data[j * 4..j * 4 + 4].try_into().unwrap()));
                if bounds.iter().any(|v| !v.is_finite()) || (0..3).any(|j| bounds[j] > bounds[j + 3]) {
                    return fail(n.offset, "invalid empty-package bounds");
                }
            }
            _ => return fail(n.offset, "invalid empty-package metadata ancestry"),
        }
    }
    if roots == 0 {
        return fail(0, "empty optional package lacks a scene root");
    }
    Ok(true)
}

/// Object-library closest LOD: direct children of LODVISIBLERENDERNODE only.
/// Lower LOD lists and physics/damage branches remain unselected.
pub fn read_object_draws<'a>(tree: &Tree<'a>, meshes: &[Mesh<'a>]) -> Result<Vec<Draw<'a>>> {
    read_scene_draws(tree, meshes, Subset::Closest, None)
}
/// Every object-library level with its number (docs/TRACK_LOD.md): level 0 is
/// the direct children of LODVISIBLERENDERNODE, levels 1 and 2 the
/// LODRENDERINSTANCELISTs of its LODRENDERINSTANCES in file order. Physics and
/// damage branches remain unselected.
pub fn read_object_level_draws<'a>(
    tree: &Tree<'a>,
    meshes: &[Mesh<'a>],
) -> Result<Vec<(u8, Draw<'a>)>> {
    let context = Context::new(tree, meshes)?;
    let mut result = Vec::new();
    for i in 0..tree.nodes.len() {
        if tree.name(i) != b"RENDERSTREAMINSTANCE" {
            continue;
        }
        let Some(draw) = instance_draw(tree, meshes, &context, i, Subset::Levels, None)? else {
            continue;
        };
        let parent = tree.nodes[i].parent.expect("checked by instance_draw");
        let level = if tree.name(parent) == b"LODRENDERINSTANCELIST" {
            let lists = tree.nodes[parent].parent.expect("list parent checked");
            1 + tree.nodes[lists]
                .children
                .iter()
                .filter(|&&c| tree.name(c) == b"LODRENDERINSTANCELIST")
                .position(|&c| c == parent)
                .expect("list among its parent's children") as u8
        } else {
            0
        };
        result.push((level, draw));
    }
    if result.is_empty() {
        return fail(0, "no supported static draws");
    }
    Ok(result)
}
/// The id of the ROOTNODE that encloses the first node named `id`, if any.
/// An entity's startup renderable can be an anchor NODE without draws (the
/// object's `<name>_default` state); its object's intact geometry is the
/// enclosing ROOTNODE's level-of-detail render node (Washington's
/// `armco_main_section_default` in `armco_main_section Root`, Donington's
/// `dcushion_green_a01_default_01` in `cushion_blue Root`).
pub fn enclosing_root<'a>(tree: &Tree<'a>, id: &[u8]) -> Option<&'a [u8]> {
    let node = (0..tree.nodes.len()).find(|&i| tree.string(i, b"id").is_ok_and(|v| v == id))?;
    let mut ancestor = tree.nodes[node].parent;
    while let Some(a) = ancestor {
        if tree.name(a) == b"ROOTNODE" {
            return tree.string(a, b"id").ok();
        }
        ancestor = tree.nodes[a].parent;
    }
    None
}

/// Ordinary draws under an exact renderable NODE; exclude other template states.
pub fn read_renderable_draws<'a>(
    tree: &Tree<'a>,
    meshes: &[Mesh<'a>],
    id: &[u8],
) -> Result<Vec<Draw<'a>>> {
    Renderables::new(tree, meshes)?.draws(id)
}

/// [`read_renderable_draws`] for many ids of one tree: the source, shader and
/// node-id tables are built once, and each id walks only its own subtree
/// (F445: the Nurburgring's 11,962 breakable pieces scanned the whole object
/// library each, minutes of black screen before a race on the phone). Same
/// draws, order and errors as one call per id.
pub struct Renderables<'t, 'a> {
    tree: &'t Tree<'a>,
    meshes: &'t [Mesh<'a>],
    context: Context<'a>,
    nodes: std::collections::HashMap<&'a [u8], Vec<usize>>,
    /// BUNDLENODE ids: the damage renderables of tyre walls, Armco sections
    /// and flags ([`Self::draws_in`] roots).
    bundles: std::collections::HashMap<&'a [u8], Vec<usize>>,
    skeletons: std::collections::HashMap<&'a [u8], usize>,
    /// NODE ids with the exporter's `!N` suffix for a repeated name, by the
    /// name before it (Le Mans' blue and yellow tyre walls name their tyres
    /// `tyre01_obj_01!0`; the entity data names `tyre01_obj_01`).
    suffixed: std::collections::HashMap<&'a [u8], Vec<usize>>,
}

impl<'t, 'a> Renderables<'t, 'a> {
    pub fn new(tree: &'t Tree<'a>, meshes: &'t [Mesh<'a>]) -> Result<Self> {
        let mut nodes: std::collections::HashMap<&'a [u8], Vec<usize>> = Default::default();
        let mut bundles: std::collections::HashMap<&'a [u8], Vec<usize>> = Default::default();
        let mut skeletons = std::collections::HashMap::new();
        let mut suffixed: std::collections::HashMap<&'a [u8], Vec<usize>> = Default::default();
        for i in 0..tree.nodes.len() {
            if tree.name(i) == b"NODE"
                && let Ok(name) = tree.string(i, b"id")
                && let Some(at) = name.iter().rposition(|&c| c == b'!')
                && at > 0
                && name[at + 1..].iter().all(u8::is_ascii_digit)
            {
                suffixed.entry(&name[..at]).or_default().push(i);
            }
            if tree.name(i) == b"SKELETON"
                && let Ok(name) = tree.string(i, b"id")
            {
                skeletons.insert(name, i);
            }
            let index = match tree.name(i) {
                b"NODE" => &mut nodes,
                b"BUNDLENODE" => &mut bundles,
                _ => continue,
            };
            if let Ok(name) = tree.string(i, b"id") {
                index.entry(name).or_default().push(i);
            }
        }
        Ok(Self {
            tree,
            meshes,
            context: Context::new(tree, meshes)?,
            nodes,
            bundles,
            skeletons,
            suffixed,
        })
    }

    /// Ordinary draws under the one NODE named `id`.
    pub fn draws(&self, id: &[u8]) -> Result<Vec<Draw<'a>>> {
        let selected = match self.nodes.get(id).map(Vec::as_slice) {
            Some([one]) => *one,
            _ => return fail(0, "expected one selected renderable node"),
        };
        // Descendants in index order: the instances whose ancestor chain
        // holds `selected`, as the whole-tree scan visits them.
        let mut instances = Vec::new();
        let mut stack = self.tree.nodes[selected].children.clone();
        while let Some(n) = stack.pop() {
            if self.tree.name(n) == b"RENDERSTREAMINSTANCE" {
                instances.push(n);
            }
            stack.extend_from_slice(&self.tree.nodes[n].children);
        }
        instances.sort_unstable();
        let mut result = Vec::new();
        for i in instances {
            if let Some(draw) = instance_draw(
                self.tree,
                self.meshes,
                &self.context,
                i,
                Subset::Static,
                Some(selected),
            )? {
                result.push(draw);
            }
        }
        Ok(result)
    }

    /// Draws under the NODE `node`, placed in the frame of its ancestor NODE
    /// or BUNDLENODE `root` (`node` may carry the exporter's `!N` suffix): the transforms of `node` and of every node between it and
    /// `root` (inclusive) are composed. [`Self::draws`] stops at the selected
    /// node, so a sub-node's draws (a breakable piece's body anchor inside
    /// its damage renderable) lacked the transforms above it. `node` must be
    /// the one NODE of that id under `root`; other renderables may reuse the
    /// id (Nürburgring tyre walls name their tyres `tyre01_obj_01` and on).
    pub fn draws_in(&self, root: &[u8], node: &[u8]) -> Result<Vec<Draw<'a>>> {
        let root = self.root(root)?;
        let node = self.anchor(root, node)?;
        let mut instances = Vec::new();
        let mut stack = self.tree.nodes[node].children.clone();
        while let Some(n) = stack.pop() {
            if self.tree.name(n) == b"RENDERSTREAMINSTANCE" {
                instances.push(n);
            }
            stack.extend_from_slice(&self.tree.nodes[n].children);
        }
        instances.sort_unstable();
        if instances.is_empty() {
            return self.skin_draws(root, node);
        }
        let mut result = Vec::new();
        for i in instances {
            if let Some(draw) =
                instance_draw(self.tree, self.meshes, &self.context, i, Subset::Static, Some(root))?
            {
                result.push(draw);
            }
        }
        Ok(result)
    }

    /// The one NODE or BUNDLENODE named `id`.
    fn root(&self, id: &[u8]) -> Result<usize> {
        match (self.nodes.get(id), self.bundles.get(id)) {
            (Some(n), None) | (None, Some(n)) if n.len() == 1 => Ok(n[0]),
            _ => fail(0, "expected one selected renderable node"),
        }
    }

    /// The one NODE named `id` (or `id!N`) under `root`.
    fn anchor(&self, root: usize, id: &[u8]) -> Result<usize> {
        let candidates = (self.nodes.get(id).into_iter().flatten())
            .chain(self.suffixed.get(id).into_iter().flatten());
        match candidates.filter(|&&n| self.at_or_under(n, root)).collect::<Vec<_>>()[..] {
            [one] => Ok(*one),
            _ => fail(0, "expected one node under the renderable root"),
        }
    }

    fn at_or_under(&self, node: usize, ancestor: usize) -> bool {
        let mut at = Some(node);
        while at.is_some_and(|a| a != ancestor) {
            at = at.and_then(|a| self.tree.nodes[a].parent);
        }
        at.is_some()
    }

    /// The skinned meshes of the renderable `root` with each joint's piece:
    /// the position in `anchors` (a breakable's piece anchors, as for
    /// [`Self::draws_in`]) of the anchor the joint is at or under. Drawn
    /// blended, these replace the per-joint split of [`Self::draws_in`]
    /// (F710: an Armco rail's triangles separated into slivers once its
    /// pieces moved).
    pub fn skins_in(&self, root: &[u8], anchors: &[&[u8]]) -> Result<Vec<RootSkin<'a>>> {
        let root = self.root(root)?;
        let anchors: Vec<usize> = anchors.iter().map(|a| self.anchor(root, a)).collect::<Result<_>>()?;
        let mut skins = self.root_skins(root)?;
        for joint in skins.iter_mut().flat_map(|s| s.joints.iter_mut()) {
            joint.anchor = anchors.iter().position(|&a| self.at_or_under(joint.node, a));
        }
        Ok(skins)
    }

    /// `root`'s skinned meshes (SKINNODE, network `skinTransformLocal`) with
    /// their joints in `root`'s frame. Sources the object reader did not read
    /// are left out.
    fn root_skins(&self, root: usize) -> Result<Vec<RootSkin<'a>>> {
        let tree = self.tree;
        let mut in_root = Vec::new();
        let mut stack = vec![root];
        while let Some(n) = stack.pop() {
            in_root.push(n);
            stack.extend(tree.nodes[n].children.iter().rev());
        }
        let mut result = Vec::new();
        for &skin in in_root.iter().filter(|&&n| tree.name(n) == b"SKINNODE") {
            let children = &tree.nodes[skin].children;
            let skeleton = tree.string(skin, b"skeleton")?.strip_prefix(b"#").unwrap_or_default();
            let Some(&skeleton) = self.skeletons.get(skeleton) else {
                return fail(tree.nodes[skin].offset, "unresolved skin skeleton");
            };
            let inverse: Vec<[f32; 16]> = (tree.nodes[skeleton].children.iter())
                .filter(|&&c| tree.name(c) == b"INVERSEBINDMATRIX")
                .map(|&c| decode_bind_matrix(tree.nodes[c].data.unwrap_or_default(), tree.nodes[c].offset))
                .collect::<Result<_>>()?;
            let mut joints = Vec::new();
            for &c in children.iter().filter(|&&c| tree.name(c) == b"SKINJOINT") {
                let id = tree.string(c, b"joint")?.strip_prefix(b"#").unwrap_or_default();
                let found: Vec<usize> = (in_root.iter().copied())
                    .filter(|&n| tree.name(n) == b"JOINTNODE" && tree.string(n, b"id").ok() == Some(id))
                    .collect();
                let [joint] = found[..] else {
                    return fail(tree.nodes[c].offset, "expected one skin joint under the renderable root");
                };
                joints.push(joint);
            }
            if joints.len() != inverse.len() {
                return fail(tree.nodes[skin].offset, "skin joint and bind matrix counts differ");
            }
            let mut skin_joints = Vec::new();
            for (&joint, &inverse_bind) in joints.iter().zip(&inverse) {
                let mut to_root = IDENTITY;
                let mut a = joint;
                loop {
                    to_root = compose(&to_root, &matrix(tree, a)?);
                    if a == root {
                        break;
                    }
                    a = tree.nodes[a].parent.ok_or(crate::Error {
                        offset: tree.nodes[a].offset,
                        message: "skin joint outside its root",
                    })?;
                }
                skin_joints.push(SkinJoint { id: tree.string(joint, b"id")?, node: joint, to_root, inverse_bind, anchor: None });
            }
            for &instance in children.iter().filter(|&&c| tree.name(c) == b"MODIFIERNETWORKINSTANCE") {
                if !tree.string(instance, b"network")?.ends_with(b"#skinTransformLocal") {
                    continue;
                }
                let reference = tree.string(instance, b"indices")?.strip_prefix(b"#").unwrap_or_default();
                // Not rigid, so not read: no draw.
                let Some(&source) = self.context.sources.get(reference) else {
                    continue;
                };
                let mesh = &self.meshes[source];
                if mesh.skin_indices.is_none() || mesh.skin_weights.is_none() {
                    return fail(tree.nodes[instance].offset, "skinned source without joints");
                }
                let material = tree.string(instance, b"shader")?.strip_prefix(b"#").ok_or(crate::Error {
                    offset: tree.nodes[instance].offset,
                    message: "expected local skin shader",
                })?;
                if !self.context.shaders.contains(material) {
                    return fail(tree.nodes[instance].offset, "unresolved skin shader");
                }
                result.push(RootSkin { id: tree.string(instance, b"id")?, material, source, joints: skin_joints.clone() });
            }
        }
        Ok(result)
    }

    /// The triangles of `root`'s skinned meshes whose main joint is a
    /// JOINTNODE at or under `node`, one draw per joint, in `root`'s frame: a
    /// bind-space vertex goes through the joint's INVERSEBINDMATRIX, then the
    /// joint's and its ancestors' transforms up to `root`. Tyre walls, Armco
    /// sections and flags keep their damage geometry in such a mesh (F566).
    /// AUTHORED approximation: the original blends up to four joints per
    /// vertex (Armco rails bend smoothly); here each triangle follows one
    /// joint (its vertices' main joint, [`crate::mesh::read_object_meshes`]),
    /// exact at the bind pose and with seams once the pieces separate. grid-app
    /// draws the pieces blended ([`Self::skins_in`]).
    fn skin_draws(&self, root: usize, node: usize) -> Result<Vec<Draw<'a>>> {
        let mut result = Vec::new();
        for skin in self.root_skins(root)? {
            let mesh = &self.meshes[skin.source];
            let bound = mesh.skin_indices.as_ref().expect("root_skins checked the joints");
            for (j, joint) in skin.joints.iter().enumerate() {
                if !self.at_or_under(joint.node, node) {
                    continue;
                }
                // A triangle follows the main joint of two of its
                // vertices, else of its first.
                let main = |t: &[u16; 3]| {
                    let [a, b, c] = t.map(|v| bound[v as usize]);
                    if a == b || a == c { a } else if b == c { b } else { a }
                };
                let indices: Vec<u16> = (mesh.indices.as_chunks::<3>().0.iter())
                    .filter(|t| main(t) == j as f32)
                    .flatten()
                    .copied()
                    .collect();
                if indices.is_empty() {
                    continue;
                }
                result.push(Draw {
                    id: skin.id,
                    joint: joint.id,
                    material: skin.material,
                    source: skin.source,
                    prototype: None,
                    vertices: 0..mesh.positions.len(),
                    indices,
                    transform: compose(&joint.inverse_bind, &joint.to_root),
                });
            }
        }
        Ok(result)
    }
}

/// A skinned mesh of a renderable root (a SKINNODE's `skinTransformLocal`
/// instance): the damage geometry of tyre walls, Armco sections and flags,
/// each vertex blended over up to four joints ([`crate::mesh::Mesh::skin_weights`]).
pub struct RootSkin<'a> {
    pub id: &'a [u8],
    pub material: &'a [u8],
    pub source: usize,
    /// In skin order: a vertex's joint numbers index this list.
    pub joints: Vec<SkinJoint<'a>>,
}

#[derive(Clone)]
pub struct SkinJoint<'a> {
    pub id: &'a [u8],
    node: usize,
    /// The joint's and its ancestors' transforms up to the root.
    pub to_root: [f32; 16],
    /// Bind space to the joint.
    pub inverse_bind: [f32; 16],
    /// With [`Renderables::skins_in`]: the piece anchor the joint is at or
    /// under.
    pub anchor: Option<usize>,
}

/// Mesh sources by id and the tree's shader instance ids.
struct Context<'a> {
    sources: BTreeMap<&'a [u8], usize>,
    shaders: std::collections::BTreeSet<&'a [u8]>,
}

impl<'a> Context<'a> {
    fn new(tree: &Tree<'a>, meshes: &[Mesh<'a>]) -> Result<Self> {
        let sources: BTreeMap<_, _> = meshes.iter().enumerate().map(|(i, m)| (m.id, i)).collect();
        if sources.len() != meshes.len() {
            return fail(0, "duplicate mesh source ID");
        }
        let shaders = (0..tree.nodes.len())
            .filter(|&i| tree.name(i) == b"SHADERINSTANCE")
            .map(|i| tree.string(i, b"id"))
            .collect::<Result<_>>()?;
        Ok(Self { sources, shaders })
    }
}

/// Which RENDERSTREAMINSTANCEs a scene read takes.
#[derive(Clone, Copy, PartialEq)]
enum Subset {
    /// Under RENDERNODEs (track, renderables).
    Static,
    /// The object library's closest level.
    Closest,
    /// Every object-library level.
    Levels,
}

fn read_scene_draws<'a>(
    tree: &Tree<'a>,
    meshes: &[Mesh<'a>],
    subset: Subset,
    selected: Option<usize>,
) -> Result<Vec<Draw<'a>>> {
    let context = Context::new(tree, meshes)?;
    let mut result = Vec::new();
    for i in 0..tree.nodes.len() {
        if tree.name(i) != b"RENDERSTREAMINSTANCE" {
            continue;
        }
        if let Some(draw) = instance_draw(tree, meshes, &context, i, subset, selected)? {
            result.push(draw);
        }
    }
    if result.is_empty() && selected.is_none() {
        return fail(0, "no supported static draws");
    }
    Ok(result)
}

/// One RENDERSTREAMINSTANCE `i` (under `selected`, when given): its draw,
/// `None` when the object subset skips it, or the error that fails the read.
fn instance_draw<'a>(
    tree: &Tree<'a>,
    meshes: &[Mesh<'a>],
    context: &Context<'a>,
    i: usize,
    subset: Subset,
    selected: Option<usize>,
) -> Result<Option<Draw<'a>>> {
    let Context { sources, shaders } = context;
    {
        // The same element also occurs inside car palettes; reject that context.
        let parent = tree.nodes[i].parent.ok_or(crate::Error {
            offset: tree.nodes[i].offset,
            message: "static draw parent absent",
        })?;
        let lod_list = tree.name(parent) == b"LODRENDERINSTANCELIST";
        let object_subset = subset != Subset::Static;
        if object_subset
            && tree.name(parent) != b"LODVISIBLERENDERNODE"
            && !(subset == Subset::Levels && lod_list)
        {
            return Ok(None);
        }
        if !object_subset && tree.name(parent) != b"RENDERNODE" {
            return fail(
                tree.nodes[i].offset,
                "static draw requires render-node parent",
            );
        }
        if tree.integer(i, b"sourceCount")? != 1 || tree.integer(i, b"streamCount")? != 0 {
            return fail(
                tree.nodes[i].offset,
                "static draw requires one inherited source",
            );
        }
        let reference = tree.string(i, b"indices")?;
        let children = &tree.nodes[i].children;
        if children.len() != 1
            || tree.name(children[0]) != b"RENDERINSTANCESOURCE"
            || tree.string(children[0], b"source")? != reference
        {
            return fail(tree.nodes[i].offset, "static draw source references differ");
        }
        let source = *reference
            .strip_prefix(b"#")
            .and_then(|id| sources.get(id))
            .ok_or(crate::Error {
                offset: tree.nodes[i].offset,
                message: "unresolved static source",
            })?;
        let material = tree
            .string(i, b"shader")?
            .strip_prefix(b"#")
            .ok_or(crate::Error {
                offset: tree.nodes[i].offset,
                message: "expected local static shader",
            })?;
        if !shaders.contains(material) {
            return fail(tree.nodes[i].offset, "unresolved static shader");
        }
        let mut transform = IDENTITY;
        let mut ancestor = Some(parent);
        let mut root_seen = false;
        let mut prototype = None;
        while let Some(a) = ancestor {
            match tree.name(a) {
                b"RENDERNODE" | b"LODVISIBLERENDERNODE" | b"NODE" | b"ROOTNODE" | b"BUNDLENODE" => {
                    transform = compose(&transform, &matrix(tree, a)?);
                    if tree.name(a) == b"ROOTNODE" {
                        root_seen = true;
                        prototype = Some(tree.string(a, b"id")?);
                    }
                }
                b"LIBRARY" | b"PSSGDATABASE" | b"ROOT" => {}
                // A lower level's lists carry no transform.
                b"LODRENDERINSTANCES" | b"LODRENDERINSTANCELIST" if lod_list => {}
                _ => {
                    return fail(
                        tree.nodes[a].offset,
                        "unsupported static transform ancestor",
                    );
                }
            }
            if selected == Some(a) {
                root_seen = true;
                break;
            }
            ancestor = tree.nodes[a].parent;
        }
        if !root_seen {
            return fail(tree.nodes[i].offset, "static draw has no scene root");
        }
        if transform.iter().any(|v| !v.is_finite()) {
            return fail(tree.nodes[i].offset, "composed transform nonfinite");
        }
        Ok(Some(Draw {
            id: tree.string(i, b"id")?,
            // A lower level's draws name their LODVISIBLERENDERNODE.
            joint: tree.string(
                if lod_list {
                    tree.nodes[parent]
                        .parent
                        .and_then(|l| tree.nodes[l].parent)
                        .unwrap_or(parent)
                } else {
                    parent
                },
                b"id",
            )?,
            material,
            source,
            prototype,
            vertices: 0..meshes[source].positions.len(),
            indices: meshes[source].indices.clone(),
            transform,
        }))
    }
}

pub fn matrix(tree: &Tree<'_>, node: usize) -> Result<[f32; 16]> {
    let children: Vec<_> = tree.nodes[node]
        .children
        .iter()
        .copied()
        .filter(|&i| tree.name(i) == b"TRANSFORM")
        .collect();
    if children.len() != 1 {
        return fail(tree.nodes[node].offset, "expected one joint transform");
    }
    decode_matrix(
        tree.nodes[children[0]].data.unwrap(),
        tree.nodes[children[0]].offset,
    )
}
/// An INVERSEBINDMATRIX: affine up to float noise (the tyre walls' carry
/// -0.0 and values near 1e-8 in the last column), which is cleared.
fn decode_bind_matrix(data: &[u8], offset: usize) -> Result<[f32; 16]> {
    if data.len() != 64 {
        return fail(offset, "expected 16-float bind matrix");
    }
    let mut m = [0.0; 16];
    for (value, bytes) in m.iter_mut().zip(data.as_chunks::<4>().0) {
        *value = f32::from_be_bytes(*bytes);
    }
    if m.iter().any(|v| !v.is_finite())
        || [m[3], m[7], m[11], m[15] - 1.].iter().any(|v| v.abs() > 1e-4)
    {
        return fail(offset, "only affine bind matrices supported");
    }
    [m[3], m[7], m[11], m[15]] = [0., 0., 0., 1.];
    Ok(m)
}
/// A SKINNODE drawn with its joints (`characters/models/driver_model.pssg`).
pub struct Skin<'a> {
    /// The SKINJOINTs' JOINTNODEs, in skin order (a vertex's joint numbers
    /// index this list).
    pub joints: Vec<usize>,
    /// Each joint's INVERSEBINDMATRIX: bind space to the joint.
    pub inverse_bind: Vec<[f32; 16]>,
    /// The `skinTransformLocal` instances: id, shader id and mesh source.
    pub instances: Vec<(&'a [u8], &'a [u8], usize)>,
}

/// The SKINNODE `id` of `tree`, with `meshes` from
/// [`crate::mesh::read_object_meshes`]; every instance needs its joints and
/// weights.
pub fn read_skin<'a>(tree: &Tree<'a>, meshes: &[Mesh<'a>], id: &[u8]) -> Result<Skin<'a>> {
    let named = |kind: &[u8], id: &[u8]| {
        (0..tree.nodes.len()).find(|&i| tree.name(i) == kind && tree.string(i, b"id").ok() == Some(id))
    };
    let Some(skin) = named(b"SKINNODE", id) else {
        return fail(0, "skin node absent");
    };
    let skeleton = tree.string(skin, b"skeleton")?.strip_prefix(b"#").unwrap_or_default();
    let Some(skeleton) = named(b"SKELETON", skeleton) else {
        return fail(tree.nodes[skin].offset, "unresolved skin skeleton");
    };
    let inverse_bind: Vec<[f32; 16]> = (tree.nodes[skeleton].children.iter())
        .filter(|&&c| tree.name(c) == b"INVERSEBINDMATRIX")
        .map(|&c| decode_bind_matrix(tree.nodes[c].data.unwrap_or_default(), tree.nodes[c].offset))
        .collect::<Result<_>>()?;
    let mut joints = Vec::new();
    let mut instances = Vec::new();
    for &c in &tree.nodes[skin].children {
        match tree.name(c) {
            b"SKINJOINT" => {
                let joint = tree.string(c, b"joint")?.strip_prefix(b"#").unwrap_or_default();
                let Some(joint) = named(b"JOINTNODE", joint) else {
                    return fail(tree.nodes[c].offset, "unresolved skin joint");
                };
                joints.push(joint);
            }
            b"MODIFIERNETWORKINSTANCE" if tree.string(c, b"network")?.ends_with(b"#skinTransformLocal") => {
                let reference = tree.string(c, b"indices")?.strip_prefix(b"#").unwrap_or_default();
                let Some(source) = meshes.iter().position(|m| m.id == reference) else {
                    return fail(tree.nodes[c].offset, "unresolved skin source");
                };
                let Some((bound, _)) = &meshes[source].skin_weights else {
                    return fail(tree.nodes[c].offset, "skinned source without joints");
                };
                if bound.iter().flatten().any(|&j| j as usize >= inverse_bind.len()) {
                    return fail(tree.nodes[c].offset, "skin joint number out of range");
                }
                let shader = tree.string(c, b"shader")?.strip_prefix(b"#").unwrap_or_default();
                instances.push((tree.string(c, b"id")?, shader, source));
            }
            _ => {}
        }
    }
    if joints.len() != inverse_bind.len() || joints.len() != tree.integer(skin, b"jointCount")? as usize {
        return fail(tree.nodes[skin].offset, "skin joint and bind matrix counts differ");
    }
    Ok(Skin { joints, inverse_bind, instances })
}
pub fn decode_matrix(data: &[u8], offset: usize) -> Result<[f32; 16]> {
    if data.len() != 64 {
        return fail(offset, "expected 16-float transform");
    }
    let mut result = [0.0; 16];
    for (value, bytes) in result.iter_mut().zip(data.as_chunks::<4>().0) {
        *value = f32::from_be_bytes(*bytes);
        if !value.is_finite() {
            return fail(offset, "nonfinite transform");
        }
    }
    if result[3] != 0.0 || result[7] != 0.0 || result[11] != 0.0 || result[15] != 1.0 {
        return fail(offset, "only affine transforms supported");
    }
    Ok(result)
}

/// Compose one ordinary scene node through its affine NODE/RENDERNODE/ROOTNODE
/// ancestry (grid slots can be RENDERNODEs: Haruna route 9, garages), or a
/// joint of a matrix palette, in its bind pose.
pub fn node_matrix(tree: &Tree<'_>, node: usize) -> Result<[f32; 16]> {
    if node >= tree.nodes.len() {
        return fail(node, "scene node index outside tree");
    }
    let mut transform = IDENTITY;
    let mut ancestor = Some(node);
    let mut root = false;
    while let Some(i) = ancestor {
        match tree.name(i) {
            b"NODE" | b"RENDERNODE" | b"ROOTNODE" | b"MATRIXPALETTEBUNDLENODE" | b"MATRIXPALETTEJOINTNODE" => {
                transform = compose(&transform, &matrix(tree, i)?);
                root |= tree.name(i) == b"ROOTNODE";
            }
            b"LIBRARY" | b"PSSGDATABASE" | b"ROOT" => {}
            _ => return fail(tree.nodes[i].offset, "unsupported named-node ancestry"),
        }
        ancestor = tree.nodes[i].parent;
    }
    if !root || transform.iter().any(|v| !v.is_finite()) {
        return fail(
            tree.nodes[node].offset,
            "named node lacks finite rooted transform",
        );
    }
    Ok(transform)
}

/// Explicit LOD bundle selection. No guessed automatic LOD or damage state.
pub fn read_draws<'a>(
    tree: &Tree<'a>,
    meshes: &[Mesh<'a>],
    bundle: &[u8],
) -> Result<Vec<Draw<'a>>> {
    let sources: BTreeMap<_, _> = meshes.iter().enumerate().map(|(i, m)| (m.id, i)).collect();
    if sources.len() != meshes.len() {
        return fail(0, "duplicate mesh source ID");
    }
    let bundles: Vec<_> = (0..tree.nodes.len())
        .filter(|&i| {
            tree.name(i) == b"MATRIXPALETTEBUNDLENODE"
                && tree.string(i, b"id").is_ok_and(|id| id == bundle)
        })
        .collect();
    if bundles.len() != 1 {
        return fail(0, "expected exactly one selected LOD bundle");
    }
    let bundle_node = bundles[0];
    // Currently verified bundles/root are identity. Refuse unsupported ancestry
    // rather than dropping nonidentity parent transforms silently.
    let mut ancestor = Some(bundle_node);
    while let Some(i) = ancestor {
        if tree.name(i) == b"ROOTNODE" || tree.name(i) == b"MATRIXPALETTEBUNDLENODE" {
            let m = matrix(tree, i)?;
            for (j, value) in m.iter().enumerate() {
                if *value
                    != if [0, 5, 10, 15].contains(&j) {
                        1.0
                    } else {
                        0.0
                    }
                {
                    return fail(
                        tree.nodes[i].offset,
                        "nonidentity car root/bundle transform unsupported",
                    );
                }
            }
        }
        ancestor = tree.nodes[i].parent;
    }
    let mut draws = Vec::new();
    for i in 0..tree.nodes.len() {
        if tree.name(i) != b"MATRIXPALETTERENDERINSTANCE" {
            continue;
        }
        let joint_node = tree.nodes[i].parent.ok_or(crate::Error {
            offset: tree.nodes[i].offset,
            message: "draw parent absent",
        })?;
        if tree.nodes[joint_node].parent != Some(bundle_node) {
            continue;
        }
        if tree.name(joint_node) != b"MATRIXPALETTEJOINTNODE" {
            return fail(tree.nodes[i].offset, "expected rigid joint draw parent");
        }
        if tree.integer(i, b"sourceCount")? != 1 || tree.integer(i, b"streamCount")? != 0 {
            return fail(
                tree.nodes[i].offset,
                "only one inherited render source supported",
            );
        }
        let reference = tree.string(i, b"indices")?;
        let Some(reference) = reference.strip_prefix(b"#") else {
            return fail(
                tree.nodes[i].offset,
                "expected local index source reference",
            );
        };
        let Some(&source) = sources.get(reference) else {
            return fail(tree.nodes[i].offset, "unresolved render source");
        };
        let children = &tree.nodes[i].children;
        if children.len() != 1
            || tree.name(children[0]) != b"RENDERINSTANCESOURCE"
            || tree.string(children[0], b"source")? != tree.string(i, b"indices")?
        {
            return fail(
                tree.nodes[i].offset,
                "draw stream and index source must agree",
            );
        }
        let mesh = &meshes[source];
        let first = tree.integer(i, b"streamOffset")? as usize;
        let count = tree.integer(i, b"elementCountFromOffset")? as usize;
        let vertices = range(first, count, mesh.positions.len())?;
        let joint_id = tree.integer(joint_node, b"jointID")?;
        let Some(skin) = &mesh.skin_indices else {
            return fail(tree.nodes[i].offset, "rigid skin index stream absent");
        };
        if joint_id > 65535 || skin[vertices.clone()].iter().any(|v| *v != joint_id as f32) {
            return fail(
                tree.nodes[i].offset,
                "draw vertices do not all reference parent joint",
            );
        }
        let index_first = tree.integer(i, b"indexOffset")? as usize;
        let index_count = tree.integer(i, b"indicesCountFromOffset")? as usize;
        if count == 0
            || index_count == 0
            || !index_first.is_multiple_of(3)
            || !index_count.is_multiple_of(3)
        {
            return fail(tree.nodes[i].offset, "invalid triangle draw range");
        }
        let selected = range(index_first, index_count, mesh.indices.len())?;
        let mut indices = Vec::with_capacity(index_count);
        for &index in &mesh.indices[selected] {
            if !(vertices.start..vertices.end).contains(&(index as usize)) {
                return fail(
                    tree.nodes[i].offset,
                    "draw index outside selected vertex range",
                );
            }
            indices.push((index as usize - first) as u16);
        }
        let material = tree.string(i, b"shader")?;
        let Some(material) = material.strip_prefix(b"#") else {
            return fail(tree.nodes[i].offset, "expected local shader reference");
        };
        if !(0..tree.nodes.len()).any(|j| {
            tree.name(j) == b"SHADERINSTANCE"
                && tree.string(j, b"id").is_ok_and(|id| id == material)
        }) {
            return fail(tree.nodes[i].offset, "unresolved draw shader");
        }
        draws.push(Draw {
            id: tree.string(i, b"id")?,
            joint: tree.string(joint_node, b"id")?,
            material,
            source,
            prototype: None,
            vertices,
            indices,
            transform: matrix(tree, joint_node)?,
        });
    }
    if draws.is_empty() {
        return fail(
            tree.nodes[bundle_node].offset,
            "selected bundle has no supported draws",
        );
    }
    Ok(draws)
}

#[cfg(test)]
mod renderables_tests {
    use super::*;

    /// The pre-F445 per-id read: one whole-tree scan per renderable id.
    fn one_scan<'a>(tree: &Tree<'a>, meshes: &[Mesh<'a>], id: &[u8]) -> Result<Vec<Draw<'a>>> {
        let selected: Vec<_> = (0..tree.nodes.len())
            .filter(|&i| {
                tree.name(i) == b"NODE" && tree.string(i, b"id").is_ok_and(|name| name == id)
            })
            .collect();
        if selected.len() != 1 {
            return fail(0, "expected one selected renderable node");
        }
        // The old loop: every RENDERSTREAMINSTANCE of the tree, kept when
        // its ancestor chain holds the selected node.
        let context = Context::new(tree, meshes)?;
        let mut result = Vec::new();
        for i in 0..tree.nodes.len() {
            if tree.name(i) != b"RENDERSTREAMINSTANCE" {
                continue;
            }
            let mut ancestor = tree.nodes[i].parent;
            let mut found = false;
            while let Some(a) = ancestor {
                if a == selected[0] {
                    found = true;
                    break;
                }
                ancestor = tree.nodes[a].parent;
            }
            if found
                && let Some(draw) =
                    instance_draw(tree, meshes, &context, i, Subset::Static, Some(selected[0]))?
            {
                result.push(draw);
            }
        }
        Ok(result)
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT"]
    fn renderables_match_one_scan_per_id_on_the_nurburgring_objects() {
        let root = std::path::PathBuf::from(std::env::var("GRID_GAME_ROOT").unwrap());
        let bytes = crate::game_fs::read(root.join("tracks/europe/nurburgring/objects.pssg")).unwrap();
        let tree = crate::pssg::read_tree(&bytes).unwrap();
        let meshes = crate::mesh::read_static_meshes(&tree).unwrap();
        let index = Renderables::new(&tree, &meshes).unwrap();
        let ids: Vec<&[u8]> = (0..tree.nodes.len())
            .filter(|&i| tree.name(i) == b"NODE")
            .filter_map(|i| tree.string(i, b"id").ok())
            .collect();
        assert!(ids.len() > 500, "{}", ids.len());
        // Every node id once (the app asks per breakable piece, 11,962 times), plus
        // an id that is not there.
        let mut checked = 0;
        for id in ids.iter().copied().chain([&b"no such node"[..]]) {
            let (a, b) = (index.draws(id), one_scan(&tree, &meshes, id));
            assert_eq!(
                a.as_ref().map(Vec::len).map_err(|e| e.message),
                b.as_ref().map(Vec::len).map_err(|e| e.message),
                "{}",
                String::from_utf8_lossy(id)
            );
            if let (Ok(a), Ok(b)) = (a, b) {
                assert_eq!(a.len(), b.len());
                for (x, y) in a.iter().zip(&b) {
                    assert_eq!(
                        (x.id, x.joint, x.material, x.source, x.prototype),
                        (y.id, y.joint, y.material, y.source, y.prototype)
                    );
                    assert_eq!(x.transform.map(f32::to_bits), y.transform.map(f32::to_bits));
                    assert_eq!((&x.vertices, &x.indices), (&y.vertices, &y.indices));
                }
                checked += 1;
            }
        }
        assert!(checked > 100, "{checked}");
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT"]
    fn an_anchor_only_armco_renderable_resolves_to_its_root_lod_on_washington() {
        let root = std::path::PathBuf::from(std::env::var("GRID_GAME_ROOT").unwrap());
        let bytes = crate::game_fs::read(root.join("tracks/usa/washington/objects.pssg")).unwrap();
        let tree = crate::pssg::read_tree(&bytes).unwrap();
        let meshes = crate::mesh::read_object_meshes(&tree).unwrap();
        let index = Renderables::new(&tree, &meshes).unwrap();
        let node = b"armco_main_section_default";
        assert!(index.draws(node).unwrap().is_empty());
        let prototype = enclosing_root(&tree, node).unwrap();
        assert_eq!(prototype, b"armco_main_section Root");
        let lod = read_object_draws(&tree, &meshes).unwrap();
        assert!(lod.iter().any(|d| d.prototype == Some(prototype)));
        assert_eq!(enclosing_root(&tree, b"no such node"), None);
    }
}
