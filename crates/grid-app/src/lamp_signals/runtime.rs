//! Consumed optional lamp state/material adapter. Native focus/ancestry/gamma remain unproved.
use super::{Atlas, Fades, Mode};
use crate::lamp_association::{BankKey, Receipt};
use crate::lamp_sections::{DISCS, Role, Signal};
use bevy::{asset::AssetId, prelude::*};
use std::{cell::Cell, collections::HashMap};

#[derive(Resource, Default)]
pub(crate) struct State {
    slots: Vec<Fades>,
    epoch: Option<(u64, u64)>,
    /// The levels follow the race or its replay; else they are a diagnostic
    /// mode's constants. A saved replay shows a race that never ran a tick.
    follows: bool,
}
impl State {
    pub(crate) fn constant(&mut self, mode: Mode, count: usize) {
        let values = match mode {
            Mode::Headlights => [0.7, 0., 0.],
            Mode::Brake => [0., 0.7, 0.],
            Mode::Reverse => [0., 0., 1.],
            _ => [0.; 3],
        };
        self.slots = vec![Fades(values); count];
        self.epoch = None;
        self.follows = mode == Mode::Live;
    }
    pub(super) fn invalidate(&mut self) {
        self.slots.clear();
        self.epoch = None;
    }
    pub(super) fn advance(
        &mut self,
        segment: u64,
        tick: u64,
        inputs: &[[bool; 3]],
    ) -> Result<(), &'static str> {
        if self.epoch == Some((segment, tick)) {
            return Ok(());
        }
        let reset = self.epoch.is_none_or(|(s, t)| s != segment || tick < t);
        if !reset && self.slots.len() != inputs.len() {
            return Err("lamp field slot count changed within segment");
        }
        if reset {
            self.slots = vec![Fades::default(); inputs.len()];
        }
        let last = self
            .epoch
            .filter(|(s, t)| *s == segment && *t <= tick)
            .map(|x| x.1)
            .unwrap_or(tick.saturating_sub(1));
        let dt = tick.saturating_sub(last) as f32 * grid_tools::source_vehicle::DELTA;
        for (f, input) in self.slots.iter_mut().zip(inputs) {
            f.step(dt, *input, Fades::CAPS);
        }
        self.epoch = Some((segment, tick));
        self.follows = true;
        Ok(())
    }
    /// The level of a lamp. In a replay `replayed` holds the shown car's
    /// main lamps, brake and reverse gear.
    fn value(&self, slot: usize, role: Role, replayed: Option<[f32; 3]>) -> Option<f32> {
        let f = self.shown(slot, replayed)?;
        Some(match role {
            Role::Front | Role::Rear => f[0],
            Role::Brake => f[1],
            Role::Reverse => f[2],
            Role::Combi => (f[0] + f[1]).min(2.),
        })
    }
    /// The main, brake and reversing levels behind [`Self::value`].
    fn shown(&self, slot: usize, replayed: Option<[f32; 3]>) -> Option<[f32; 3]> {
        let mut f = self.slots.get(slot)?.0;
        if let Some(on) = replayed
            && self.follows
        {
            f = std::array::from_fn(|i| on[i] * Fades::CAPS[i]);
        }
        Some(f)
    }
    #[cfg(test)]
    pub(super) fn levels(&self, slot: usize) -> Option<[f32; 3]> {
        self.slots.get(slot).map(|x| x.0)
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Signed {
    Off,
    Positive(f32),
    Broken,
}
fn signed(level: f32, reachable: bool, broken: bool) -> Signed {
    if broken {
        Signed::Broken
    } else if !reachable || level == 0. {
        Signed::Off
    } else {
        Signed::Positive(level)
    }
}
/// The value of a part outside the lamp joints (0x907500): the longest run of
/// equal values in the ascending list; of equal runs the first, the smaller
/// value. A broken lamp counts as -1, the cold brake discs as 0.
fn most_frequent(mut values: Vec<f32>) -> f32 {
    values.sort_by(f32::total_cmp);
    let (mut best, mut longest) = (0., 0);
    for run in values.chunk_by(|a, b| a == b) {
        if run.len() > longest {
            (best, longest) = (run[0], run.len());
        }
    }
    best
}
impl Signed {
    fn emission(self) -> f32 {
        match self {
            Self::Positive(x) => x,
            Self::Off | Self::Broken => 0.,
        }
    }
}
/// Only remove an already authenticated exact LOD prefix; no suffix role inference.
pub(crate) fn member(full: &str, lod: u8) -> Result<String, &'static str> {
    full.strip_prefix(&format!("x{lod}_"))
        .map(str::to_owned)
        .ok_or("admitted source lamp LOD prefix differs")
}
#[derive(Component, Clone)]
pub(crate) struct Receiver {
    slot: usize,
    signal: Signal,
    cluster: u8,
    member: String,
    bank: BankKey,
    // App rigid attachment admission, NOT native parent-chain parity.
    reachable: bool,
}
impl Receiver {
    pub(crate) fn from_receipt(slot: usize, receipt: &Receipt) -> Result<Self, &'static str> {
        Ok(Self {
            slot,
            signal: receipt.section.signal.clone(),
            cluster: receipt.section.cluster,
            member: member(&receipt.section.joint, receipt.section.lod)?,
            bank: receipt.bank.clone(),
            reachable: true,
        })
    }
}
#[derive(Component, Default)]
pub(crate) struct Families {
    owned: HashMap<(BankKey, AssetId<StandardMaterial>), Handle<StandardMaterial>>,
    canonical: HashMap<AssetId<StandardMaterial>, Handle<StandardMaterial>>,
    settled: Option<Settled>,
}
/// What the last full pass over a part ended with. While it still holds and
/// neither the atlas, the receiver nor the reflection records changed, only the lamp's level
/// can differ: a field of twelve cars has about 660 lamp parts, and resolving
/// each of them every frame cost 0.4 ms on the main thread.
#[derive(Clone, Copy, PartialEq)]
struct Settled {
    material: AssetId<StandardMaterial>,
    original: Option<AssetId<StandardMaterial>>,
    /// The emission and exposure weight last written.
    shown: (f32, f32),
}
#[derive(Resource, Default)]
pub(crate) struct Owners(HashMap<AssetId<StandardMaterial>, Entity>);
impl Families {
    fn resolve(
        &mut self,
        entity: Entity,
        current: &Handle<StandardMaterial>,
        bank: &BankKey,
        image: Option<&Handle<Image>>,
        materials: &mut Assets<StandardMaterial>,
        owners: &mut Owners,
    ) -> Result<Option<Handle<StandardMaterial>>, &'static str> {
        if owners
            .0
            .get(&current.id())
            .is_some_and(|owner| *owner != entity)
        {
            return Err("lamp received another entity's owned material");
        }
        let source = self.canonical.get(&current.id()).unwrap_or(current).clone();
        let key = (bank.clone(), source.id());
        if let Some(handle) = self.owned.get(&key) {
            let Some(material) = materials.get(handle) else {
                return Ok(None);
            };
            // project() sets the emission (dark unless lit) once per frame;
            // here only a changed bank image is written.
            if let Some(image) = image
                && material.emissive_texture.as_ref() != Some(image)
                && let Some(mut material) = materials.get_mut(handle)
            {
                material.emissive_texture = Some(image.clone());
            }
            return Ok(Some(handle.clone()));
        }
        let Some(mut material) = materials.get(&source).cloned() else {
            return Ok(None);
        };
        // A pending bank still needs a neutral OWNED family: damage may have
        // cloned a currently lit material. Preserve its optics while dark;
        // only an actually available exact bank may replace the sampler handle.
        if let Some(image) = image {
            material.emissive_texture = Some(image.clone());
        }
        material.emissive = LinearRgba::BLACK;
        // Existing pilot adaptation, not source photometry or sampler parity.
        material.emissive_exposure_weight = 0.;
        let handle = materials.add(material);
        self.canonical.insert(handle.id(), source);
        self.owned.insert(key, handle.clone());
        owners.0.insert(handle.id(), entity);
        Ok(Some(handle))
    }
}
pub(crate) type Receivers<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        Ref<'static, Receiver>,
        &'static mut MeshMaterial3d<StandardMaterial>,
        Option<&'static mut Families>,
        Option<&'static crate::damage_parts::Original>,
    ),
