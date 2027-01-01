//! The Picture screen's options (backlog rows 400-402, owner decision Q54):
//! the Base/Enhanced look, the track colour grade (Type2), its tint, bloom
//! and vignette, and the tone mapping and saturation of DRIG's own grade.
//! These existed as `--graphics`, `--grade`/`--no-type2`, `--no-tint`,
//! `--no-bloom`, `--no-vignette`, `--tone-map` and `--post-saturation`; the
//! `[video]` keys here keep the same defaults (docs/SETTINGS.md). Like
//! `tone_map`, they apply only to an ordinary race, never to captures, tools
//! or probes, and a command-line flag wins. The look and the track grade
//! apply at the next race, the others live where the running race has the
//! part ([`Running`], row 430).

use crate::front_end::cycle;
use crate::graphics::Preset;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::post_process::bloom::Bloom;
use bevy::prelude::*;
use bevy::render::view::ColorGrading;

/// `[video] tone_map`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToneMap {
    AgX,
    Reinhard,
}

impl ToneMap {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "agx" => Some(Self::AgX),
            "reinhard" => Some(Self::Reinhard),
            _ => None,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::AgX => "agx",
            Self::Reinhard => "reinhard",
        }
    }
}

/// `[video] light_shafts` and `mist`: how dense the sun's rays, and mist and
/// spray, are in the Enhanced look (light_shafts.rs). The owner chose the
/// values and [`RAYS`] on 31 December 2026.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shafts {
    /// The original's haze and colour.
    Original,
    Quarter,
    Half,
    Full,
}

impl Shafts {
    pub const ALL: [Self; 4] = [Self::Original, Self::Quarter, Self::Half, Self::Full];

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.key() == value)
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Original => "original",
            Self::Quarter => "0.25",
            Self::Half => "0.5",
            Self::Full => "1",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Original => "Original",
            Self::Quarter => "1/4",
            Self::Half => "1/2",
            Self::Full => "1",
        }
    }

    /// The density above the original's.
    pub fn density(self) -> f32 {
        match self {
            Self::Original => 0.,
            Self::Quarter => 0.25,
            Self::Half => 0.5,
            Self::Full => 1.,
        }
    }
}

/// The default of `light_shafts`.
pub const RAYS: Shafts = Shafts::Quarter;
/// The default of `mist`.
pub const MIST: Shafts = Shafts::Original;

/// The Picture screen's values; `None` is the default.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Picture {
    /// `[video] look`: `None` = Enhanced in a desktop race, Base on a phone.
    pub look: Option<Preset>,
    /// `[video] track_grade`: `None` = on in a race (graphics.rs
    /// `select_grade`).
    pub track_grade: Option<bool>,
    pub tint: bool,
    pub bloom: bool,
    pub vignette: bool,
    pub light_shafts: Shafts,
    pub mist: Shafts,
    /// `[video] tone_map` and `post_saturation`: only without the track
    /// grade (graphics.rs `validate_display_scene`).
    pub tone_map: Option<ToneMap>,
    pub saturation: Option<f32>,
}

impl Default for Picture {
    fn default() -> Self {
        Self {
            look: None,
            track_grade: None,
            tint: true,
            bloom: true,
            vignette: true,
            light_shafts: RAYS,
            mist: MIST,
            tone_map: None,
            saturation: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    Look,
    TrackGrade,
    Tint,
    Bloom,
    Vignette,
    LightShafts,
    Mist,
    ToneMap,
    Saturation,
}

pub const ROWS: [(Row, &str, &str); 9] = [
    (
        Row::Look,
        "Graphics look",
        "Enhanced: DRIG's fuller lighting, reflections and effects. Base: closer to the original's look and faster. Auto: Enhanced on the desktop, Base on phones (phones always use Base).",
    ),
    (
        Row::TrackGrade,
        "Track colour grade",
        "On: each track's own colour grading from the original (Type2). Off: DRIG's plain grade, which allows the Tone mapping and Saturation below. Auto: on.",
    ),
    (
        Row::Tint,
        "Colour tint",
        "The warm tint of the track colour grade.",
    ),
    (
        Row::Bloom,
        "Bloom",
        "The glow around bright lights and sky.",
    ),
    (
        Row::Vignette,
        "Vignette",
        "The darker corners of the picture.",
    ),
    (
        Row::LightShafts,
        "Light shafts",
        "The sun's rays in the air. Original: thin and pale, as in the original. 1/4, 1/2 and 1: denser and warmer.",
    ),
    (
        Row::Mist,
        "Mist and spray",
        "The mist over the road and at waterfalls; only Mount Haruna has it. Original: as thin as in the original. 1/4, 1/2 and 1: denser.",
    ),
    (
        Row::ToneMap,
        "Tone mapping",
        "How bright light is fitted to the screen: AgX keeps colour in highlights, Reinhard is softer. Default: the graphics look's own.",
    ),
    (
        Row::Saturation,
        "Saturation",
        "Colour strength after tone mapping; 1.0 leaves it unchanged.",
    ),
];

/// A row's (row, label, help line).
pub fn row(row: Row) -> &'static (Row, &'static str, &'static str) {
    ROWS.iter().find(|r| r.0 == row).expect("every Picture row is listed")
}

const LOOKS: [Option<Preset>; 3] = [None, Some(Preset::Enhanced), Some(Preset::Baseline)];
const GRADES: [Option<bool>; 3] = [None, Some(true), Some(false)];
const TONE_MAPS: [Option<ToneMap>; 3] = [None, Some(ToneMap::AgX), Some(ToneMap::Reinhard)];
const SATURATIONS: [Option<f32>; 10] = [
    None,
    Some(0.6),
    Some(0.7),
    Some(0.8),
    Some(0.9),
    Some(1.0),
    Some(1.1),
    Some(1.2),
    Some(1.3),
    Some(1.4),
];

fn on_off(on: bool) -> &'static str {
    if on { "On" } else { "Off" }
}

