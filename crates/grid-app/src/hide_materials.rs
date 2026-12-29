//! Developer switch `GRID_HIDE_MATERIALS=crowd,mapped`: every mesh of the named kinds stays hidden, in
//! every view. For finding the draw that costs time or hangs a GPU (docs/ANDROID_GPU.md). Several lists
//! parted by `;` take turns every `GRID_HIDE_SECONDS` (15), an empty one hides nothing: `;crowd;;mapped`
//! compares them within one drive, from the same place. A build without the developer switches installs
//! nothing.
//!
//! Words for parts of the raw scenery's shader (row 903), in the same lists: `raw_safe` samples the cutout
//! with limited coordinates and gradients, `raw_flat` skips its lighting, `raw_solid` skips the cutout,
//! `raw_mark` paints where `raw_safe` differs, `raw_half` hides every second raw mesh. Parts of its lighting:
//! `raw_no_sun_map` skips the sun shadow's read, `raw_no_gloss` the gloss texture, `raw_no_standard` Bevy's lighting.
use crate::*;
use bevy::camera::visibility::VisibilitySystems;
use bevy::ecs::{entity::EntityHashSet, query::QueryFilter};
use bevy::mesh::skinning::SkinnedMesh;
use std::time::Instant;

#[derive(Resource)]
struct Turns {
    lists: Vec<Vec<String>>,
    seconds: f64,
    since: Instant,
    now: usize,
}

const RAW_PARTS: [(&str, u8); 7] = [
    ("raw_safe", 1),
    ("raw_flat", 2),
    ("raw_solid", 4),
    ("raw_mark", 8),
    ("raw_no_sun_map", 16),
    ("raw_no_gloss", 32),
    ("raw_no_standard", 64),
];

/// Whether this run tries parts of the raw scenery's shader; without it the shader is the player's.
pub(crate) fn raw_trial() -> bool {
    static TRIAL: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *TRIAL.get_or_init(|| dev::var("GRID_HIDE_MATERIALS").is_ok_and(|words| RAW_PARTS.iter().any(|(name, _)| words.contains(name))))
}

fn raw_bits(list: &[String]) -> u8 {
    RAW_PARTS.iter().filter(|(name, _)| list.iter().any(|n| n == name)).map(|(_, bit)| bit).sum()
}

fn raw_parts(
    turns: Res<Turns>,
    shared: Option<ResMut<mapped_ornament::SharedTimeline>>,
    buffers: Option<ResMut<Assets<bevy::render::storage::ShaderBuffer>>>,
    mut said: Local<Option<u8>>,
) {
    let bits = raw_bits(&turns.lists[turns.now]);
    let (Some(mut shared), Some(mut buffers)) = (shared, buffers) else { return };
    if said.replace(bits) != Some(bits) {
        println!("raw_parts bits={bits} shared_buffer={}", shared.supported());
    }
    mapped_ornament::set_raw_trial(bits, &mut shared, &mut buffers);
}

fn turn(mut turns: ResMut<Turns>) {
    let now = (turns.since.elapsed().as_secs_f64() / turns.seconds) as usize % turns.lists.len();
    if now != turns.now {
        turns.now = now;
        println!("hide_materials turn={now} hidden={}", turns.lists[now].join("+"));
    }
}

/// Hides the kind `name` while it is its turn. It overrides the result that spreads to the views, not the
/// `Visibility` the game writes: merged track batches and ornament levels write theirs every frame, which
/// used to bring them back. When the turn ends, each mesh gets what the game says by then (a frame later).
fn add<F: QueryFilter + 'static>(app: &mut App, name: &'static str) {
    add_some::<F>(app, name, |_| true);
}

fn add_some<F: QueryFilter + 'static>(app: &mut App, name: &'static str, one: fn(Entity) -> bool) {
    let hide = move |turns: Res<Turns>, mut meshes: Query<(Entity, &mut InheritedVisibility, &mut Visibility), F>, mut had: Local<EntityHashSet>| {
        if turns.lists[turns.now].iter().any(|n| n == name) {
            for (entity, mut shown, _) in &mut meshes {
                if shown.get() && one(entity) {
                    *shown = InheritedVisibility::HIDDEN;
                    had.insert(entity);
                }
            }
        } else {
            for entity in had.drain() {
                if let Ok((_, _, mut visibility)) = meshes.get_mut(entity) {
                    visibility.set_changed();
                }
            }
        }
    };
    app.add_systems(PostUpdate, hide.after(VisibilitySystems::VisibilityPropagate).before(VisibilitySystems::CheckVisibility));
}

type Of<M> = With<MeshMaterial3d<M>>;

