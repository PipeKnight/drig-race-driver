//! Refresh material texture views after resizing either shared wet target.
use super::{PlanarReflection, SurfaceMaterial};
use crate::{ground_ao::ScreenMask, track_decals::source_light::DecalMaterial};
use bevy::{
    asset::AssetEventSystems,
    pbr::RoadScreenView,
    prelude::*,
    render::{Extract, ExtractSchedule, RenderApp},
};

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Resize;

pub(crate) fn install(app: &mut App) {
    app.add_systems(PostUpdate, rebind.after(Resize).before(AssetEventSystems));
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render.init_resource::<RoadScreenView>()
            .add_systems(ExtractSchedule, extract_owner);
    }
}

fn extract_owner(
    viewer: Extract<Query<Entity, With<crate::ViewerCamera>>>,
    mut owner: ResMut<RoadScreenView>,
) {
    owner.0 = viewer.single().ok().map(Into::into);
}

type Size = Option<(AssetId<Image>, UVec2)>;

// Changing an Image keeps its handle but replaces the underlying GPU view.
// Bevy's prepared materials keep the old view until the *material* changes.
// Compare the two shared sizes once, not once per draw. The raw map is read
// directly by the filter, which constructs fresh bind groups every frame.
fn rebind(
    map: Option<Res<PlanarReflection>>,
    mask: Option<Res<ScreenMask>>,
    images: Res<Assets<Image>>,
    roads: Option<ResMut<Assets<SurfaceMaterial>>>,
    markings: Option<ResMut<Assets<DecalMaterial>>>,
    mut previous: Local<Option<[Size; 2]>>,
) {
    let size = |image: &Handle<Image>| images.get(image).map(|i| (image.id(), i.size()));
    let current = [
        map.as_ref().and_then(|m| size(&m.image)),
        mask.as_ref().and_then(|m| size(&m.image)),
    ];
    let Some(last) = previous.replace(current) else {
        return;
    };
    if current == last {
        return;
    }
    let changed = |handle: &Handle<Image>| {
        current
            .iter()
            .zip(last)
            .any(|(&now, old)| now != old && now.is_some_and(|(id, _)| id == handle.id()))
    };
    let mut count = 0;
    if let Some(mut roads) = roads {
        count += mark(&mut roads, |material| {
            let b = &material.extension.bindings;
            b.saved_reflection.as_ref().is_some_and(changed)
                || b.screen_ao.as_ref().is_some_and(changed)
        });
    }
    if let Some(mut markings) = markings {
        count += mark(&mut markings, |material| {
            material.extension.samples_target(changed)
        });
    }
    if count > 0 {
        println!(
            "wet_targets resized map={:?} mask={:?} rebound={count}",
            current[0].map(|(_, size)| size),
            current[1].map(|(_, size)| size)
        );
    }
}

fn mark<A: Asset>(assets: &mut Assets<A>, affected: impl Fn(&A) -> bool) -> usize {
    let ids: Vec<_> = assets
        .iter()
        .filter_map(|(id, a)| affected(a).then_some(id))
        .collect();
    for &id in &ids {
        if let Some(mut asset) = assets.get_mut(id) {
            // F742: get_mut alone does not publish AssetEvent::Modified.
            let _: &mut A = &mut asset;
        }
    }
    ids.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::track_surface::trial_fixture;

    #[test]
    fn only_the_current_primary_view_owns_the_screen_maps() {
        use bevy::{ecs::system::RunSystemOnce, render::MainWorld};
        let mut main = MainWorld::default();
        let viewer = main.spawn(crate::ViewerCamera).id();
        let face = main.spawn_empty().id();
        let mut render = World::new();
        render.init_resource::<RoadScreenView>();
        render.insert_resource(main);
        let owners = |world: &mut World| {
            world.run_system_once(extract_owner).unwrap();
            let mask = world.resource::<RoadScreenView>();
            assert!(!mask.owns(viewer.into(), 1) && !mask.owns(face.into(), 1));
            [mask.owns(viewer.into(), 0), mask.owns(face.into(), 0)]
        };
        assert_eq!(owners(&mut render), [true, false]);
        render.resource_mut::<MainWorld>().entity_mut(face).insert(crate::ViewerCamera);
        assert_eq!(owners(&mut render), [false, false]);
        render.resource_mut::<MainWorld>().despawn(viewer);
        assert_eq!(owners(&mut render), [false, true]);
        render.resource_mut::<MainWorld>().despawn(face);
        assert_eq!(owners(&mut render), [false, false]);
    }

    #[test]
    fn resize_rebinds_only_users_of_changed_targets_once() {
        #[derive(Resource, Default)]
        struct Seen(Vec<AssetId<SurfaceMaterial>>);
        fn record(mut seen: ResMut<Seen>, mut events: MessageReader<AssetEvent<SurfaceMaterial>>) {
            for event in events.read() {
                if let AssetEvent::Modified { id } = event {
                    seen.0.push(*id);
                }
            }
        }
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
            .init_asset::<Image>()
            .init_asset::<SurfaceMaterial>()
            .init_resource::<Seen>()
            .add_systems(Last, record);
        install(&mut app);
        let mut images = app.world_mut().resource_mut::<Assets<Image>>();
        let map = images.add(Image::default());
        let mask = images.add(Image::default());
        app.insert_resource(PlanarReflection {
            image: map.clone(),
            scales: Vec2::ONE,
            road: true,
            marking: true,
        })
        .insert_resource(ScreenMask {
            image: mask.clone(),
            road: true,
            marking: true,
        });
        let handles = [(false, false), (true, false), (false, true), (true, true)].map(|(r, a)| {
            let mut item = trial_fixture();
            item.extension.bindings.saved_reflection = r.then(|| map.clone());
            item.extension.bindings.screen_ao = a.then(|| mask.clone());
            app.world_mut()
                .resource_mut::<Assets<SurfaceMaterial>>()
                .add(item)
        });
        app.update();
        for (width, height, expected) in [
            (1, 1, vec![]),
            (1, 2, vec![2, 3]),
            (2, 2, vec![1, 3]),
            (3, 3, vec![1, 2, 3]),
            (3, 3, vec![]),
        ] {
            app.world_mut().resource_mut::<Seen>().0.clear();
            let mut images = app.world_mut().resource_mut::<Assets<Image>>();
            for (image, extent) in [(&map, width), (&mask, height)] {
                images
                    .get_mut(image)
                    .unwrap()
                    .resize(bevy::render::render_resource::Extent3d {
                        width: extent,
                        height: extent,
                        depth_or_array_layers: 1,
                    });
            }
            app.update();
            let seen = &app.world().resource::<Seen>().0;
            assert_eq!(seen.len(), expected.len());
            for i in expected {
                assert!(seen.contains(&handles[i].id()));
            }
        }
    }
}
