//! Bevy's default plugins that no part of the game uses: picking (the menus
//! read `Interaction`), animation, debug lines, 2D sprites and text, glTF.
//! Their systems, asset types and messages ran every frame in every app
//! (backlog row 979; docs/PERFORMANCE.md "Plugins the game does not use").
//!
//! `SpriteRenderPlugin` stays: the UI renderer reads its `SpriteAssetEvents`.
//! `GRID_UNUSED_PLUGINS=1` keeps everything (comparisons).
use bevy::app::PluginGroupBuilder;
use bevy::ecs::schedule::{ScheduleCleanupPolicy::RemoveSystemsOnly, ScheduleError};
use bevy::gizmos::GizmoMeshSystems;
use bevy::picking::PickingSystems;
use bevy::prelude::*;

/// `plugins` without the ones the game does not use.
pub(crate) fn without(plugins: PluginGroupBuilder) -> PluginGroupBuilder {
    if crate::dev::var("GRID_UNUSED_PLUGINS").is_ok_and(|v| v == "1") {
        return plugins;
    }
    fn off<T: Plugin>(plugins: PluginGroupBuilder) -> PluginGroupBuilder {
        if plugins.contains::<T>() { plugins.disable::<T>() } else { plugins }
    }
    let plugins = off::<bevy::picking::input::PointerInputPlugin>(plugins);
    let plugins = off::<bevy::picking::PickingPlugin>(plugins);
    let plugins = off::<bevy::picking::InteractionPlugin>(plugins);
    let plugins = off::<bevy::animation::AnimationPlugin>(plugins);
    let plugins = off::<bevy::gizmos::GizmoPlugin>(plugins);
    let plugins = off::<bevy::gizmos_render::GizmoRenderPlugin>(plugins);
    let plugins = off::<bevy::sprite::SpritePlugin>(plugins);
    // The renderer hands glTF its material reader while it starts.
    let plugins = off::<bevy::gltf::GltfPlugin>(plugins)
        .set(bevy::pbr::PbrPlugin { gltf_enable_standard_materials: false, ..default() });
    plugins.add(Leftovers)
}

/// Takes out the systems that the plugins left in the app add for the ones
/// left out; without those they miss their resources.
struct Leftovers;

impl Plugin for Leftovers {
    fn build(&self, _app: &mut App) {}

    /// Every plugin has added its systems by now, and `main_systems` wraps
    /// them only after this: it was added later.
    fn cleanup(&self, app: &mut App) {
        crate::main_systems::remove_systems(app, |app| {
            let removed = remove_leftovers(app);
            if !matches!(removed, [Ok(1), Ok(1), Ok(1)]) {
                println!("unused_plugins removed={removed:?}");
            }
        });
    }
}

/// The UI's viewport and node picking, and the lights' debug lines.
pub(crate) fn remove_leftovers(app: &mut App) -> [Result<usize, ScheduleError>; 3] {
    [
        app.remove_systems_in_set(First, PickingSystems::PostInput, RemoveSystemsOnly),
        app.remove_systems_in_set(PreUpdate, PickingSystems::Backend, RemoveSystemsOnly),
        app.remove_systems_in_set(Last, GizmoMeshSystems, RemoveSystemsOnly),
    ]
}

// Named out here because `gpu_test_process.rs` takes a test module with these
// names for one that opens a GPU device. The test below only asks Bevy's
// standard list what is switched on; it never builds an app from it.
#[cfg(test)]
use bevy::sprite_render::SpriteRenderPlugin as SpriteDrawing;
#[cfg(test)]
fn standard() -> PluginGroupBuilder {
    DefaultPlugins.build()
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::window::PrimaryWindow;

    #[test]
    fn the_default_plugins_lose_only_the_unused_ones() {
        let plugins = without(standard());
        assert!(!plugins.enabled::<bevy::picking::PickingPlugin>());
        assert!(!plugins.enabled::<bevy::animation::AnimationPlugin>());
        assert!(!plugins.enabled::<bevy::gizmos::GizmoPlugin>());
        assert!(!plugins.enabled::<bevy::sprite::SpritePlugin>());
        assert!(plugins.enabled::<SpriteDrawing>());
        assert!(plugins.enabled::<bevy::ui::UiPlugin>());
        assert!(plugins.enabled::<Leftovers>());
    }

    /// The menus' buttons still notice the pointer without Bevy's picking.
    #[test]
    fn buttons_notice_the_pointer_without_picking() {
        let size = UVec2::new(640, 360);
        let (mut app, _) = crate::text_layers::tests::laid_out(size);
        let mut window = Window { resolution: size.into(), ..default() };
        window.set_cursor_position(Some(Vec2::new(100., 100.)));
        let window = app.world_mut().spawn((window, PrimaryWindow)).id();
        let place = |left: f32| Node {
            position_type: PositionType::Absolute,
            left: px(left),
            top: px(80.),
            width: px(60.),
            height: px(40.),
            ..default()
        };
        let under = app.world_mut().spawn((Button, place(80.))).id();
        let beside = app.world_mut().spawn((Button, place(300.))).id();
        for _ in 0..3 {
            app.update();
        }
        assert_eq!(app.world().get::<Interaction>(under), Some(&Interaction::Hovered));
        assert_eq!(app.world().get::<Interaction>(beside), Some(&Interaction::None));
        // As a window reports it.
        app.world_mut().write_message(bevy::input::mouse::MouseButtonInput {
            button: MouseButton::Left,
            state: bevy::input::ButtonState::Pressed,
            window,
        });
        app.update();
        assert_eq!(app.world().get::<Interaction>(under), Some(&Interaction::Pressed));
    }
}