impl Picture {
    pub fn from_settings(s: &crate::settings::Settings) -> Self {
        Self {
            look: s.look,
            track_grade: s.track_grade,
            tint: s.tint.unwrap_or(true),
            bloom: s.bloom.unwrap_or(true),
            vignette: s.vignette.unwrap_or(true),
            light_shafts: s.light_shafts.unwrap_or(RAYS),
            mist: s.mist.unwrap_or(MIST),
            tone_map: s.tone_map.as_deref().and_then(ToneMap::parse),
            saturation: s.post_saturation,
        }
    }

    /// `[video]` keys for the settings file; a default removes its key.
    pub fn keys(&self) -> Vec<(&'static str, Option<String>)> {
        let off = |on: bool| (!on).then(|| "off".to_string());
        vec![
            (
                "look",
                self.look.map(|look| match look {
                    Preset::Enhanced => "enhanced".into(),
                    Preset::Baseline => "baseline".into(),
                }),
            ),
            ("track_grade", self.track_grade.map(|on| on_off(on).to_ascii_lowercase())),
            ("tint", off(self.tint)),
            ("bloom", off(self.bloom)),
            ("vignette", off(self.vignette)),
            ("light_shafts", (self.light_shafts != RAYS).then(|| self.light_shafts.key().into())),
            ("mist", (self.mist != MIST).then(|| self.mist.key().into())),
            ("tone_map", self.tone_map.map(|tone| tone.key().into())),
            ("post_saturation", self.saturation.map(|v| format!("{v}"))),
        ]
    }

    /// Takes `row`'s value from `from` (Undo and reset to default).
    pub fn copy(&mut self, row: Row, from: &Self) {
        match row {
            Row::Look => self.look = from.look,
            Row::TrackGrade => self.track_grade = from.track_grade,
            Row::Tint => self.tint = from.tint,
            Row::Bloom => self.bloom = from.bloom,
            Row::Vignette => self.vignette = from.vignette,
            Row::LightShafts => self.light_shafts = from.light_shafts,
            Row::Mist => self.mist = from.mist,
            Row::ToneMap => self.tone_map = from.tone_map,
            Row::Saturation => self.saturation = from.saturation,
        }
    }

    pub fn change(&mut self, row: Row, up: bool) {
        match row {
            Row::Look => self.look = cycle(&LOOKS, self.look, up),
            Row::TrackGrade => self.track_grade = cycle(&GRADES, self.track_grade, up),
            Row::Tint => self.tint = !self.tint,
            Row::Bloom => self.bloom = !self.bloom,
            Row::Vignette => self.vignette = !self.vignette,
            Row::LightShafts => self.light_shafts = cycle(&Shafts::ALL, self.light_shafts, up),
            Row::Mist => self.mist = cycle(&Shafts::ALL, self.mist, up),
            Row::ToneMap => self.tone_map = cycle(&TONE_MAPS, self.tone_map, up),
            Row::Saturation => self.saturation = cycle(&SATURATIONS, self.saturation, up),
        }
    }

