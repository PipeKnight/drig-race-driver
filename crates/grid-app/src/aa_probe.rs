//! Anti-aliasing measurement switch (rows 420 and 466). `GRID_AA_PROBE` swaps the
//! main camera's SMAA Ultra (graphics.rs) for another technique, so one executable
//! can time each candidate: `smaa-low`, `smaa-medium`, `smaa-high`, `fxaa`, `none`.
//! Unset or unknown values change nothing.
use bevy::{
    anti_alias::{
        fxaa::Fxaa,
        smaa::{Smaa, SmaaPreset},
    },
    prelude::*,
};

#[derive(Resource, Clone, Copy, PartialEq, Eq)]
enum Probe {
    Smaa(SmaaPreset),
    Fxaa,
    None,
}

impl Probe {
    fn label(self) -> &'static str {
        match self {
            Self::Smaa(SmaaPreset::Low) => "smaa-low",
            Self::Smaa(SmaaPreset::Medium) => "smaa-medium",
            Self::Smaa(SmaaPreset::High) => "smaa-high",
            Self::Smaa(SmaaPreset::Ultra) => "smaa-ultra",
            Self::Fxaa => "fxaa",
            Self::None => "none",
        }
    }
}

fn parse(value: &str) -> Option<Probe> {
    Some(match value {
        "smaa-low" => Probe::Smaa(SmaaPreset::Low),
        "smaa-medium" => Probe::Smaa(SmaaPreset::Medium),
        "smaa-high" => Probe::Smaa(SmaaPreset::High),
        "smaa-ultra" => Probe::Smaa(SmaaPreset::Ultra),
        "fxaa" => Probe::Fxaa,
        "none" => Probe::None,
        _ => return None,
    })
}

pub(crate) fn install(app: &mut App) {
    let Some(probe) = std::env::var("GRID_AA_PROBE").ok().as_deref().and_then(parse) else {
        return;
    };
    println!("aa_probe mode={} scope=main-view-smaa", probe.label());
    app.insert_resource(probe).add_systems(PostUpdate, swap);
}

fn swap(mut commands: Commands, probe: Res<Probe>, mut cameras: Query<(Entity, &mut Smaa), Added<Smaa>>) {
    for (camera, mut smaa) in &mut cameras {
        match *probe {
            Probe::Smaa(preset) => smaa.preset = preset,
            Probe::Fxaa => {
                commands.entity(camera).remove::<Smaa>().insert(Fxaa::default());
            }
            Probe::None => {
                commands.entity(camera).remove::<Smaa>();
            }
        }
        println!("aa_probe applied={} camera={camera}", probe.label());
    }
}

#[test]
fn parses_every_probe_name() {
    assert!(parse("ultra").is_none());
    for name in ["smaa-low", "smaa-medium", "smaa-high", "smaa-ultra", "fxaa", "none"] {
        assert_eq!(parse(name).map(Probe::label), Some(name));
    }
}