>;
/// Writes a lamp's emission only when it changes: every `get_mut` marks the
/// material modified and re-prepares it (and its car-glass pane copy,
/// pane_slab.rs) on the GPU, which an unchanged lamp should not cost.
fn set_emissive(
    materials: &mut Assets<StandardMaterial>,
    handle: &Handle<StandardMaterial>,
    emissive: LinearRgba,
    exposure_weight: f32,
) {
    if materials.get(handle).is_some_and(|m| {
        m.emissive != emissive || m.emissive_exposure_weight != exposure_weight
    })
        && let Some(mut m) = materials.get_mut(handle)
    {
        m.emissive = emissive;
        m.emissive_exposure_weight = exposure_weight;
    }
}
fn dark_owned(
    entity: Entity,
    handle: &Handle<StandardMaterial>,
    owners: &Owners,
    materials: &mut Assets<StandardMaterial>,
) {
    if owners.0.get(&handle.id()) == Some(&entity)
        && let Some(weight) = materials.get(handle).map(|m| m.emissive_exposure_weight)
    {
        set_emissive(materials, handle, LinearRgba::BLACK, weight);
    }
}
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct Registries<'w> {
    owners: ResMut<'w, Owners>,
    display: Option<Res<'w, super::display::DisplayLamp>>,
    reflective: Option<ResMut<'w, crate::car_reflection_overlay::Reflective>>,
}
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct LampDamage<'w> {
    driving: Option<Res<'w, crate::Driving>>,
    fallback: Option<Res<'w, crate::damage_parts::DamageParts>>,
    replay: Option<Res<'w, crate::replay::Replay>>,
    lights: Option<Res<'w, crate::vehicle_lights::State>>,
}

