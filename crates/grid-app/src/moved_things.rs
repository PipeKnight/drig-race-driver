//! Which objects moved, found by whole columns (row 758). Bevy asks each of
//! the scene's 22,000 objects twice a frame whether its place changed: in
//! `mark_dirty_trees` for the parts of a hierarchy and in
//! `sync_simple_transforms` for the rest. Here one pass compares the change
//! ticks, which lie side by side in the tables, and then visits only the
//! objects that moved. Bevy's `propagate_parent_transforms` follows as before.
//!
//! In the same way the objects whose mesh was modified: Bevy looks every
//! object's mesh up in a hash set in each frame in which any mesh changed,
//! which a pile-up does with its dents. Here a small bit table answers for
//! nearly all of them (row 611).
//!
//! `GRID_MOVED_THINGS=0` keeps Bevy's systems (comparisons).
use crate::columns::{any_added, any_changed, mark_added, mark_changed};
use bevy::asset::AssetEventSystems;
use bevy::ecs::schedule::ScheduleCleanupPolicy;
use bevy::mesh::mark_3d_meshes_as_changed_if_their_assets_changed as mark_meshes;
use bevy::platform::collections::HashSet;
use bevy::prelude::*;
use bevy::transform::components::TransformTreeChanged;
use bevy::transform::systems::{
    mark_dirty_trees, propagate_parent_transforms, sync_simple_transforms, StaticTransformOptimizations,
};
use bevy::transform::TransformSystems;

pub(crate) fn install(app: &mut App) {
    if crate::dev::var("GRID_MOVED_THINGS").is_ok_and(|v| v == "0") {
        println!("moved_things mode=bevy");
        return;
    }
    crate::main_systems::remove_systems(app, |app| {
        let removed = [
            app.remove_systems_in_set(PostUpdate, mark_dirty_trees, ScheduleCleanupPolicy::RemoveSystemsOnly),
            app.remove_systems_in_set(PostUpdate, sync_simple_transforms, ScheduleCleanupPolicy::RemoveSystemsOnly),
            app.remove_systems_in_set(PostUpdate, mark_meshes, ScheduleCleanupPolicy::RemoveSystemsOnly),
        ];
        if !matches!(removed, [Ok(1), Ok(1), Ok(1)]) {
            println!("moved_things replaced={removed:?}");
        }
        // In here, or a removal that waits would leave a frame with both.
        app.add_systems(PostUpdate, follow.in_set(TransformSystems::Propagate).before(propagate_parent_transforms));
        // The removed system's name still orders what followed it.
        app.add_systems(PostUpdate, mark_modified.after(AssetEventSystems).before(mark_meshes));
    });
}

/// The meshes modified in a frame: the set, and one bit for each value of
/// their numbers' low bits, which sorts out nearly every other mesh.
#[derive(Default)]
struct Modified {
    ids: HashSet<AssetId<Mesh>>,
    bits: Vec<u64>,
}

impl Modified {
    /// Bits of the table; a scene has some thousands of meshes.
    const BITS: usize = 1 << 14;

    fn place(id: AssetId<Mesh>) -> Option<usize> {
        match id {
            AssetId::Index { index, .. } => Some(index.to_bits() as u32 as usize % Self::BITS),
            AssetId::Uuid { .. } => None,
        }
    }

    fn collect(&mut self, ids: impl Iterator<Item = AssetId<Mesh>>) {
        self.ids.clear();
        self.ids.extend(ids);
        self.bits.clear();
        self.bits.resize(Self::BITS / 64, 0);
        for at in self.ids.iter().filter_map(|&id| Self::place(id)) {
            self.bits[at / 64] |= 1 << (at % 64);
        }
    }

    fn contains(&self, id: AssetId<Mesh>) -> bool {
        Self::place(id).is_none_or(|at| self.bits[at / 64] >> (at % 64) & 1 != 0) && self.ids.contains(&id)
    }
}

/// `mark_3d_meshes_as_changed_if_their_assets_changed` with [`Modified`].
fn mark_modified(mut meshes: Query<&mut Mesh3d>, mut events: MessageReader<AssetEvent<Mesh>>, mut modified: Local<Modified>) {
    modified.collect(events.read().filter_map(|event| match event {
        AssetEvent::Modified { id } => Some(*id),
        _ => None,
    }));
    if modified.ids.is_empty() {
        return;
    }
    for mut mesh in &mut meshes {
        if modified.contains(mesh.0.id()) {
            mesh.set_changed();
        }
    }
}

