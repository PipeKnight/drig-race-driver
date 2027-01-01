//! The race start-light board and the route's shipped start sequence, moved out of main.rs (FIDELITY_BACKLOG row 143).

use super::*;

/// The material ID varies; its authored emissive binding identifies the board.
pub(crate) const BOARD_MAP: &str = "start_lights_e.tga";

/// Zero-based index into the route's sequence. Stage zero is dark; the
/// object's default emissive map is a composite with *both* rows lit.
#[derive(Resource)]
pub(crate) struct StartLights {
    pub(crate) name: String,
    pub(crate) material: Handle<StandardMaterial>,
    pub(crate) textures: Vec<Handle<Image>>,
    pub(crate) stage: usize,
}

#[derive(Event)]
struct StageChanged {
    stage: usize,
    texture: Handle<Image>,
}

type WriterSlots<M> = fn(&mut M) -> (&mut Handle<Image>, Option<&mut StandardMaterial>);

impl StartLights {
    /// The authored scenery and reflection passes sample their own non-sRGB
    /// maps, not StandardMaterial's emissive slot. Prepare each writer's
    /// views once with its own sampler; switch handles only on stage changes.
    pub(crate) fn bind_writer<M: Asset>(
        &self,
        commands: &mut Commands,
        images: &mut Assets<Image>,
        materials: &mut Assets<M>,
        handle: &Handle<M>,
        slots: WriterSlots<M>,
    ) {
        let mut material = materials.get_mut(handle).expect("new start-light material");
        let (target, base) = slots(&mut material);
        let sampler = images.get(&*target).expect("start-light emission map").sampler.clone();
        let textures: Vec<_> = self.textures.iter().map(|texture| {
            let mut view = images.get(texture).expect("loaded start-light stage").clone();
            view.texture_descriptor.format = view.texture_descriptor.format.remove_srgb_suffix();
            view.sampler = sampler.clone();
            view.asset_usage = bevy::asset::RenderAssetUsages::RENDER_WORLD;
            images.add(view)
        }).collect();
        *target = textures[self.stage].clone();
        if let Some(base) = base {
            base.emissive_texture = Some(self.textures[self.stage].clone());
        }
        if crate::settings::diagnostics().present_trace {
            println!("start_lights writer={} stages={}", std::any::type_name::<M>(), textures.len());
        }
        let handle = handle.clone();
        commands.add_observer(move |event: On<StageChanged>, mut assets: ResMut<Assets<M>>| {
            if let Some(mut writer) = assets.get_mut(&handle) {
                let (target, base) = slots(&mut writer);
                *target = textures[event.stage].clone();
                // At dusk the mapped pass blends back to its cloned PBR base.
                if let Some(base) = base {
                    base.emissive_texture = Some(event.texture.clone());
                }
            }
        });
    }
}

/// The route's shipped stage textures and race countdown. Defaults to
/// Donington (startlights_lights_horizontal, 6 stages over 4.0 s); Nürburgring
/// and Istanbul Park ship 7 stages over 5.0 s.
#[derive(Resource, Clone, Debug)]
pub(crate) struct StartSequence {
    pub(crate) textures: Vec<String>,
    pub(crate) seconds: f64,
}
impl Default for StartSequence {
    fn default() -> Self {
        Self {
            textures: START_LIGHT_TEXTURES.map(String::from).to_vec(),
            seconds: START_SEQUENCE_SECONDS,
        }
    }
}
impl StartSequence {
    pub(crate) fn load(root: &Path, route: &Route) -> Result<Self, Box<dyn std::error::Error>> {
        let shipped = grid_tools::start_lights::load(root, route)?;
        Ok(Self {
            textures: shipped.stages,
            seconds: f64::from(shipped.seconds),
        })
    }

    pub(crate) fn for_view(root: &Path, route: &Route, driving: bool) -> Result<Self, Box<dyn std::error::Error>> {
        match Self::load(root, route) {
            Err(error)
                if !driving
                    && error.downcast_ref::<std::io::Error>().is_some_and(|e| e.kind() == std::io::ErrorKind::NotFound) =>
            {
                // Scene-only layouts such as the front-end garages have no
                // countdown data. They may still be viewed with a fixed camera.
                Ok(Self::default())
            }
            sequence => sequence,
        }
    }
}
pub(crate) const START_LIGHT_TEXTURES: [&str; 6] = [
    "start_lights_1_e.tga",
    "start_lights_2_e.tga",
    "start_lights_3_e.tga",
    "start_lights_4_e.tga",
    "start_lights_5_e.tga",
    "start_lights_7_e.tga",
];
pub(crate) const START_SEQUENCE_SECONDS: f64 = 4.0;
pub(crate) const RED_BEATS: usize = 2;

/// From the start of the lights to GO: two one-second beats on every track
/// (0x6CE350 sets the interval, 0x6CE070 skips to the red row [D]). The
/// shipped sequence time is not used by the original; it stays the port's
/// hold for a race that starts without the grid presentation (AUTHORED).
pub(crate) const LIGHTS_SECONDS: f64 = RED_BEATS as f64;