impl LampDamage<'_> {
    fn replaying(&self) -> bool {
        self.replay.as_ref().is_some_and(|replay| replay.session.is_some())
    }

    /// The main lamps, brake and reverse gear of a car in the frame a replay
    /// shows. The main lamps are not recorded, as in the original; they
    /// follow the shown time of day (`le_mans_event::show`).
    fn replayed(&self, slot: usize) -> Option<[f32; 3]> {
        let session = self.replay.as_ref()?.session.as_ref()?;
        let car = session.shown.as_ref().and_then(|shown| shown.cars.get(slot));
        let [brake, reverse] = car.map_or([0.; 2], |car| car.effects.lamps);
        let main = self.lights.as_ref().is_some_and(|l| l.lamp_request(slot).unwrap_or(false));
        Some([f32::from(main), brake, reverse])
    }

    fn source_smashed(&self, slot: usize, cluster: u8) -> Option<bool> {
        if self.replaying() {
            return None;
        }
        let driving = self.driving.as_deref()?;
        // multi.cars[0] is a placeholder outside a tick.
        let runtime = if slot == 0 {
            &driving.runtime
        } else {
            driving.opponents.as_ref()?.multi.cars.get(slot)?
        };
        if !runtime.deformation_enabled {
            return None;
        }
        grid_world::deformation_publication::lamp_cluster_smashed(
            &runtime.state.car.owner.vehicle,
            cluster,
        )
    }

    /// The lamp clusters of a car the simulation knows, and those smashed.
    fn clusters(&self, slot: usize) -> [u16; 2] {
        let mut masks = [0; 2];
        // The original has twelve; one it does not have is not known.
        for cluster in 0..u16::BITS as u8 {
            if let Some(smashed) = self.source_smashed(slot, cluster) {
                masks[0] |= 1 << cluster;
                masks[1] |= u16::from(smashed) << cluster;
            }
        }
        masks
    }

    /// `asked` tells that the answer came from the parts' damage.
    fn smashed(&self, slot: usize, cluster: u8, member: &str, asked: &Cell<bool>) -> bool {
        self.source_smashed(slot, cluster).unwrap_or_else(|| {
            asked.set(true);
            self.fallback
                .as_ref()
                .is_some_and(|damage| damage.light_smashed(slot, member))
        })
    }
}

/// The lamp parts whose receiver, material or intact material changed.
type ChangedParts<'w, 's> = Query<
    'w,
    's,
    (),
    (
        With<Receiver>,
        Or<(
            Changed<Receiver>,
            Changed<MeshMaterial3d<StandardMaterial>>,
            Changed<crate::damage_parts::Original>,
        )>,
    ),
>;

/// What the lamps of all cars were last set from. While it holds, no part can
/// differ from what it shows, and the walk over them is left out.
#[derive(Default)]
pub(crate) struct Walked {
    /// Every part took the settled path in the last walk.
    settled: bool,
    /// The damage of a lit lamp came from [`crate::damage_parts::DamageParts`].
    asked: bool,
    weight: f32,
    /// Per car its levels and [`LampDamage::clusters`].
    cars: Vec<(Option<[f32; 3]>, [u16; 2])>,
}

impl Walked {
    /// Notes the present inputs; true if they are those of the last walk.
    fn same(&mut self, state: &State, damage: &LampDamage, weight: f32) -> bool {
        let mut same = self.weight == weight && self.cars.len() == state.slots.len();
        self.weight = weight;
        self.cars.resize(state.slots.len(), Default::default());
        for (slot, car) in self.cars.iter_mut().enumerate() {
            let now = (state.shown(slot, damage.replayed(slot)), damage.clusters(slot));
            same &= *car == now;
            *car = now;
        }
        same
    }
}

#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct Levels<'w, 's> {
    state: Res<'w, State>,
    walked: Local<'s, Walked>,
    intact_again: RemovedComponents<'w, 's, crate::damage_parts::Original>,
}