type Places<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        Option<Ref<'static, Transform>>,
        Option<Ref<'static, GlobalTransform>>,
        Option<Ref<'static, ChildOf>>,
        Option<&'static Children>,
    ),
    Or<(With<Transform>, With<GlobalTransform>, With<ChildOf>)>,
>;

type Alone<'w, 's> =
    Query<'w, 's, (Ref<'static, Transform>, &'static mut GlobalTransform), (Without<ChildOf>, Without<Children>)>;

/// What one pass found; kept for its memory.
#[derive(Default)]
struct Found {
    row: Vec<bool>,
    /// Entities whose place or parent changed.
    moved: Vec<Entity>,
    /// Those of them without parent and children.
    alone: Vec<Entity>,
    /// Entities marked in this frame, one bit per index.
    marked: Vec<u64>,
}

impl Found {
    fn search(&mut self, places: &Places) -> bool {
        self.moved.clear();
        self.alone.clear();
        let Ok(tables) = places.contiguous_iter() else {
            return false;
        };
        for (entities, place, global, parent, children) in tables {
            if !(place.as_ref().is_some_and(any_changed)
                || global.as_ref().is_some_and(any_added)
                || parent.as_ref().is_some_and(any_changed))
            {
                continue;
            }
            self.row.clear();
            self.row.resize(entities.len(), false);
            if let Some(place) = &place {
                mark_changed(&mut self.row, place);
            }
            if let Some(global) = &global {
                mark_added(&mut self.row, global);
            }
            let alone = parent.is_none() && children.is_none() && place.is_some() && global.is_some();
            if let Some(parent) = &parent {
                mark_changed(&mut self.row, parent);
            }
            let from = self.moved.len();
            self.moved.extend(entities.iter().zip(&self.row).filter_map(|(&entity, &moved)| moved.then_some(entity)));
            if alone {
                self.alone.extend_from_slice(&self.moved[from..]);
            }
        }
        true
    }

    /// Whether this is the first call for `entity` in this frame.
    fn first(&mut self, entity: Entity) -> bool {
        let index = entity.index().index() as usize;
        if index / 64 >= self.marked.len() {
            self.marked.resize(index / 64 + 1, 0);
        }
        let word = &mut self.marked[index / 64];
        let bit = 1 << (index % 64);
        let first = *word & bit == 0;
        *word |= bit;
        first
    }
}

