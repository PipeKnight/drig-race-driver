//! The Voices and Audio Name rows of PC Settings > Audio (FIDELITY_BACKLOG rows 748 and 746,
//! docs/SPEECH_AUDIO_RESEARCH.md §21). The lists come from the player's installation.
use grid_tools::voices::{self, NameId, SpokenName, Voices};
use std::{path::{Path, PathBuf}, sync::OnceLock};

/// `[game] audio_name`: `None` without a choice, `Some(None)` for `off`, else a name of a language.
pub type AudioName = Option<Option<(Voices, NameId)>>;

static ROOT: OnceLock<PathBuf> = OnceLock::new();
static LISTS: OnceLock<Lists> = OnceLock::new();

/// The installation whose voices and names the rows offer.
pub fn set_root(root: &Path) {
    let _ = ROOT.set(root.to_owned());
}

struct Lists {
    /// The voices without a choice.
    own: Voices,
    installed: Vec<Voices>,
    names: [Vec<SpokenName>; 5],
}

fn lists() -> &'static Lists {
    static NONE: OnceLock<Lists> = OnceLock::new();
    match ROOT.get() {
        Some(root) => LISTS.get_or_init(|| Lists {
            own: Voices::choose(root, None),
            installed: Voices::ALL.into_iter().filter(|v| v.installed(root)).collect(),
            names: Voices::ALL.map(|v| voices::spoken_names(root, v)),
        }),
        None => NONE.get_or_init(|| Lists { own: Voices::English, installed: Voices::ALL.into(), names: Default::default() }),
    }
}

impl Lists {
    fn voices(&self, choice: Option<Voices>) -> Voices {
        choice.filter(|v| self.installed.contains(v)).unwrap_or(self.own)
    }

    fn step_voices(&self, choice: Option<Voices>, up: bool) -> Option<Voices> {
        let all: Vec<_> = std::iter::once(None).chain(self.installed.iter().copied().map(Some)).collect();
        next(&all, choice, up)
    }

    /// The choice as it is with these voices.
    fn name(&self, voices: Voices, choice: AudioName) -> Option<Option<&SpokenName>> {
        let (of, id) = match choice? {
            None => return Some(None),
            Some(chosen) => chosen,
        };
        let names = |v: Voices| &self.names[v as usize];
        Some(voices::carried(of, id, voices, names).and_then(|id| names(voices).iter().find(|n| n.id == id)))
    }

    /// Automatic, off, then the men, the women and the nicknames.
    fn step_name(&self, voices: Voices, choice: AudioName, up: bool) -> AudioName {
        let names = self.names[voices as usize].iter().map(|n| Some(Some((voices, n.id))));
        let all: Vec<_> = [None, Some(None)].into_iter().chain(names).collect();
        next(&all, self.name(voices, choice).map(|n| n.map(|n| (voices, n.id))), up)
    }
}

/// The next choice, wrapping like the menu's combo boxes.
fn next<T: Copy + PartialEq>(all: &[T], now: T, up: bool) -> T {
    let at = all.iter().position(|c| *c == now).unwrap_or(0);
    all[(at + if up { 1 } else { all.len() - 1 }) % all.len()]
}

pub fn step_voices(choice: Option<Voices>, up: bool) -> Option<Voices> {
    lists().step_voices(choice, up)
}

pub fn step_name(voices: Option<Voices>, choice: AudioName, up: bool) -> AudioName {
    lists().step_name(lists().voices(voices), choice, up)
}

pub fn voices_label(choice: Option<Voices>) -> String {
    let title = |v: Voices| {
        let name = v.name();
        name[..1].to_uppercase() + &name[1..]
    };
    match choice {
        None => format!("Auto ({})", title(lists().own)),
        Some(v) => title(v),
    }
}

/// The row's value; `off` is the menu's word for it.
pub fn name_label(voices: Option<Voices>, choice: AudioName, off: &str) -> String {
    match lists().name(lists().voices(voices), choice) {
        None => "Auto".into(),
        Some(None) => off.into(),
        Some(Some(name)) => name.name.clone(),
    }
}

/// `[game] audio_name` as the settings file has it.
pub fn name_text(choice: AudioName) -> Option<String> {
    Some(match choice? {
        None => "off".into(),
        Some((Voices::English, id)) => id.to_string(),
        Some((voices, id)) => format!("{} {id}", voices.name()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rows_offer_what_is_there_and_keep_a_name_over_a_change_of_voices() {
        let list = |names: &[(&str, &str)]| -> Vec<SpokenName> {
            names.iter().map(|(id, name)| SpokenName { id: NameId::parse(id).unwrap(), name: (*name).into() }).collect()
        };
        let mut names: [Vec<SpokenName>; 5] = Default::default();
        names[Voices::English as usize] = list(&[("M_05", "Alexander"), ("M_46", "Jack"), ("N_01", "Ace")]);
        names[Voices::German as usize] = list(&[("M_01", "Alexander"), ("M_46", "Tobias")]);
        let lists = Lists { own: Voices::German, installed: vec![Voices::English, Voices::German], names };
        let (english, german) = (Voices::English, Voices::German);
        // Voices that are not installed are not offered.
        assert_eq!(lists.step_voices(None, true), Some(english));
        assert_eq!(lists.step_voices(Some(english), true), Some(german));
        assert_eq!((lists.step_voices(Some(german), true), lists.step_voices(None, false)), (None, Some(german)));
        assert_eq!((lists.voices(None), lists.voices(Some(Voices::French)), lists.voices(Some(english))), (german, german, english));

        let id = |v, text: &str| Some(Some((v, NameId::parse(text).unwrap())));
        assert_eq!(lists.step_name(english, None, true), Some(None));
        assert_eq!(lists.step_name(english, Some(None), true), id(english, "M_05"));
        assert_eq!(lists.step_name(english, None, false), id(english, "N_01"));
        assert_eq!(lists.step_name(english, id(english, "N_01"), true), None);
        let shown = |v, choice| lists.name(v, choice).map(|n| n.map(|n| n.name.as_str()));
        assert_eq!(shown(german, id(english, "M_05")), Some(Some("Alexander")));
        // Jack is not Tobias.
        assert_eq!(shown(german, id(english, "M_46")), Some(None));
        assert_eq!(shown(english, id(english, "M_46")), Some(Some("Jack")));
        assert_eq!(shown(german, None), None);
    }
}
