//! The route's fog on trees. Every tree program the original draws in colour
//! (`tree_foliage_x1`, `tree_facing_x1`, `tree_trunk_x1`, `tree_sheet`,
//! `tree_lowlod`) ends in the fog of the other surfaces: from 30 m on, over
//! `fogDistance`, up to `fogDensityCap`. The forms without `_x1` have none,
//! but `tree_shader_select` (0x970C40) never picks them. The impostor cards
//! blend it in `tree_cards.wgsl`; full trees and forest sheets take
//! [`TreeMaterial`] here.
use bevy::{
    asset::uuid_handle,
    ecs::system::SystemParam,
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
};
use grid_formats::track_lighting::Fog;
use std::collections::HashMap;

const FUNCTIONS: Handle<Shader> = uuid_handle!("2b8e6f04-91c7-4d3a-8f52-c60d7a1e93b5");
const SHADER: Handle<Shader> = uuid_handle!("e47a05d9-3c1b-4682-b7fe-084d95c2a61f");

/// `fogColour` times its brightness (a display value) with the cap, and one
/// over the distance.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Terms {
    pub fog: Vec4,
    pub range: Vec4,
}

impl From<Option<Fog>> for Terms {
    fn from(fog: Option<Fog>) -> Self {
        fog.map_or_else(Self::default, |f| Self {
            fog: (Vec3::from_array(f.colour) * f.brightness).extend(f.density_cap),
            range: Vec4::splat(f.distance.recip()),
        })
    }
}

impl Terms {
    /// Whether a material with these terms has to follow `now`. One without
    /// fog stays without, and a step no display value shows is not worth it.
    pub(crate) fn stale(self, now: Self) -> bool {
        self.range != Vec4::ZERO
            && (!self.fog.abs_diff_eq(now.fog, 1. / 512.)
                || (self.range.x - now.range.x).abs() > 1e-2 * now.range.x)
    }
}

/// The route's saved fog; `GRID_TREE_FOG=0` leaves it out, for review.
#[derive(Resource, Clone, Copy, Default)]
pub(crate) struct TreeFog(pub Option<Fog>);

pub(crate) type TreeMaterial = ExtendedMaterial<StandardMaterial, Fogged>;

#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
pub(crate) struct Fogged {
    #[uniform(100)]
    fog: Vec4,
    #[uniform(101)]
    range: Vec4,
}

impl MaterialExtension for Fogged {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
}

/// Registers the fog's functions, the fog itself and the trees' material.
pub(crate) fn install(app: &mut App, fog: Option<Fog>) {
    let fog = fog.filter(|_| crate::dev::var("GRID_TREE_FOG").as_deref() != Ok("0"));
    let mut shaders = app.world_mut().resource_mut::<Assets<Shader>>();
    for (handle, source, name) in [
        (FUNCTIONS, include_str!("tree_fog.wgsl"), "grid_tree_fog.wgsl"),
        (SHADER, include_str!("tree_fogged.wgsl"), "grid_tree_fogged.wgsl"),
    ] {
        shaders.insert(handle.id(), Shader::from_wgsl(source, name)).expect("tree fog shader");
    }
    app.insert_resource(TreeFog(fog))
        .add_plugins(MaterialPlugin::<TreeMaterial>::default())
        .add_systems(PostStartup, attach);
}

fn attach(
    mut commands: Commands,
    fog: Res<TreeFog>,
    cards: Option<Res<crate::tree_cards::Cards>>,
    parts: Query<(Entity, &Name, &MeshMaterial3d<StandardMaterial>)>,
    standard: Res<Assets<StandardMaterial>>,
    mut materials: ResMut<Assets<TreeMaterial>>,
) {
    if fog.0.is_none() {
        return;
    }
    let Terms { fog, range } = fog.0.into();
    let mut handles = HashMap::new();
    let mut attached = 0;
    for (entity, name, material) in &parts {
        if !name.starts_with("trees/") || cards.as_ref().is_some_and(|c| c.parts.contains_key(name.as_str())) {
            continue;
        }
        let handle = handles.entry(material.0.id()).or_insert_with(|| {
            let mut base = standard.get(&material.0).expect("tree material ready").clone();
            base.fog_enabled = false;
            materials.add(ExtendedMaterial { base, extension: Fogged { fog, range } })
        });
        commands
            .entity(entity)
            .remove::<MeshMaterial3d<StandardMaterial>>()
            // The shadow twins and the fade proxies cast with the plain material.
            .insert((MeshMaterial3d(handle.clone()), crate::mapped_ornament::ShadowBase(material.0.clone())));
        attached += 1;
    }
    println!("tree_fog attached={attached} materials={} fog={fog:?} inverse_distance={}", handles.len(), range.x);
}

