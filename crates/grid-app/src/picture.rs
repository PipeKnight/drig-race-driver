//! The Picture screen's options (backlog rows 400-402, owner decision Q54):
//! the Base/Enhanced look, the track colour grade (Type2), its tint, bloom
//! and vignette, and the tone mapping and saturation of DRIG's own grade.
//! These existed as `--graphics`, `--grade`/`--no-type2`, `--no-tint`,
//! `--no-bloom`, `--no-vignette`, `--tone-map` and `--post-saturation`; the
//! `[video]` keys here keep the same defaults (docs/SETTINGS.md). Like
//! `tone_map`, they apply only to an ordinary race, never to captures, tools
//! or probes, and a command-line flag wins. They apply at the next race.

use crate::front_end::cycle;
use crate::graphics::Preset;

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
    ToneMap,
    Saturation,
}

pub const ROWS: [(Row, &str, &str); 7] = [
    (
        Row::Look,
        "Graphics",
        "Enhanced: DRIG's fuller lighting, reflections and effects. Base: closer to the original's look and faster. Auto: Enhanced on the desktop, Base on phones (phones always use Base). Applies at the next race.",
    ),
    (
        Row::TrackGrade,
        "Track colour grade",
        "On: each track's own colour grading from the original (Type2). Off: DRIG's plain grade, which allows the Tone mapping and Saturation below. Auto: on. Applies at the next race.",
    ),
    (
        Row::Tint,
        "Colour tint",
        "The warm tint of the track colour grade. Applies at the next race.",
    ),
    (
        Row::Bloom,
        "Bloom",
        "The glow around bright lights and sky. Applies at the next race.",
    ),
    (
        Row::Vignette,
        "Vignette",
        "The darker corners of the picture. Applies at the next race.",
    ),
    (
        Row::ToneMap,
        "Tone mapping",
        "How bright light is fitted to the screen: AgX keeps colour in highlights, Reinhard is softer. Default: the graphics look's own. Only with the track colour grade off. Applies at the next race.",
    ),
    (
        Row::Saturation,
        "Saturation",
        "Colour strength after tone mapping; 1.0 leaves it unchanged. Only with the track colour grade off. Applies at the next race.",
    ),
];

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
            ("tone_map", self.tone_map.map(|tone| tone.key().into())),
            ("post_saturation", self.saturation.map(|v| format!("{v}"))),
        ]
    }

    pub fn change(&mut self, row: Row, up: bool) {
        match row {
            Row::Look => self.look = cycle(&LOOKS, self.look, up),
            Row::TrackGrade => self.track_grade = cycle(&GRADES, self.track_grade, up),
            Row::Tint => self.tint = !self.tint,
            Row::Bloom => self.bloom = !self.bloom,
            Row::Vignette => self.vignette = !self.vignette,
            Row::ToneMap => self.tone_map = cycle(&TONE_MAPS, self.tone_map, up),
            Row::Saturation => self.saturation = cycle(&SATURATIONS, self.saturation, up),
        }
    }

    pub fn value(&self, row: Row) -> String {
        let grade_only = |text: String| {
            if self.track_grade == Some(false) {
                text
            } else {
                format!("{text} (grade on)")
            }
        };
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
            Row::ToneMap => grade_only(match self.tone_map {
                None => "Default".into(),
                Some(ToneMap::AgX) => "AgX".into(),
                Some(ToneMap::Reinhard) => "Reinhard".into(),
            }),
            Row::Saturation => {
                grade_only(self.saturation.map_or("Default".into(), |v| format!("{v:.1}")))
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
            "graphics_picture_preferences ordinary={ordinary} look={:?} track_grade={:?} tint={} bloom={} vignette={}",
            self.look, self.track_grade, self.tint, self.bloom, self.vignette
        )
    }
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
                tone_map: Some(ToneMap::AgX),
                saturation: Some(0.6),
            }
        );
        p.change(Row::TrackGrade, true);
        p.change(Row::Look, true);
        assert_eq!((p.look, p.track_grade), (Some(Preset::Baseline), Some(false)));
        assert_eq!(p.value(Row::ToneMap), "AgX");
        assert_eq!(p.value(Row::Saturation), "0.6");
        assert_eq!(Picture::default().value(Row::ToneMap), "Default (grade on)");

        let text = crate::settings::with_keys("", "video", &p.keys());
        let mut s = crate::settings::Settings::new();
        s.apply(&text, std::path::Path::new(".")).unwrap();
        assert_eq!(Picture::from_settings(&s), p, "{text}");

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