pub(crate) fn project(
    mut commands: Commands,
    atlas: Res<Atlas>,
    levels: Levels,
    damage: LampDamage,
    mut queries: ParamSet<(ChangedParts, Receivers)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut registries: Registries,
) {
    let Levels { state, mut walked, mut intact_again } = levels;
    let source_display = registries.display.as_ref().is_some_and(|state| state.ready);
    // Changes by other systems only: this system's own writes do not count.
    let records_changed = atlas.is_changed()
        || registries.reflective.as_ref().is_some_and(|reflective| reflective.is_changed());
    // The weight picks the shader, so it stays the same for a dark lamp:
    // braking must not switch the lamps to another pipeline.
    let weight = if source_display { super::display::DISPLAY_SIGNAL } else { 0. };
    let same = walked.same(&state, &damage, weight);
    let parts_changed = intact_again.read().count() > 0 || !queries.p0().is_empty();
    let damaged = walked.asked && damage.fallback.as_ref().is_some_and(|d| d.is_changed());
    if same && walked.settled && !records_changed && !parts_changed && !damaged {
        return;
    }
    walked.settled = true;
    let asked = Cell::new(false);
    let level = |receiver: &Receiver| {
        let slot = receiver.slot;
        let replayed = damage.replayed(slot);
        match &receiver.signal {
            Signal::Own(role) => state.value(slot, *role, replayed).map(|level| {
                // Only a lit lamp needs its damage looked up.
                let broken = level != 0. && damage.smashed(slot, receiver.cluster, &receiver.member, &asked);
                signed(level, receiver.reachable, broken).emission()
            }),
            Signal::Shared(pods) => {
                let mut values = vec![0.; DISCS];
                for pod in pods.iter() {
                    let level = state.value(slot, pod.role, replayed)?;
                    let broken = level != 0. && damage.smashed(slot, pod.cluster, &pod.member, &asked);
                    values.push(if broken { -1. } else { level });
                }
                Some(most_frequent(values).max(0.))
            }
        }
    };
    for (entity, receiver, mut material, mut families, original) in &mut queries.p1() {
        if !records_changed && !receiver.is_changed()
            && let Some(f) = families.as_mut()
            && let Some(settled) = f.settled
            && settled.material == material.0.id()
            && settled.original == original.map(|o| o.0.id())
        {
            let e = level(&receiver).unwrap_or(0.);
            let shown = (e, weight);
            // A steady lamp does not even read its material.
            if shown != settled.shown {
                set_emissive(&mut materials, &material.0, LinearRgba::rgb(e, e, e), shown.1);
                f.settled = Some(Settled { shown, ..settled });
            }
            continue;
        }
        walked.settled = false;
        // Each owned material gets its final emission once: every write marks
        // it modified and re-prepares it (and its car-glass pane copy,
        // pane_slab.rs) on the GPU, so a steady lamp must not be darkened and
        // lit again in the same frame.
        let start = material.0.clone();
        let lit = 'part: {
            if original.is_some_and(|o| {
                registries
                    .owners
                    .0
                    .get(&o.0.id())
                    .is_some_and(|owner| *owner != entity)
            }) {
                break 'part None;
            }
            // Preserve keyed optics from the exact intact source used by overlay follow.
            // A damage clone need not have its own response row; Original identifies it.
            let reflection_source = original.map_or(&material.0, |o| &o.0);
            let reflection_source = families
                .as_ref()
                .and_then(|f| f.canonical.get(&reflection_source.id()))
                .unwrap_or(reflection_source)
                .id();
            let response = registries
                .reflective
                .as_deref()
                .and_then(|r| r.0.get(&reflection_source))
                .cloned()
                .and_then(crate::car_reflection_overlay::Response::on_a_lamp);
            let image = atlas.0.get(&receiver.bank);
            let mut fresh = Families::default();
            // ALWAYS adopt before readiness. An unowned cracked material can inherit
            // emission from the current lit owned material via DamageParts::present.
            // Mutating that shared cracked source to dark is forbidden.
            let fresh = match families.as_mut() {
                Some(f) => {
                    let Ok(Some(handle)) = f.resolve(
                        entity,
                        &material.0,
                        &receiver.bank,
                        image,
                        &mut materials,
                        &mut registries.owners,
                    ) else {
                        break 'part None;
                    };
                    // A same-handle write would mark the part changed and re-extract
                    // and re-specialize it every frame.
                    if material.0 != handle {
                        material.0 = handle;
                    }
                    None
                }
                None => {
                    let Ok(Some(handle)) = fresh.resolve(
                        entity,
                        &material.0,
                        &receiver.bank,
                        image,
                        &mut materials,
                        &mut registries.owners,
                    ) else {
                        break 'part None;
                    };
                    // A same-handle write would mark the part changed and re-extract
                    // and re-specialize it every frame.
                    if material.0 != handle {
                        material.0 = handle;
                    }
                    Some(fresh)
                }
            };
            // The clone's material fields alone do not preserve this ID-keyed registry.
            // Refresh cached aliases too, including pending image/activation states.
            if let Some(ref mut reflective) = registries.reflective {
                // follow() reads Original when damaged. Refresh that alias too if
                // it is OUR intact handle; never rewrite a shared/foreign source.
                let intact = original
                    .filter(|o| registries.owners.0.get(&o.0.id()) == Some(&entity))
                    .map(|o| o.0.id());
                for target in [Some(material.0.id()), intact].into_iter().flatten() {
                    if let Some(response) = &response {
                        reflective.0.insert(target, response.clone());
                    } else {
                        reflective.0.remove(&target);
                    }
                }
            }
            // resolve() neutralizes only our owned handle even when activation or
            // atlas is missing. There is no source/shared/Original material write.
            // A part without its atlas image is resolved again until it has one.
            let lit = image.is_some().then(|| level(&receiver)).flatten();
            let e = lit.unwrap_or(0.);
            let settled = image.is_some().then(|| Settled {
                material: material.0.id(),
                original: original.map(|o| o.0.id()),
                shown: (e, weight),
            });
            match (fresh, families) {
                (Some(mut f), _) => {
                    f.settled = settled;
                    commands.entity(entity).insert(f);
                }
                (None, Some(mut f)) => f.settled = settled,
                (None, None) => {}
            }
            lit
        };
        if material.0 != start {
            dark_owned(entity, &start, &registries.owners, &mut materials);
        }
        match lit {
            Some(e) => set_emissive(&mut materials, &material.0, LinearRgba::rgb(e, e, e), weight),
            None => dark_owned(entity, &material.0, &registries.owners, &mut materials),
        }
    }
    walked.asked = asked.get();
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::camera::primitives::MeshAabb;
    fn key(bank: &str) -> BankKey {
        BankKey {
            source: bank.into(),
            resource: "same_lights_on.tga".into(),
        }
    }
    fn receiver(slot: usize, bank: &str) -> Receiver {
        Receiver {
            slot,
            signal: Signal::Own(Role::Brake),
            cluster: 6,
            member: "light_brake_pod_bl".into(),
            bank: key(bank),
            reachable: true,
        }
    }
    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<Assets<StandardMaterial>>()
            .init_resource::<Assets<Image>>()
            .init_resource::<State>()
            .init_resource::<Owners>();
        let image = app
            .world_mut()
            .resource_mut::<Assets<Image>>()
            .add(Image::default());
        app.insert_resource(Atlas([(key("actual_high"), image)].into_iter().collect()));
        app.world_mut()
            .resource_mut::<State>()
            .constant(Mode::Brake, 2);
        app.add_systems(PostStartup, project)
            .add_systems(Update, project);
        app
    }
    fn source(app: &mut App) -> Handle<StandardMaterial> {
        app.world_mut()
            .resource_mut::<Assets<StandardMaterial>>()
            .add(StandardMaterial {
                base_color: Color::srgba(0.2, 0.4, 0.6, 0.5),
                alpha_mode: AlphaMode::Blend,
                perceptual_roughness: 0.37,
                ..default()
            })
    }
    fn current(app: &App, e: Entity) -> Handle<StandardMaterial> {
        app.world()
            .get::<MeshMaterial3d<StandardMaterial>>(e)
            .unwrap()
            .0
            .clone()
    }
    #[test]
    fn actual_ecs_family_swap_original_reset_and_missing_low_do_not_leak() {
        let mut app = app();
        let base = source(&mut app);
        let original = app
            .world()
            .resource::<Assets<StandardMaterial>>()
            .get(&base)
            .unwrap()
            .clone();
        let a = app
            .world_mut()
            .spawn((receiver(0, "actual_high"), MeshMaterial3d(base.clone())))
            .id();
        let b = app
            .world_mut()
            .spawn((receiver(1, "actual_high"), MeshMaterial3d(base.clone())))
            .id();
        app.world_mut().resource_mut::<State>().slots[1] = Fades::default();
        app.update();
        let intact = current(&app, a);
        let peer = current(&app, b);
        assert_ne!(intact, peer);
        assert_ne!(intact, base);
        let owned = app.world().resource::<Assets<StandardMaterial>>().get(&intact).unwrap();
        assert_eq!(owned.alpha_mode, original.alpha_mode);
        assert_eq!(owned.base_color, original.base_color);
        assert_eq!(owned.depth_bias, original.depth_bias);
        assert_eq!(
            app.world()
                .resource::<Assets<StandardMaterial>>()
                .get(&base)
                .unwrap()
                .emissive,
            original.emissive
        );
        assert_eq!(
            app.world()
                .resource::<Assets<StandardMaterial>>()
                .get(&peer)
                .unwrap()
                .emissive,
            LinearRgba::BLACK
        );
        let cracked = app
            .world_mut()
            .resource_mut::<Assets<StandardMaterial>>()
            .add(StandardMaterial {
                base_color: Color::srgb(0.01, 0.02, 0.03),
                ..original.clone()
            });
        app.world_mut().entity_mut(a).insert((
            MeshMaterial3d(cracked.clone()),
            crate::damage_parts::Original(intact.clone()),
        ));
        app.update();
        let owned_cracked = current(&app, a);
        assert_ne!(owned_cracked, cracked);
        assert_ne!(owned_cracked, intact);
        assert_eq!(
            app.world()
                .get::<crate::damage_parts::Original>(a)
                .unwrap()
                .0,
            intact
        );
        assert_eq!(
            app.world()
                .resource::<Assets<StandardMaterial>>()
                .get(&cracked)
                .unwrap()
                .emissive,
            original.emissive
        );
        // Actual reset contract: restore Original, then remove it. Projection reuses intact ownership.
        app.world_mut()
            .entity_mut(a)
            .insert(MeshMaterial3d(intact.clone()))
            .remove::<crate::damage_parts::Original>();
        app.update();
        assert_eq!(current(&app, a), intact);
        // Same raw resource name in a different bank is NOT permission to reuse high.
        app.world_mut()
            .entity_mut(a)
            .insert(receiver(0, "actual_low_missing"));
        let assets = app.world().resource::<Assets<StandardMaterial>>().len();
        app.update();
        let pending_low = current(&app, a);
        assert_ne!(pending_low, intact);
        assert_eq!(
            app.world().resource::<Assets<StandardMaterial>>().len(),
            assets + 1
        );
        assert_eq!(
            app.world()
                .resource::<Assets<StandardMaterial>>()
                .get(&pending_low)
                .unwrap()
                .emissive,
            LinearRgba::BLACK
        );
        let low_image = app
            .world_mut()
            .resource_mut::<Assets<Image>>()
            .add(Image::default());
        app.world_mut()
            .resource_mut::<Atlas>()
            .0
            .insert(key("actual_low_missing"), low_image.clone());
        app.update();
        let low = current(&app, a);
        assert_eq!(
            low, pending_low,
            "exact image readiness updates our pending owned family"
        );
        assert_ne!(low, intact);
        assert_eq!(
            app.world()
                .resource::<Assets<StandardMaterial>>()
                .get(&low)
                .unwrap()
                .emissive_texture,
            Some(low_image)
        );
        app.world_mut()
            .entity_mut(a)
            .insert(receiver(0, "actual_high"));
        app.update();
        assert_eq!(current(&app, a), intact);
        assert_eq!(current(&app, b), peer);
        let m = app
            .world()
            .resource::<Assets<StandardMaterial>>()
            .get(&intact)
            .unwrap();
        assert_eq!(m.alpha_mode, original.alpha_mode);
        assert_eq!(m.perceptual_roughness, original.perceptual_roughness);
    }
    #[test]
    fn lit_owned_damage_clone_is_adopted_dark_before_missing_state_and_bank() {
        let mut app = app();
        let base = source(&mut app);
        let entity = app
            .world_mut()
            .spawn((receiver(0, "actual_high"), MeshMaterial3d(base.clone())))
            .id();
        app.update();
        let intact = current(&app, entity);
        let lit = app
            .world()
            .resource::<Assets<StandardMaterial>>()
            .get(&intact)
            .unwrap()
            .clone();
        assert_eq!(lit.emissive, LinearRgba::rgb(0.7, 0.7, 0.7));
        // Same operation as damage_parts.rs1256..1266: clone CURRENT lit
        // material, change damage base texture, cache it, retain Original(base).
        let cracked = app
            .world_mut()
            .resource_mut::<Assets<StandardMaterial>>()
            .add(StandardMaterial {
                base_color_texture: Some(Handle::default()),
                ..lit.clone()
            });
        app.world_mut().entity_mut(entity).insert((
            MeshMaterial3d(cracked.clone()),
            crate::damage_parts::Original(intact.clone()),
        ));
        app.world_mut().resource_mut::<State>().invalidate();
        app.world_mut().resource_mut::<Atlas>().0.clear();
        app.update();
        let adopted = current(&app, entity);
        assert_ne!(adopted, cracked);
        assert_ne!(adopted, intact);
        let materials = app.world().resource::<Assets<StandardMaterial>>();
        assert_eq!(materials.get(&adopted).unwrap().emissive, LinearRgba::BLACK);
        assert_eq!(
            materials.get(&cracked).unwrap().emissive,
            lit.emissive,
            "shared cracked cache must remain untouched"
        );
        assert_eq!(
            app.world()
                .get::<crate::damage_parts::Original>(entity)
                .unwrap()
                .0,
            intact
        );
        assert_eq!(materials.get(&base).unwrap().emissive, LinearRgba::BLACK);
        assert_eq!(
            materials.get(&intact).unwrap().emissive,
            lit.emissive,
            "Original family untouched by cracked adoption"
        );
        // Exact bank returns while activation is still absent: no stale glow.
        let image = app
            .world_mut()
            .resource_mut::<Assets<Image>>()
            .add(Image::default());
        app.world_mut()
            .resource_mut::<Atlas>()
            .0
            .insert(key("actual_high"), image.clone());
        app.update();
        assert_eq!(current(&app, entity), adopted);
        assert_eq!(
            app.world()
                .resource::<Assets<StandardMaterial>>()
                .get(&adopted)
                .unwrap()
                .emissive,
            LinearRgba::BLACK
        );
        // Once both inputs exist, update the same OWNED family only.
        app.world_mut()
            .resource_mut::<State>()
            .constant(Mode::Brake, 2);
        app.update();
        assert_eq!(current(&app, entity), adopted);
        let materials = app.world().resource::<Assets<StandardMaterial>>();
        assert_eq!(materials.get(&adopted).unwrap().emissive, lit.emissive);
        assert_eq!(
            materials.get(&adopted).unwrap().emissive_texture,
            Some(image)
        );
        assert_eq!(materials.get(&cracked).unwrap().emissive, lit.emissive);
    }
    #[test]
    fn absent_material_readiness_retries_and_foreign_owned_handle_is_not_adopted() {
        let mut app = app();
        let missing = Handle::<StandardMaterial>::default();
        let e = app
            .world_mut()
            .spawn((receiver(0, "actual_high"), MeshMaterial3d(missing.clone())))
            .id();
        app.update();
        assert!(app.world().get::<Families>(e).is_none());
        assert_eq!(current(&app, e), missing);
        let base = source(&mut app);
        app.world_mut()
            .entity_mut(e)
            .insert(MeshMaterial3d(base.clone()));
        app.update();
        let owned = current(&app, e);
        assert_ne!(owned, base);
        let other = app
            .world_mut()
            .spawn((receiver(1, "actual_high"), MeshMaterial3d(owned.clone())))
            .id();
        let count = app.world().resource::<Assets<StandardMaterial>>().len();
        app.update();
        assert!(app.world().get::<Families>(other).is_none());
        assert_eq!(
            app.world().resource::<Assets<StandardMaterial>>().len(),
            count
        );
    }
    #[test]
    fn per_slot_clock_and_signed_override_are_source_ordered() {
        let mut s = State::default();
        s.advance(0, 0, &[[false, false, false], [false, false, false]])
            .unwrap();
        s.advance(0, 1, &[[false, true, false], [true, false, true]])
            .unwrap();
        let before = s.levels(0);
        s.advance(0, 1, &[[false, false, true], [false, true, false]])
            .unwrap();
        assert_eq!(s.levels(0), before);
        assert_ne!(s.levels(0), s.levels(1));
        assert_eq!(signed(0.7, false, false), Signed::Off);
        assert_eq!(signed(0.7, false, true), Signed::Broken);
        assert_eq!(signed(0.7, true, false), Signed::Positive(0.7));
        s.advance(1, 0, &[[false, false, false], [false, false, false]])
            .unwrap();
        assert_eq!(s.levels(0), Some([0.; 3]));
        assert_eq!(s.levels(1), Some([0.; 3]));
        assert_eq!(
            member("x2_light_2_brake_pod_bl", 2).unwrap(),
            "light_2_brake_pod_bl"
        );
        assert!(member("x3_light_pod_bl", 2).is_err());
        assert_eq!(member("x2_light_pod_bl\t", 2).unwrap(), "light_pod_bl\t");
    }
    #[test]
    fn actual_batcher_first_registration_sees_owned_handles() {
        let mut app = app();
        assert!(
            crate::car_batch::enabled(),
            "CPU fixture requires production batch install enabled; do not mutate ENV"
        );
        app.init_resource::<Assets<Mesh>>()
            .add_message::<AssetEvent<Mesh>>();
        crate::car_batch::install(&mut app);
        let base = app
            .world_mut()
            .resource_mut::<Assets<StandardMaterial>>()
            .add(StandardMaterial::default());
        let mesh = Mesh::from(Cuboid::new(1., 1., 1.));
        let bounds = mesh.compute_aabb().unwrap();
        let mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(mesh);
        let mut entities = Vec::new();
        for slot in [0, 1] {
            let e = app
                .world_mut()
                .spawn((
                    receiver(slot, "actual_high"),
                    Mesh3d(mesh.clone()),
                    MeshMaterial3d(base.clone()),
                    Transform::IDENTITY,
                    Visibility::Inherited,
                    bounds,
                    crate::OpponentPart {
                        car: slot,
                        rest: Mat4::IDENTITY,
                        wheel: None,
                        lost_with_wheel: false,
                    },
                ))
                .id();
            entities.push(e);
        }
        app.update();
        let owned: Vec<_> = entities.iter().map(|e| current(&app, *e)).collect();
        assert_ne!(owned[0], owned[1]);
        assert!(owned.iter().all(|h| h != &base));
        for _ in 0..5 {
            app.update();
        }
        let world = app.world_mut();
        let mut q = world.query::<(&crate::car_batch::Batch, &MeshMaterial3d<StandardMaterial>)>();
        let batches: Vec<_> = q.iter(world).map(|(b, m)| (b.car, m.0.clone())).collect();
        assert_eq!(
            batches.len(),
            2,
            "actual production batches must exist; no vacuous pass"
        );
        assert!(batches.iter().all(|(_, m)| m != &base));
        for (slot, handle) in owned.iter().enumerate() {
            assert!(batches.iter().any(|(car, m)| *car == slot && m == handle));
        }
        // No substitute classifier: this App actually installs the production car_batch systems.
    }
    /// A replay shows the brake and reverse gear of its own time for the
    /// player and an opponent, the held race's main lamps, and leaves the live
    /// levels as they were. Paused, rewound or slow: only the shown frame counts.
    #[test]
    fn a_shared_part_takes_the_most_frequent_value_and_a_tie_the_smaller() {
        assert_eq!(most_frequent([[0.; 4].as_slice(), &[0.7; 6]].concat()), 0.7);
        assert_eq!(most_frequent([[0.; 4].as_slice(), &[0.7; 4]].concat()), 0.);
        // Three of six lamps broken: the dark discs are the longest run.
        assert_eq!(most_frequent([[0.; 4].as_slice(), &[0.7; 3], &[-1.; 3]].concat()), 0.);
        assert_eq!(most_frequent([[0.; 4].as_slice(), &[-1.; 6]].concat()), -1.);
    }

    #[test]
    fn a_replay_lights_the_lamps_of_the_shown_frame() {
        use crate::replay::{Kind, Origin, Replay, frame, stream};

        let mut replay = Replay::new(stream::Stream::new(stream::Limits::default(), None), None);
        let mut encoder = frame::Encoder::default();
        for tick in [3, 5] {
            let bytes = encoder.encode(&frame::tests::snapshot(tick), replay.stream.next());
            replay.stream.push(tick, &bytes);
        }
        let mut app = app();
        // The live race: the main lamps and the player's brake are on.
        let mut state = State::default();
        state.advance(0, 0, &[[false; 3]; 2]).unwrap();
        for tick in 1..=4 {
            state.advance(0, tick, &[[true, true, false], [true, false, false]]).unwrap();
        }
        let lights = |on| crate::vehicle_lights::State::new(grid_tools::time_of_day::Mode::None, 2, Some(on));
        app.insert_resource(state).insert_resource(replay).insert_resource(lights(true));
        let mut lamps = Vec::new();
        for slot in 0..2 {
            for role in [Role::Brake, Role::Reverse, Role::Rear, Role::Combi] {
                let base = source(&mut app);
                let receiver = Receiver { signal: Signal::Own(role), ..receiver(slot, "actual_high") };
                lamps.push(app.world_mut().spawn((receiver, MeshMaterial3d(base))).id());
            }
        }
        let shown = |app: &mut App| -> Vec<f32> {
            app.update();
            let materials = app.world().resource::<Assets<StandardMaterial>>();
            lamps.iter().map(|&e| materials.get(&current(app, e)).unwrap().emissive.red).collect()
        };
        let near = |a: Vec<f32>, b: [f32; 8]| {
            assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-6), "{a:?} instead of {b:?}");
        };
        let live = [0.7, 0., 0.7, 1.4, 0., 0., 0.7, 0.7];
        near(shown(&mut app), live);

        let views = crate::camera::Views::fallback();
        assert!(app.world_mut().resource_mut::<Replay>().start(Kind::Instant, Origin::Race, false, &views));
        near(shown(&mut app), [0., 0., 0.7, 0.7, 0., 0., 0.7, 0.7]);
        for (player, other) in [([0., 1.], [1., 0.]), ([1., 0.], [0., 0.]), ([0.5, 0.], [0., 0.])] {
            let mut frame = frame::tests::snapshot(3);
            frame.cars.truncate(2);
            frame.cars[0].effects.lamps = player;
            frame.cars[1].effects.lamps = other;
            app.world_mut().resource_mut::<Replay>().session.as_mut().unwrap().shown = Some(frame);
            let car = |[brake, reverse]: [f32; 2]| [0.7 * brake, reverse, 0.7, 0.7 + 0.7 * brake];
            let (a, b) = (car(player), car(other));
            near(shown(&mut app), [a[0], a[1], a[2], a[3], b[0], b[1], b[2], b[3]]);
        }
        // The main lamps are those of the shown time of day.
        app.insert_resource(lights(false));
        near(shown(&mut app), [0.35, 0., 0., 0.35, 0., 0., 0., 0.]);
        app.world_mut().resource_mut::<Replay>().session = None;
        near(shown(&mut app), live);

        // A saved replay: the race behind it never ran a tick.
        let of = |mode| {
            let mut state = State::default();
            state.constant(mode, 2);
            state
        };
        app.insert_resource(of(Mode::Live)).insert_resource(lights(true));
        near(shown(&mut app), [0.; 8]);
        assert!(app.world_mut().resource_mut::<Replay>().start(Kind::Full, Origin::Saved, false, &views));
        let mut frame = frame::tests::snapshot(3);
        frame.cars.truncate(2);
        frame.cars[0].effects.lamps = [1., 0.];
        frame.cars[1].effects.lamps = [0., 1.];
        app.world_mut().resource_mut::<Replay>().session.as_mut().unwrap().shown = Some(frame);
        near(shown(&mut app), [0.7, 0., 0.7, 1.4, 0., 1., 0.7, 0.7]);
        // A diagnostic mode keeps its constants.
        app.insert_resource(of(Mode::Brake));
        near(shown(&mut app), [0.7, 0., 0., 0.7, 0.7, 0., 0., 0.7]);
    }
    /// A settled part takes the short way: nothing is written while it is
    /// steady, and its level, its bank image and a swapped material still arrive.
    #[test]
    fn a_settled_lamp_writes_nothing_and_still_follows_level_image_and_material() {
        #[derive(Resource, Default)]
        struct Writes(usize);
        fn count(mut messages: MessageReader<AssetEvent<StandardMaterial>>, mut writes: ResMut<Writes>) {
            writes.0 += messages.read().filter(|m| matches!(m, AssetEvent::Modified { .. })).count();
        }
        let mut app = app();
        app.add_plugins(bevy::asset::AssetPlugin::default())
            .init_asset::<StandardMaterial>()
            .init_resource::<Writes>()
            .add_systems(Last, count);
        let base = source(&mut app);
        let lamp = app.world_mut().spawn((receiver(0, "actual_high"), MeshMaterial3d(base.clone()))).id();
        let emission = |app: &App| {
            let handle = current(app, lamp);
            app.world().resource::<Assets<StandardMaterial>>().get(&handle).unwrap().emissive.red
        };
        for _ in 0..4 {
            app.update();
        }
        assert!(app.world().get::<Families>(lamp).unwrap().settled.is_some());
        assert!((emission(&app) - 0.7).abs() < 1e-6);
        let before = app.world().resource::<Writes>().0;
        for _ in 0..5 {
            app.update();
        }
        assert_eq!(app.world().resource::<Writes>().0, before, "a steady lamp is not written");
        // Nor is it looked at: this mark would be replaced.
        app.world_mut().get_mut::<Families>(lamp).unwrap().settled = None;
        app.update();
        assert!(app.world().get::<Families>(lamp).unwrap().settled.is_none());

        app.world_mut().resource_mut::<State>().constant(Mode::Off, 2);
        app.update();
        assert_eq!(emission(&app), 0.);
        app.world_mut().resource_mut::<State>().constant(Mode::Brake, 2);
        app.update();
        assert!((emission(&app) - 0.7).abs() < 1e-6);

        let image = app.world_mut().resource_mut::<Assets<Image>>().add(Image::default());
        app.world_mut().resource_mut::<Atlas>().0.insert(key("actual_high"), image.clone());
        app.update();
        let owned = current(&app, lamp);
        let texture = |app: &App| app.world().resource::<Assets<StandardMaterial>>().get(&current(app, lamp)).unwrap().emissive_texture.clone();
        assert_eq!(texture(&app), Some(image.clone()));

        let other = source(&mut app);
        app.world_mut().get_mut::<MeshMaterial3d<StandardMaterial>>(lamp).unwrap().0 = other.clone();
        app.update();
        let swapped = current(&app, lamp);
        assert!(swapped != other && swapped != owned, "the new material gets its own copy");
        assert!((emission(&app) - 0.7).abs() < 1e-6);
        assert_eq!(texture(&app), Some(image));
    }
}