/// `mark_dirty_trees` and `sync_simple_transforms` in one.
fn follow(
    mut queries: ParamSet<(Places, Alone)>,
    mut trees: Query<&mut TransformTreeChanged>,
    parents: Query<&ChildOf>,
    mut orphaned: RemovedComponents<ChildOf>,
    optimizations: Res<StaticTransformOptimizations>,
    mut found: Local<Found>,
) {
    let found = &mut *found;
    assert!(found.search(&queries.p0()), "the places do not lie in columns");
    let orphaned: Vec<Entity> = orphaned.read().collect();
    if optimizations.is_enabled() {
        let moved = std::mem::take(&mut found.moved);
        for &entity in moved.iter().chain(&orphaned) {
            // Up to the first ancestor that another part has marked.
            let mut next = Some(entity);
            while let Some(entity) = next.filter(|&e| found.first(e)) {
                if let Ok(mut tree) = trees.get_mut(entity) {
                    tree.set_changed();
                }
                next = parents.get(entity).ok().map(ChildOf::parent);
            }
        }
        found.moved = moved;
        found.marked.fill(0);
    }
    let mut alone = queries.p1();
    for &entity in &found.alone {
        if let Ok((place, mut global)) = alone.get_mut(entity) {
            *global = GlobalTransform::from(*place);
        }
    }
    for entity in orphaned {
        if let Ok((place, mut global)) = alone.get_mut(entity)
            && !place.is_changed()
            && !global.is_added()
        {
            *global = GlobalTransform::from(*place);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::transform::TransformPlugin;

    #[derive(Resource, Default)]
    struct Seen(Vec<(usize, [f32; 3], bool, bool)>);

    #[derive(Component)]
    struct Number(usize);

    #[allow(clippy::type_complexity)]
    fn look(things: Query<(&Number, Ref<GlobalTransform>, Option<Ref<TransformTreeChanged>>)>, mut seen: ResMut<Seen>) {
        seen.0 = things
            .iter()
            .map(|(n, place, tree)| (n.0, place.translation().to_array(), place.is_changed(), tree.is_some_and(|t| t.is_changed())))
            .collect();
        seen.0.sort_by_key(|s| s.0);
    }

    fn app(columns: bool) -> App {
        let mut app = App::new();
        app.add_plugins((TaskPoolPlugin::default(), TransformPlugin, AssetPlugin::default(), bevy::mesh::MeshPlugin)).init_resource::<Seen>().add_systems(Last, look);
        if columns {
            install(&mut app);
        }
        app
    }

    #[derive(Resource, Default)]
    struct Marked(Vec<usize>);

    /// Runs behind the marking by the name of Bevy's system, as the material
    /// checks do.
    fn note(things: Query<(&Number, Ref<Mesh3d>)>, mut marked: ResMut<Marked>) {
        marked.0 = things.iter().filter(|(_, mesh)| mesh.is_changed()).map(|(n, _)| n.0).collect();
        marked.0.sort_unstable();
    }

    /// 100 frames in which some of 20,000 meshes, more than the table has
    /// bits, are modified: the same objects are marked, in the same frame.
    #[test]
    fn modified_meshes_mark_their_objects_as_with_bevys_system() {
        let mut found = [Vec::new(), Vec::new()];
        for (columns, found) in [true, false].into_iter().zip(&mut found) {
            let mut app = app(columns);
            app.init_resource::<Marked>().add_systems(PostUpdate, note.after(mark_meshes));
            let mesh = || Mesh::new(bevy::mesh::PrimitiveTopology::TriangleList, Default::default());
            let handles: Vec<_> = {
                let mut meshes = app.world_mut().resource_mut::<Assets<Mesh>>();
                (0..20_000).map(|_| meshes.add(mesh())).collect()
            };
            for n in 0..3000 {
                app.world_mut().spawn((Number(n), Mesh3d(handles[n * 7 % handles.len()].clone())));
            }
            app.world_mut().spawn((Number(9999), Mesh3d(Handle::default())));
            app.update();
            for frame in 0..100usize {
                let mut meshes = app.world_mut().resource_mut::<Assets<Mesh>>();
                for i in 0..frame % 5 {
                    meshes.get_mut(&handles[(frame * 131 + i * 4099) % handles.len()]).unwrap().into_inner();
                }
                if frame % 9 == 0 {
                    meshes.insert(&Handle::default(), mesh()).unwrap();
                }
                app.update();
                found.push(app.world().resource::<Marked>().0.clone());
            }
        }
        assert_eq!(found[0], found[1]);
        assert!(found[0].iter().filter(|m| !m.is_empty()).count() > 20 && found[0].iter().any(|m| m.is_empty()));
    }

    /// 200 frames in which random things move, get a parent, lose it, come
    /// and go: after each, every thing is at the same place as with Bevy's
    /// systems, and the same places and hierarchies count as changed.
    #[test]
    fn things_move_as_with_bevys_systems() {
        let mut apps = [app(true), app(false)];
        let mut things: Vec<Vec<Entity>> = vec![Vec::new(); 2];
        let mut state = 11u32;
        let mut random = move |n: usize| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 8) as usize % n
        };
        let (mut changes, mut quiet) = (0, 0);
        for frame in 0..200 {
            let steps = if frame == 0 { 300 } else { random(12) };
            for _ in 0..steps {
                let count = things[0].len();
                let (what, a, b, x) = (random(8), random(count.max(1)), random(count.max(1)), random(1000) as f32);
                for (app, things) in apps.iter_mut().zip(&mut things) {
                    let world = app.world_mut();
                    if count < 40 || what == 0 {
                        things.push(world.spawn((Number(count), Transform::from_xyz(x, 0., 1.))).id());
                        continue;
                    }
                    // Despawned things and their children stay in the list.
                    let alive = |world: &World, e: Entity| world.get_entity(e).is_ok();
                    if !alive(world, things[a]) || !alive(world, things[b]) {
                        continue;
                    }
                    match what {
                        1..=3 => world.get_mut::<Transform>(things[a]).unwrap().translation.y += x,
                        // Only a later thing goes below an earlier one: no circle.
                        4 | 5 if a > b => _ = world.entity_mut(things[a]).insert(ChildOf(things[b])),
                        6 => _ = world.entity_mut(things[a]).remove::<ChildOf>(),
                        7 if x < 100. => world.entity_mut(things[a]).despawn(),
                        _ => {}
                    }
                }
            }
            for app in &mut apps {
                app.update();
            }
            let [new, old] = &apps;
            let (new, old) = (&new.world().resource::<Seen>().0, &old.world().resource::<Seen>().0);
            assert_eq!(new, old, "frame {frame}");
            let moved = new.iter().filter(|s| s.2).count();
            changes += moved;
            quiet += usize::from(moved == 0);
            assert!(new.iter().any(|s| s.3) || moved == 0);
        }
        assert!(changes > 1000 && quiet > 5, "{changes} {quiet}");
    }
}
