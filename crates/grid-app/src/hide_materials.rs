//! Developer switch `GRID_HIDE_MATERIALS=crowd,mapped`: every mesh of the named kinds stays hidden, in
//! every view. For finding the draw that costs time or hangs a GPU (docs/ANDROID_GPU.md). Several lists
//! parted by `;` take turns every `GRID_HIDE_SECONDS` (15), an empty one hides nothing: `;crowd;;mapped`
//! compares them within one drive, from the same place. A build without the developer switches installs
//! nothing.
use crate::*;
use bevy::camera::visibility::VisibilitySystems;
use bevy::ecs::{entity::EntityHashMap, query::QueryFilter};
use bevy::mesh::skinning::SkinnedMesh;
use std::time::Instant;

#[derive(Resource)]
struct Turns {
    lists: Vec<Vec<String>>,
    seconds: f64,
    since: Instant,
    now: usize,
}

fn turn(mut turns: ResMut<Turns>) {
    let now = (turns.since.elapsed().as_secs_f64() / turns.seconds) as usize % turns.lists.len();
    if now != turns.now {
        turns.now = now;
        println!("hide_materials turn={now} hidden={}", turns.lists[now].join("+"));
    }
}

/// Hides the kind `name` while it is its turn, then gives each mesh back what it had. What the game itself
/// hides in the meantime is not noticed.
fn add<F: QueryFilter + 'static>(app: &mut App, name: &'static str) {
    let hide = move |turns: Res<Turns>, mut meshes: Query<(Entity, &mut Visibility), F>, mut had: Local<EntityHashMap<Visibility>>| {
        if turns.lists[turns.now].iter().any(|n| n == name) {
            for (entity, mut visibility) in &mut meshes {
                if *visibility != Visibility::Hidden {
                    had.insert(entity, *visibility);
                    *visibility = Visibility::Hidden;
                }
            }
        } else {
            for (entity, before) in had.drain() {
                if let Ok((_, mut visibility)) = meshes.get_mut(entity) {
                    *visibility = before;
                }
            }
        }
    };
    // After the systems that show and hide things, before the result spreads to the views.
    app.add_systems(PostUpdate, hide.before(VisibilitySystems::VisibilityPropagate));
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
        "front" => add::<Of<foundation_front::FrontMaterial>>(app, "front"),
        "track" => add::<Of<track_surface::SurfaceMaterial>>(app, "track"),
        "decal" => add::<Of<track_decals::source_light::DecalMaterial>>(app, "decal"),
        "cards" => add::<Of<tree_cards::CardMaterial>>(app, "cards"),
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
    app.insert_resource(Turns { lists, seconds: seconds.max(0.01), since: Instant::now(), now: usize::MAX });
    app.add_systems(First, turn);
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

    #[test]
    fn a_named_kind_is_hidden_on_its_turn_and_comes_back() {
        let mut app = App::new();
        assert!(!kind(&mut app, "nothing"));
        plan(&mut app, "standard; ;crowd", 1000.);
        let world = app.world_mut();
        let named = world.spawn((MeshMaterial3d::<StandardMaterial>::default(), Visibility::Visible)).id();
        let off = world.spawn((MeshMaterial3d::<StandardMaterial>::default(), Visibility::Hidden)).id();
        let other = world.spawn((MeshMaterial3d::<crowd_preview::CrowdMaterial>::default(), Visibility::Inherited)).id();
        let mut at = |seconds: f64| {
            app.world_mut().resource_mut::<Turns>().since = Instant::now() - std::time::Duration::from_secs_f64(seconds);
            app.update();
            [named, off, other].map(|e| *app.world().get::<Visibility>(e).unwrap())
        };
        use Visibility::{Hidden, Inherited, Visible};
        assert_eq!(at(1.), [Hidden, Hidden, Inherited]);
        assert_eq!(at(1001.), [Visible, Hidden, Inherited]);
        assert_eq!(at(2001.), [Visible, Hidden, Hidden]);
        assert_eq!(at(3001.), [Hidden, Hidden, Inherited]);
    }
}