/// Installs the hiding of one kind; false for an unknown name.
fn kind(app: &mut App, name: &str) -> bool {
    match name {
        "all" => add::<With<Mesh3d>>(app, "all"),
        "skinned" => add::<With<SkinnedMesh>>(app, "skinned"),
        "props" => add::<Or<(With<dynamic_props::IntactProp>, With<dynamic_props::PropPiece>)>>(app, "props"),
        "crowd" => add::<Of<crowd_preview::CrowdMaterial>>(app, "crowd"),
        "mapped" => add::<Or<(Of<mapped_ornament::MappedMaterial>, Of<mapped_ornament::ambient_main::AmbientMaterial>)>>(app, "mapped"),
        "raw" => add::<Of<foundation_backing::RawMaterial>>(app, "raw"),
        "raw_half" => add_some::<Of<foundation_backing::RawMaterial>>(app, "raw_half", |entity| entity.index_u32() % 2 == 0),
        name if RAW_PARTS.iter().any(|(part, _)| *part == name) => {}
        "front" => add::<Of<foundation_front::FrontMaterial>>(app, "front"),
        "track" => add::<Of<track_surface::SurfaceMaterial>>(app, "track"),
        "decal" => add::<Of<track_decals::source_light::DecalMaterial>>(app, "decal"),
        "cards" => add::<Of<tree_cards::CardMaterial>>(app, "cards"),
        "trees" => add::<Of<tree_fog::TreeMaterial>>(app, "trees"),
        "smoke" => add::<Of<tyre_smoke::SmokeMaterial>>(app, "smoke"),
        "skids" => add::<Of<skid_marks::SkidMaterial>>(app, "skids"),
        "cloth" => add::<Of<route_cloth_cache::colour::Material>>(app, "cloth"),
        "standard" => add::<Of<StandardMaterial>>(app, "standard"),
        _ => return false,
    }
    true
}

fn plan(app: &mut App, words: &str, seconds: f64) {
    let lists: Vec<Vec<String>> =
        words.split(';').map(|list| list.split(',').map(str::trim).filter(|w| !w.is_empty()).map(String::from).collect()).collect();
    let names: std::collections::BTreeSet<_> = lists.iter().flatten().cloned().collect();
    for name in names {
        println!("hide_materials name={name} known={}", kind(app, &name));
    }
    let lists_raw = lists.iter().any(|list| raw_bits(list) != 0);
    app.insert_resource(Turns { lists, seconds: seconds.max(0.01), since: Instant::now(), now: usize::MAX });
    app.add_systems(First, turn);
    if lists_raw {
        app.add_systems(Update, raw_parts);
    }
}

pub fn install(app: &mut App) {
    if let Ok(words) = dev::var("GRID_HIDE_MATERIALS") {
        let seconds = dev::var("GRID_HIDE_SECONDS").ok().and_then(|s| s.parse().ok()).unwrap_or(15.);
        plan(app, &words, seconds);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Row 903: the words for the raw scenery's shader set their bits together, hide nothing, and every
    /// second raw mesh goes with `raw_half`.
    #[test]
    fn the_parts_of_the_raw_scenery_take_turns() {
        let list = |words: &str| words.split(',').map(String::from).collect::<Vec<_>>();
        assert_eq!(raw_bits(&list("raw_safe,raw_solid,raw_half,crowd")), 5);
        assert_eq!(raw_bits(&list("raw,raw_half")), 0);
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            bevy::asset::AssetPlugin::default(),
            TransformPlugin,
            bevy::camera::visibility::VisibilityPlugin,
        ))
        .init_asset::<Mesh>()
        .init_asset::<bevy::mesh::skinning::SkinnedMeshInverseBindposes>();
        plan(&mut app, "raw_half,raw_safe", 1000.);
        let raw: Vec<_> = (0..4)
            .map(|_| app.world_mut().spawn((MeshMaterial3d::<foundation_backing::RawMaterial>::default(), Visibility::Inherited)).id())
            .collect();
        app.update();
        app.update();
        let shown = raw.iter().filter(|&&e| app.world().get::<InheritedVisibility>(e).unwrap().get()).count();
        assert_eq!(shown, 2);
    }

    /// What the views see of a standard mesh, one the game hides, a crowd card and a standard mesh whose
    /// visibility the game writes every frame, as the merged track batches do.
    #[test]
    fn a_named_kind_is_hidden_on_its_turn_and_comes_back() {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            bevy::asset::AssetPlugin::default(),
            TransformPlugin,
            bevy::camera::visibility::VisibilityPlugin,
        ))
        .init_asset::<Mesh>()
        .init_asset::<bevy::mesh::skinning::SkinnedMeshInverseBindposes>();
        assert!(!kind(&mut app, "nothing"));
        plan(&mut app, "standard; ;crowd", 1000.);
        #[derive(Component)]
        struct Rewritten;
        let rewrite = |mut all: Query<&mut Visibility, With<Rewritten>>| {
            for mut visibility in &mut all {
                *visibility = Visibility::Inherited;
            }
        };
        app.add_systems(PostUpdate, rewrite.before(VisibilitySystems::VisibilityPropagate));
        let world = app.world_mut();
        let named = world.spawn((MeshMaterial3d::<StandardMaterial>::default(), Visibility::Visible)).id();
        let off = world.spawn((MeshMaterial3d::<StandardMaterial>::default(), Visibility::Hidden)).id();
        let other = world.spawn((MeshMaterial3d::<crowd_preview::CrowdMaterial>::default(), Visibility::Inherited)).id();
        let batch = world.spawn((MeshMaterial3d::<StandardMaterial>::default(), Visibility::Inherited, Rewritten)).id();
        let mut at = |seconds: f64| {
            app.world_mut().resource_mut::<Turns>().since = Instant::now() - std::time::Duration::from_secs_f64(seconds);
            app.update();
            app.update();
            [named, off, other, batch].map(|e| app.world().get::<InheritedVisibility>(e).unwrap().get())
        };
        assert_eq!(at(1.), [false, false, true, false]);
        assert_eq!(at(1001.), [true, false, true, true]);
        assert_eq!(at(2001.), [true, false, false, true]);
        assert_eq!(at(3001.), [false, false, true, false]);
    }
}
