//! The scene sky supplies the background sampled by transmissive materials.
use super::SkyDome;
use bevy::{
    camera::MainPassResolutionOverride,
    core_pipeline::{
        core_3d::{Transparent3d, main_opaque_pass_3d},
        oit::OrderIndependentTransparencySettings,
        schedule::{Core3d, Core3dSystems},
    },
    pbr::{ScreenSpaceTransmission, Transmissive3d, main_transmissive_pass_3d},
    prelude::*,
    render::{
        Extract, ExtractSchedule, Render, RenderApp, RenderSystems,
        camera::ExtractedCamera,
        render_phase::{PhaseItem, SortedRenderPhase, ViewSortedRenderPhases},
        render_resource::{RenderPassDescriptor, StoreOp},
        renderer::{RenderContext, ViewQuery},
        view::{ExtractedView, RetainedViewEntity, ViewDepthTexture, ViewTarget},
    },
};

#[derive(Default, Resource)]
struct SceneSky {
    camera: Option<Entity>,
    dome: Option<Entity>,
}

#[derive(Default, Resource)]
struct EarlySky {
    view: Option<RetainedViewEntity>,
    phase: SortedRenderPhase<Transparent3d>,
    /// Drawn this frame at the end of the opaque pass ([`tail`]).
    drawn: std::sync::atomic::AtomicBool,
}

pub(super) fn install(app: &mut App) {
    let Some(render) = app.get_sub_app_mut(RenderApp) else {
        return;
    };
    render
        .init_resource::<SceneSky>()
        .init_resource::<EarlySky>()
        .add_systems(ExtractSchedule, extract)
        .add_systems(
            Render,
            prepare
                .after(RenderSystems::PrepareBindGroups)
                .before(RenderSystems::Render),
        )
        .add_systems(
            Core3d,
            draw.after(main_opaque_pass_3d)
                .before(main_transmissive_pass_3d)
                .in_set(Core3dSystems::MainPass),
        )
        .add_systems(Render, restore.in_set(RenderSystems::Cleanup));
    // Issue 102: the sky can go at the end of the opaque pass (one load and
    // store of colour and depth less), research only for now (see below).
    render.add_systems(bevy::render::RenderStartup, choose_sky_pass);
}

/// Where the sky draws: in its own pass before the transmissive pass. The
/// opaque-pass path of F1887 washed out Donington's clouds on the desktop (a
/// dark cloud 115 -> 212 in display values, exterior-look, 27 December): some
/// pass between the opaque pass and the old sky pass writes over the
/// background, which the own pass used to cover. `GRID_SKY_OWN_PASS=0` keeps
/// the opaque-pass path for research until that is found.
fn sky_in_opaque_pass(switch: Option<&str>) -> bool {
    switch == Some("0")
}

fn choose_sky_pass(mut commands: Commands) {
    let switch = crate::dev::var("GRID_SKY_OWN_PASS").ok();
    let opaque = sky_in_opaque_pass(switch.as_deref());
    if opaque {
        commands.insert_resource(bevy::core_pipeline::core_3d::MainOpaquePassTail(tail));
    }
    println!(
        "source_sky version=1 pass={} switch={}",
        if opaque { "opaque" } else { "own" },
        switch.as_deref().unwrap_or("none")
    );
}

fn tail<'w>(
    world: &'w World,
    entity: Entity,
    view: &ExtractedView,
    pass: &mut bevy::render::render_phase::TrackedRenderPass<'w>,
) {
    let early = world.resource::<EarlySky>();
    if early.view != Some(view.retained_view_entity) || crate::ornament_phase_witness::stage_a_armed(world) {
        return;
    }
    match early.phase.render(pass, world, entity) {
        Err(error) => error!("source sky transmission draw failed: {error:?}"),
        Ok(()) => early.drawn.store(true, std::sync::atomic::Ordering::Relaxed),
    }
}

fn extract(
    camera: Extract<Query<Entity, With<crate::ViewerCamera>>>,
    dome: Extract<Query<Entity, With<SkyDome>>>,
    mut sky: ResMut<SceneSky>,
) {
    sky.camera = camera.single().ok();
    sky.dome = dome.single().ok();
}