/// The live board binds the entire pre-green range in a single advance
/// and skips to the last two one-second intervals (0x006CE070). Keep the
/// race clock independent: the earlier part of a longer grid hold is dark.
pub(crate) fn red_elapsed(left: u32) -> Option<f64> {
    let dt = f64::from(grid_tools::source_vehicle::DELTA);
    let ticks = (RED_BEATS as f64 / dt).ceil() as u32;
    ticks.checked_sub(left).map(|elapsed| f64::from(elapsed) * dt)
}

pub(crate) fn start_light_stage(
    phase: Option<&grid_tools::time_trial::Phase>,
    stages: usize,
) -> usize {
    use grid_tools::time_trial::Phase;
    let green = stages.saturating_sub(1);
    match phase {
        Some(Phase::Countdown(left)) if red_elapsed(*left).is_some() => green.saturating_sub(1),
        Some(Phase::Running | Phase::Finished(_)) => green,
        _ => 0,
    }
}
pub(crate) fn update_start_lights(
    mut commands: Commands,
    trial: Option<Res<time_trial::Trial>>,
    lights: Option<ResMut<StartLights>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    grid_presentation: Option<Res<race_start::Presentation>>,
    replay: Option<Res<crate::replay::Replay>>,
) {
    let Some(mut lights) = lights else {
        return;
    };
    // The race behind a saved replay never starts; the lights show what they
    // show in every replay after a race.
    let stages = lights.textures.len();
    let stage = if replay.is_some_and(|r| r.is_saved()) {
        stages.saturating_sub(1)
    } else {
        let trial = trial.as_ref().filter(|_| grid_presentation.as_ref().is_none_or(|p| p.lights()));
        start_light_stage(trial.map(|t| t.state.phase()), stages)
    };
    if stage != lights.stage {
        lights.stage = stage;
        if crate::settings::diagnostics().present_trace {
            println!("start_lights stage={} phase={:?}", stage + 1, trial.as_ref().map(|t| t.state.phase()));
        }
        let texture = lights.textures[stage].clone();
        if let Some(mut m) = materials.get_mut(&lights.material) {
            m.emissive_texture = Some(texture.clone());
        }
        commands.trigger(StageChanged { stage, texture });
    }
}

#[test]
fn stage_changes_reach_independent_writer_maps_and_reset_without_new_images() {
    use bevy::ecs::system::RunSystemOnce;
    use bevy::render::render_resource::TextureFormat;
    use grid_tools::time_trial::Mode;
    #[derive(Asset, TypePath)]
    struct Writer {
        encoded: Handle<Image>,
        base: StandardMaterial,
    }
    let mut world = World::new();
    let mut images = Assets::<Image>::default();
    let mut materials = Assets::<StandardMaterial>::default();
    let mut writers = Assets::<Writer>::default();
    let textures: Vec<_> = (0..4).map(|_| images.add(Image::default())).collect();
    let mut writer_map = Image::default();
    writer_map.texture_descriptor.format = TextureFormat::Rgba8Unorm;
    let writer = writers.add(Writer {
        encoded: images.add(writer_map),
        base: StandardMaterial::default(),
    });
    let lights = StartLights {
        name: "objects/board".into(),
        material: materials.add(StandardMaterial::default()),
        textures,
        stage: 0,
    };
    lights.bind_writer(&mut world.commands(), &mut images, &mut writers, &writer, |m| {
        (&mut m.encoded, Some(&mut m.base))
    });
    world.insert_resource(materials);
    world.insert_resource(writers);
    world.insert_resource(lights);
    world.insert_resource(time_trial::Trial::new(1, Mode::Wheels, false).unwrap());
    world.flush();
    let map = |world: &World| {
        let board = world.resource::<StartLights>();
        let copy = world.resource::<Assets<Writer>>().get(&writer).unwrap();
        assert_eq!(copy.base.emissive_texture.as_ref(), Some(&board.textures[board.stage]));
        copy.encoded.clone()
    };
    let dark = map(&world);
    assert_eq!(images.get(&dark).unwrap().texture_descriptor.format, TextureFormat::Rgba8Unorm);
    let check = |world: &mut World, stage| {
        world.run_system_once(update_start_lights).unwrap();
        let board = world.resource::<StartLights>();
        let source = world.resource::<Assets<StandardMaterial>>().get(&board.material).unwrap();
        assert_eq!(source.emissive_texture.as_ref(), Some(&board.textures[stage]));
        map(world)
    };
    for _ in 0..100 {
        world.resource_mut::<time_trial::Trial>().state.countdown_tick();
    }
    let red = check(&mut world, 2);
    for _ in 0..100 {
        world.resource_mut::<time_trial::Trial>().state.countdown_tick();
    }
    let green = check(&mut world, 3);
    assert!(dark != red && red != green && green != dark);
    world.resource_mut::<time_trial::Trial>().state.reset();
    assert_eq!(check(&mut world, 0), dark);
    world.insert_resource(crate::replay::Replay::saved_for_test());
    assert_eq!(check(&mut world, 3), green);
}
