//! The race start-light board and the route's shipped start sequence, moved out of main.rs (FIDELITY_BACKLOG row 143).

use super::*;

/// Start-light board of the route's track (`start_lights.xml`). The emissive
/// texture is swapped per stage; `stage` 0 is the idle board.
#[derive(Resource)]
pub(crate) struct StartLights {
    pub(crate) material: Handle<StandardMaterial>,
    /// Idle, then the shipped stages.
    pub(crate) textures: Vec<Handle<Image>>,
    pub(crate) stage: usize,
}
/// The route's shipped start-light sequence: stage textures after the idle
/// board and its time, which is also the race countdown. Defaults to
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
            textures: std::iter::once(START_LIGHT_TEXTURES[0].to_owned())
                .chain(shipped.stages)
                .collect(),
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
pub(crate) const START_LIGHT_TEXTURES: [&str; 7] = [
    "start_lights_e.tga",
    "start_lights_1_e.tga",
    "start_lights_2_e.tga",
    "start_lights_3_e.tga",
    "start_lights_4_e.tga",
    "start_lights_5_e.tga",
    "start_lights_7_e.tga",
];
pub(crate) const START_SEQUENCE_SECONDS: f64 = 4.0;


/// Stage of the start-light board: stages 1..n-1 come on across the race
/// countdown, the last stage (the green row) shows for 3 s from GO, otherwise
/// idle. Mapping of the shipped "n stages over t s" to the countdown is [I]:
/// Donington 1..5 then texture 7, Nürburgring and Istanbul Park 1..6 then 7.
pub(crate) fn start_light_stage(
    phase: Option<(&grid_tools::time_trial::Phase, f64)>,
    seconds: f64,
    stages: usize,
) -> usize {
    use grid_tools::time_trial::Phase;
    let lit = stages.saturating_sub(1).max(1);
    match phase {
        Some((Phase::Countdown(left), _)) => {
            let remaining = f64::from(*left) * f64::from(grid_tools::source_vehicle::DELTA);
            let elapsed = (seconds - remaining).max(0.);
            ((elapsed / (seconds / lit as f64)) as usize + 1).min(lit)
        }
        Some((Phase::Running, elapsed)) if elapsed < 3. => stages,
        _ => 0,
    }
}
pub(crate) fn update_start_lights(
    trial: Option<Res<time_trial::Trial>>,
    lights: Option<ResMut<StartLights>>,
    start: Option<Res<StartSequence>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    grid_presentation: Option<Res<race_start::Presentation>>,
) {
    let Some(mut lights) = lights else {
        return;
    };
    let seconds = start.map_or(START_SEQUENCE_SECONDS, |s| s.seconds);
    let stage = start_light_stage(
        trial.as_ref().filter(|_| grid_presentation.as_ref().is_none_or(|p| p.lights()))
            .map(|t| (t.state.phase(), t.state.elapsed())),
        seconds,
        lights.textures.len() - 1,
    );
    if stage != lights.stage {
        lights.stage = stage;
        if let Some(mut m) = materials.get_mut(&lights.material) {
            m.emissive_texture = Some(lights.textures[stage].clone());
        }
    }
}