    pub fn value(&self, row: Row) -> String {
        match row {
            Row::Look if crate::mobile::enabled() => "Base (phone)".into(),
            Row::Look => match self.look {
                None => "Auto (Enhanced)".into(),
                Some(Preset::Enhanced) => "Enhanced".into(),
                Some(Preset::Baseline) => "Base".into(),
            },
            Row::TrackGrade => match self.track_grade {
                None => "Auto (On)".into(),
                Some(on) => on_off(on).into(),
            },
            Row::Tint => on_off(self.tint).into(),
            Row::Bloom => on_off(self.bloom).into(),
            Row::Vignette => on_off(self.vignette).into(),
            Row::LightShafts => self.light_shafts.label().into(),
            Row::Mist => self.mist.label().into(),
            Row::ToneMap => match self.tone_map {
                None => "Default".into(),
                Some(ToneMap::AgX) => "AgX".into(),
                Some(ToneMap::Reinhard) => "Reinhard".into(),
            },
            Row::Saturation => {
                self.saturation.map_or("Default".into(), |v| format!("{v:.1}"))
            }
        }
    }

    /// The race's preset and grade choices with these preferences under the
    /// command line's (`requested`, `grade`), for an ordinary race only.
    /// Phones keep Base: the look preference is ignored there.
    pub fn choices(
        &self,
        ordinary: bool,
        mobile: bool,
        requested: Option<Preset>,
        grade: Option<bool>,
    ) -> (Option<Preset>, Option<bool>) {
        if !ordinary {
            return (requested, grade);
        }
        (
            requested.or(self.look.filter(|_| !mobile)),
            grade.or(self.track_grade),
        )
    }

    /// Switches the tint, bloom and vignette off as chosen (an ordinary race
    /// only; `--no-*` flags already set theirs).
    pub fn apply_postprocess(&self, ordinary: bool, options: &mut crate::graphics::PostprocessOptions) {
        if ordinary {
            options.no_tint |= !self.tint;
            options.no_bloom |= !self.bloom;
            options.no_vignette |= !self.vignette;
        }
    }

    pub fn log_line(&self, ordinary: bool) -> String {
        format!(
            "graphics_picture_preferences ordinary={ordinary} look={:?} track_grade={:?} tint={} bloom={} vignette={} light_shafts={} mist={}",
            self.look, self.track_grade, self.tint, self.bloom, self.vignette, self.light_shafts.key(), self.mist.key()
        )
    }
}

/// How the running race draws its picture, for the rows that change it live
/// (row 430).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Running {
    /// No race here, or a Base race without the track grade, whose camera has
    /// none of the parts.
    #[default]
    Fixed,
    /// The track colour grade (Type2) in the Enhanced look.
    Graded,
    /// The track colour grade in the Base look.
    GradedBase,
    /// DRIG's own grade of the Enhanced look.
    Authored,
}

impl Running {
    pub fn live(self, row: Row) -> bool {
        match row {
            Row::Look | Row::TrackGrade => false,
            Row::Tint | Row::Bloom => self != Self::Fixed,
            Row::Vignette => matches!(self, Self::Graded | Self::GradedBase),
            Row::LightShafts | Row::Mist => matches!(self, Self::Graded | Self::Authored),
            Row::ToneMap | Row::Saturation => self == Self::Authored,
        }
    }
}

/// An ordinary race takes the picture rows live; the command line's own
/// choices stay.
#[derive(Resource, Clone, Copy, Debug)]
pub struct Live {
    pub flags: crate::graphics::PostprocessOptions,
    pub tone_flag: bool,
    pub saturation_flag: bool,
}

/// The parts of a race that [`apply`] writes.
#[derive(bevy::ecs::system::SystemParam)]
pub struct Parts<'w, 's> {
    commands: Commands<'w, 's>,
    grades: Query<'w, 's, &'static mut crate::track_grade::TrackGrade>,
    cameras: Query<
        'w,
        's,
        (Entity, &'static mut ColorGrading, &'static mut Tonemapping),
        With<crate::ViewerCamera>,
    >,
    flashback: Option<ResMut<'w, crate::flashback::Effects>>,
    unfiltered: Option<Res<'w, crate::flashback::Unfiltered>>,
    shafts: Option<ResMut<'w, crate::light_shafts::Rays>>,
}

