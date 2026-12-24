//! Developer switch `GRID_HIDE_MATERIALS=crowd,mapped,...`: every mesh with one of the named materials
//! stays hidden, in every view. For finding the draw that costs time or hangs a GPU, one kind of surface
//! per run (docs/ANDROID_GPU.md). A build without the developer switches installs nothing.
use crate::*;
use bevy::camera::visibility::VisibilitySystems;

fn hide<M: Material>(mut meshes: Query<&mut Visibility, With<MeshMaterial3d<M>>>) {
    for mut visibility in &mut meshes {
        visibility.set_if_neq(Visibility::Hidden);
    }
}

fn add<M: Material>(app: &mut App) {
    // After the systems that show and hide things, before the result spreads to the views.
    app.add_systems(PostUpdate, hide::<M>.before(VisibilitySystems::VisibilityPropagate));
}

/// Installs the hiding of one kind; false for an unknown name.
fn kind(app: &mut App, name: &str) -> bool {
    match name {
        "crowd" => add::<crowd_preview::CrowdMaterial>(app),
        "mapped" => {
            add::<mapped_ornament::MappedMaterial>(app);
            add::<mapped_ornament::ambient_main::AmbientMaterial>(app);
        }
        "raw" => add::<foundation_backing::RawMaterial>(app),
        "front" => add::<foundation_front::FrontMaterial>(app),
        "track" => add::<track_surface::SurfaceMaterial>(app),
        "decal" => add::<track_decals::source_light::DecalMaterial>(app),
        "cards" => add::<tree_cards::CardMaterial>(app),
        "smoke" => add::<tyre_smoke::SmokeMaterial>(app),
        "skids" => add::<skid_marks::SkidMaterial>(app),
        "cloth" => add::<route_cloth_cache::colour::Material>(app),
        "standard" => add::<StandardMaterial>(app),
        _ => return false,
    }
    true
}

pub fn install(app: &mut App) {
    let Ok(words) = dev::var("GRID_HIDE_MATERIALS") else {
        return;
    };
    for name in words.split(',').map(str::trim).filter(|w| !w.is_empty()) {
        println!("hide_materials name={name} known={}", kind(app, name));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_named_material_stays_hidden_and_the_others_do_not() {
        let mut app = App::new();
        assert!(kind(&mut app, "standard"));
        assert!(!kind(&mut app, "nothing"));
        let named = app.world_mut().spawn((MeshMaterial3d::<StandardMaterial>::default(), Visibility::Visible)).id();
        let other = app.world_mut().spawn((MeshMaterial3d::<crowd_preview::CrowdMaterial>::default(), Visibility::Visible)).id();
        app.world_mut().run_schedule(PostUpdate);
        let seen = |e| *app.world().get::<Visibility>(e).unwrap();
        assert_eq!((seen(named), seen(other)), (Visibility::Hidden, Visibility::Visible));
    }
}