/// The materials of all trees, for a route whose light follows the time of
/// day (Le Mans).
#[derive(SystemParam)]
pub(crate) struct Foggy<'w> {
    cards: Option<ResMut<'w, Assets<crate::tree_cards::CardMaterial>>>,
    trees: Option<ResMut<'w, Assets<TreeMaterial>>>,
}

impl Foggy<'_> {
    pub(crate) fn follow(&mut self, fog: Fog) {
        if let Some(cards) = self.cards.as_deref_mut() {
            crate::tree_cards::apply_fog(cards, fog);
        }
        if let Some(trees) = self.trees.as_deref_mut() {
            follow(trees, fog);
        }
    }
}

fn follow(materials: &mut Assets<TreeMaterial>, fog: Fog) {
    let now = Terms::from(Some(fog));
    let stale: Vec<_> = materials
        .iter()
        .filter(|(_, m)| Terms { fog: m.extension.fog, range: m.extension.range }.stale(now))
        .map(|(id, _)| id)
        .collect();
    for id in stale {
        if let Some(mut material) = materials.get_mut(id) {
            material.extension = Fogged { fog: now.fog, range: now.range };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GARAGE: Fog = Fog { base_height: 0., top_height: 883., distance: 100., density_cap: 0.4, colour: [1.; 3], brightness: 2.6364 };

    #[test]
    fn the_routes_fog_becomes_the_programs_constants() {
        let terms = Terms::from(Some(GARAGE));
        assert!(terms.fog.abs_diff_eq(Vec4::new(2.6364, 2.6364, 2.6364, 0.4), 1e-6) && (terms.range.x - 0.01).abs() < 1e-9);
        assert_eq!(Terms::from(None), Terms::default());
        assert!(!terms.stale(terms) && !Terms::default().stale(terms), "switched off stays off");
        assert!(terms.stale(Terms::from(Some(Fog { density_cap: 0.2, ..GARAGE }))));
        assert!(include_str!("tree_fog.wgsl").contains("saturate((range - 30.0) * inverse) * fog.w"));
    }

    /// Trees and sheets change their material and keep the plain one for their
    /// shadows; a car keeps its material.
    #[test]
    fn every_tree_but_no_other_part_takes_the_fog() {
        let mut app = App::new();
        app.insert_resource(TreeFog(Some(GARAGE)))
            .init_resource::<Assets<StandardMaterial>>()
            .init_resource::<Assets<TreeMaterial>>()
            .add_systems(Update, attach);
        let plain = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial::default());
        let mut spawn = |name: &str| app.world_mut().spawn((Name::new(name.to_owned()), MeshMaterial3d(plain.clone()))).id();
        let (trees, car) = (["trees/leaf", "trees/sheet/a", "trees/facing/b"].map(&mut spawn), spawn("car0/Matt"));
        app.update();
        for tree in trees {
            let tree = app.world().entity(tree);
            assert!(tree.contains::<MeshMaterial3d<TreeMaterial>>() && !tree.contains::<MeshMaterial3d<StandardMaterial>>());
            assert_eq!(tree.get::<crate::mapped_ornament::ShadowBase>().unwrap().0, plain);
        }
        assert!(app.world().entity(car).contains::<MeshMaterial3d<StandardMaterial>>());
        let mut materials = app.world_mut().resource_mut::<Assets<TreeMaterial>>();
        assert_eq!(materials.len(), 1, "one material, one copy");
        follow(&mut materials, Fog { distance: 50., ..GARAGE });
        assert!((materials.iter().next().unwrap().1.extension.range.x - 0.02).abs() < 1e-9);
    }
}