/// Applies the tint, bloom, vignette, light shafts, mist, tone mapping and saturation to the
/// running race when they change.
pub fn apply(
    mut front: ResMut<crate::front_end::FrontEnd>,
    live: Option<Res<Live>>,
    settings: Option<Res<crate::graphics::Settings>>,
    mut applied: Local<Option<Picture>>,
    parts: Parts,
) {
    let (Some(live), Some(settings)) = (live, settings) else {
        return;
    };
    let running = match (settings.saved_grade.is_some(), settings.enhanced()) {
        (true, true) => Running::Graded,
        (true, false) => Running::GradedBase,
        (false, true) => Running::Authored,
        (false, false) => Running::Fixed,
    };
    if front.picture_running != running {
        front.picture_running = running;
    }
    let picture = front.video.picture;
    if applied.replace(picture).is_none_or(|before| before == picture) || running == Running::Fixed {
        return;
    }
    let Parts { mut commands, mut grades, mut cameras, flashback, unfiltered, shafts } = parts;
    if let Some(mut shafts) = shafts {
        shafts.set_if_neq(crate::light_shafts::Rays { rays: picture.light_shafts, mist: picture.mist });
    }
    let mut options = live.flags;
    picture.apply_postprocess(true, &mut options);
    if let (Some(mut effects), Some(raw)) = (flashback, unfiltered) {
        *effects = raw.0.filtered(options);
    }
    for mut grade in &mut grades {
        grade.set_postprocess(options);
    }
    if running == Running::Authored {
        for (camera, mut grading, mut tone) in &mut cameras {
            (grading.global.temperature, grading.global.tint) = crate::graphics::authored_tint(options.no_tint);
            if !live.saturation_flag {
                grading.global.post_saturation = picture.saturation.unwrap_or(crate::graphics::AUTHORED_SATURATION);
            }
            if !live.tone_flag {
                *tone = match picture.tone_map {
                    Some(ToneMap::Reinhard) => Tonemapping::Reinhard,
                    _ => Tonemapping::AgX,
                };
            }
            if options.no_bloom {
                commands.entity(camera).remove::<Bloom>();
            } else {
                commands.entity(camera).insert(crate::graphics::authored_bloom());
            }
        }
    }
    println!("{} event=live running={running:?}", picture.log_line(true));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every row changes, the keys read back, and the race choices follow the
    /// preferences only in an ordinary race, under the command line.
    #[test]
    fn picture_rows_change_save_and_reach_an_ordinary_race_only() {
        let mut p = Picture::default();
        assert_eq!(p.keys().iter().filter(|(_, v)| v.is_some()).count(), 0, "defaults leave no key");
        for (row, _, _) in ROWS {
            let before = p;
            p.change(row, true);
            assert_ne!(p, before, "{row:?} changes");
        }
        assert_eq!(
            p,
            Picture {
                look: Some(Preset::Enhanced),
                track_grade: Some(true),
                tint: false,
                bloom: false,
                vignette: false,
                light_shafts: Shafts::Half,
                mist: Shafts::Quarter,
                tone_map: Some(ToneMap::AgX),
                saturation: Some(0.6),
            }
        );
        p.change(Row::TrackGrade, true);
        p.change(Row::Look, true);
        assert_eq!((p.look, p.track_grade), (Some(Preset::Baseline), Some(false)));
        assert_eq!(p.value(Row::ToneMap), "AgX");
        assert_eq!(p.value(Row::Saturation), "0.6");
        assert_eq!(Picture::default().value(Row::ToneMap), "Default");

        let text = crate::settings::with_keys("", "video", &p.keys());
        let mut s = crate::settings::Settings::new();
        s.apply(&text, std::path::Path::new(".")).unwrap();
        assert_eq!(Picture::from_settings(&s), p, "{text}");

        for shafts in Shafts::ALL {
            let kept = Picture { light_shafts: shafts, mist: shafts, ..p };
            let mut s = crate::settings::Settings::new();
            s.apply(&crate::settings::with_keys("", "video", &kept.keys()), std::path::Path::new(".")).unwrap();
            assert_eq!(Picture::from_settings(&s), kept, "{shafts:?}");
        }
        assert_eq!([Row::LightShafts, Row::Mist].map(|row| Picture::default().value(row)), ["1/4", "Original"]);
        let live = |running: Running| running.live(Row::LightShafts) && running.live(Row::Mist);
        assert!(live(Running::Graded) && live(Running::Authored));
        assert!(!live(Running::GradedBase), "Base has the original's rays");

        assert_eq!(p.choices(false, false, None, None), (None, None), "captures and tools keep their defaults");
        assert_eq!(p.choices(true, false, None, None), (Some(Preset::Baseline), Some(false)));
        assert_eq!(p.choices(true, true, None, None), (None, Some(false)), "phones keep Base");
        assert_eq!(
            p.choices(true, false, Some(Preset::Enhanced), Some(true)),
            (Some(Preset::Enhanced), Some(true)),
            "flags win"
        );
        let mut options = crate::graphics::PostprocessOptions::default();
        p.apply_postprocess(false, &mut options);
        assert!(!options.no_tint && !options.no_bloom && !options.no_vignette);
        p.apply_postprocess(true, &mut options);
        assert!(options.no_tint && options.no_bloom && options.no_vignette);
    }
}
