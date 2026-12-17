//! A reflected exterior can be a second reader of the joint-space lamp frame.
//! Geometry arrives before the road or markings request a live reflection.
use grid_formats::pssg::Tree;
use std::collections::{BTreeMap, BTreeSet};

/// Group links for a single geometry bank. IDs are local to the model and
/// tier: even identically named sections can use different shader groups.
#[derive(Default)]
pub(crate) struct Candidates(BTreeMap<String, String>);

impl Candidates {
    pub(crate) fn read(tree: &Tree<'_>) -> Self {
        let mut possible = BTreeSet::new();
        for (i, node) in tree.nodes.iter().enumerate() {
            if tree.name(i) != b"SHADERGROUP" {
                continue;
            }
            let Ok(group) = tree.string(i, b"id") else {
                continue;
            };
            // These are variant selectors. Their cheap and metallic programs
            // don't read the mapped lamp frame, even with both declarations.
            if matches!(group, b"car.fx" | b"car_cutout.fx" | b"carpaint_metallic.fx") {
                continue;
            }
            // An unassigned slot can still be filled by the general bank.
            let mut normal = 0;
            let mut emission = 0;
            for &j in &node.children {
                if tree.name(j) == b"SHADERINPUTDEFINITION"
                    && tree.string(j, b"type").is_ok_and(|t| t == b"texture")
                {
                    match tree.string(j, b"name") {
                        Ok(b"TNormalMap") => normal += 1,
                        Ok(b"TEmissiveMap") => emission += 1,
                        _ => {}
                    }
                }
            }
            if (normal, emission) == (1, 1) {
                possible.insert(group);
            }
        }
        let mut links = BTreeMap::new();
        for i in 0..tree.nodes.len() {
            if tree.name(i) != b"SHADERINSTANCE" {
                continue;
            }
            if let Ok(reference) = tree.string(i, b"shaderGroup")
                && let Some(group) = reference.strip_prefix(b"#")
                && possible.contains(group)
                && let Some(group) = group.strip_suffix(b".fx")
                && let Ok(group) = std::str::from_utf8(group)
                && let Ok(id) = tree.string(i, b"id")
                && let Ok(id) = std::str::from_utf8(id)
            {
                links.insert(id.to_owned(), group.to_owned());
            }
        }
        Self(links)
    }

    pub(crate) fn stage(&self, material: &[u8]) -> bool {
        std::str::from_utf8(material).is_ok_and(|id| self.0.contains_key(id))
    }

    fn admit(self, passes: &MappedPasses, prefix: &str, output: &mut BTreeSet<String>) {
        for (material, group) in self.0 {
            if passes.0.contains(&group) {
                output.insert(format!("{prefix}{material}"));
            }
        }
    }
}

/// Read from the same shader pack as the other planar writers. Don't keep
/// a candidate on a declaration alone or pick between ambiguous passes.
#[derive(Default)]
pub(crate) struct MappedPasses(BTreeSet<String>);

impl MappedPasses {
    pub(crate) fn read(pack: &Tree<'_>) -> grid_formats::Result<Self> {
        const MAPPED: &[u8] =
            b"#car_basic.cg.fp_dustSpecmapOcclusionReflectiveNormalEmisive_Reflection";
        let mut seen = BTreeSet::new();
        let mut mapped = BTreeSet::new();
        for (i, node) in pack.nodes.iter().enumerate() {
            if pack.name(i) != b"SHADERGROUP" {
                continue;
            }
            let Ok(group) = std::str::from_utf8(pack.string(i, b"id")?) else {
                continue;
            };
            for &j in &node.children {
                if pack.name(j) != b"SHADERGROUPPASS"
                    || pack.integer(j, b"passConfigMask")? & 32 == 0
                {
                    continue;
                }
                if !seen.insert(group) {
                    mapped.remove(group);
                } else if pack.string(j, b"fragmentProgram")? == MAPPED
                    && pack.integer(j, b"depthMaskEnable")? == 1
                    && pack.integer(j, b"blendEnable")? == 0
                {
                    mapped.insert(group.to_owned());
                }
            }
        }
        Ok(Self(mapped))
    }

    pub(crate) fn resolve(&self, models: &mut [crate::LowLod]) -> Readers {
        let mut readers = Readers::default();
        for (i, model) in models.iter_mut().enumerate() {
            let prefix = crate::model_prefix(i);
            std::mem::take(&mut model.high_frames).admit(self, &prefix, &mut readers.high);
            std::mem::take(&mut model.low_frames).admit(self, &prefix, &mut readers.low);
        }
        readers
    }
}

#[derive(Default)]
pub(crate) struct Readers {
    pub(crate) high: BTreeSet<String>,
    pub(crate) low: BTreeSet<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::car_reflection_overlay::lamp_linear_trial::{SAVED_NORMAL, discard_unused_pod_basis};

    #[test]
    fn same_material_can_have_different_readers_by_model_and_tier() {
        let passes = MappedPasses(BTreeSet::from(["mapped".into()]));
        let links = |group: &str| Candidates(BTreeMap::from([("shared".into(), group.into())]));
        let mut models = [crate::LowLod::default(), crate::LowLod::default()];
        models[0].high_frames = links("mapped");
        models[0].low_frames = links("cheap");
        models[1].high_frames = links("cheap");
        models[1].low_frames = links("mapped");
        let readers = passes.resolve(&mut models);
        assert_eq!(readers.high, BTreeSet::from(["car0/shared".into()]));
        assert_eq!(readers.low, BTreeSet::from(["car1/shared".into()]));
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn second_reader_keeps_the_disc_frame_after_optics_cleanup() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let bytes = crate::read(&root.join("shaderpack/shaderpack.pssg")).unwrap();
        let pack = grid_formats::pssg::read_tree(&bytes).unwrap();
        let passes = MappedPasses::read(&pack).unwrap();
        let model = crate::CarModel::new("lac").unwrap();
        for lod in ["LOD0_", "LOD1_"] {
            let (high, metadata) = crate::scene_load::load_field_car(&root, &model, lod, None, true).unwrap();
            let bindings = high.bindings.into_iter()
                .map(|(key, value)| (format!("car1/{key}"), value)).collect();
            let mut low = crate::low_lod(&root, &model, bevy::prelude::Mat4::IDENTITY, "car1/", &bindings);
            low.high_frames = metadata.frames;
            let mut models = [crate::LowLod::default(), low];
            let readers = passes.resolve(&mut models);
            let check = |part: &crate::Part, admitted: &BTreeSet<String>| {
                let mut mesh = part.mesh.clone();
                discard_unused_pod_basis(&mut mesh, None, admitted.contains("car1/Discs"));
                assert!(mesh.contains_attribute(SAVED_NORMAL));
                discard_unused_pod_basis(&mut mesh, None, false);
                assert!(!mesh.contains_attribute(SAVED_NORMAL));
            };
            let mut discs = 0;
            for part in high.parts.iter().filter(|p| p.material == "Discs") {
                check(part, &readers.high);
                discs += 1;
            }
            assert_eq!(discs, 4);
            let mut low_discs = BTreeMap::new();
            for (level, part) in &models[1].parts {
                if part.material == "car1/Discs" {
                    check(part, &readers.low);
                    *low_discs.entry(*level).or_insert(0) += 1;
                }
            }
            assert_eq!(low_discs, BTreeMap::from([(2, 4), (3, 4)]));
        }
    }
}