fn prepare(
    sky: Res<SceneSky>,
    views: Query<(
        &ExtractedView,
        &ScreenSpaceTransmission,
        Has<MainPassResolutionOverride>,
        Has<OrderIndependentTransparencySettings>,
    )>,
    transmissive: Res<ViewSortedRenderPhases<Transmissive3d>>,
    mut transparent: ResMut<ViewSortedRenderPhases<Transparent3d>>,
    mut early: ResMut<EarlySky>,
) {
    let (Some(camera), Some(dome)) = (sky.camera, sky.dome) else {
        return;
    };
    let Some(view) = views.iter().find_map(|(view, transmission, scaled, oit)| {
        let retained = view.retained_view_entity;
        (retained.main_entity.id() == camera
            && retained.subview_index == 0
            && !scaled
            && !oit
            && transmission.steps > 0
            && transmissive
                .get(&retained)
                .is_some_and(|phase| !phase.items.is_empty()))
        .then_some(retained)
    }) else {
        return;
    };
    let Some((_, item)) = transparent
        .get_mut(&view)
        .and_then(|phase| phase.items.first_mut())
    else {
        return;
    };
    if item.main_entity().id() != dome || item.batch_range.len() != 1 {
        return;
    }

    // Keep the original slot so unrelated transparent passes and batch
    // indices retain their order. A zero-length range skips the stock draw.
    early.phase.add_retained(Transparent3d {
        sorting_info: item.sorting_info,
        distance: item.distance,
        pipeline: item.pipeline,
        entity: item.entity,
        draw_function: item.draw_function,
        batch_range: std::mem::take(&mut item.batch_range),
        extra_index: item.extra_index.clone(),
        indexed: item.indexed,
    });
    early.view = Some(view);
}

fn draw(
    world: &World,
    view: ViewQuery<(
        &ExtractedView,
        &ExtractedCamera,
        &ViewTarget,
        &ViewDepthTexture,
    )>,
    early: Res<EarlySky>,
    stage_a: crate::ornament_phase_witness::StageA,
    mut context: RenderContext,
    mut reported: Local<bool>,
) {
    let entity = view.entity();
    let (view, camera, target, depth) = view.into_inner();
    if early.view != Some(view.retained_view_entity) {
        return;
    }
    if early.drawn.swap(false, std::sync::atomic::Ordering::Relaxed) {
        if !*reported {
            println!("source_sky main_transmission_background=true in_opaque_pass=true");
            *reported = true;
        }
        return;
    }
    stage_a.copy::<0>(entity, view, target, &mut context);
    let mut pass = context.begin_tracked_render_pass(RenderPassDescriptor {
        label: Some("sky before transmission"),
        color_attachments: &[Some(target.get_color_attachment())],
        depth_stencil_attachment: Some(depth.get_attachment(StoreOp::Store)),
        ..default()
    });
    if let Some(viewport) = &camera.viewport {
        pass.set_camera_viewport(viewport);
    }
    let result = early.phase.render(&mut pass, world, entity);
    drop(pass);
    match result {
        Err(error) => error!("source sky transmission draw failed: {error:?}"),
        Ok(()) => {
            stage_a.copy::<1>(entity, view, target, &mut context);
            if !*reported {
                println!("source_sky main_transmission_background=true");
                *reported = true;
            }
        }
    }
}

fn restore(
    mut early: ResMut<EarlySky>,
    mut transparent: ResMut<ViewSortedRenderPhases<Transparent3d>>,
) {
    let Some(view) = early.view.take() else {
        return;
    };
    if let Some((key, early_item)) = early.phase.items.pop()
        && let Some(item) = transparent
            .get_mut(&view)
            .and_then(|phase| phase.items.get_mut(&key))
    {
        item.batch_range = early_item.batch_range;
    }
}

#[cfg(test)]
mod tests {
    /// The sky keeps its own pass unless `GRID_SKY_OWN_PASS=0` asks for the
    /// opaque-pass path (research only, F1887's washed-out clouds).
    #[test]
    fn sky_keeps_its_own_pass_unless_switched() {
        use super::sky_in_opaque_pass as opaque;
        assert!(!opaque(None));
        assert!(!opaque(Some("1")));
        assert!(opaque(Some("0")));
        assert!(!opaque(Some("x")));
    }
}
