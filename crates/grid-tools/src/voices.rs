//! The language of the voices, and the names the engineer and the guide can call the player.
//!
//! The original has one language for texts and voices, set at the installation: the registry value
//! `LANGUAGE` below `SOFTWARE\Codemasters\GRID` (0x5B3AB0), which Steam's install script writes
//! from the language chosen in Steam. Each language has its own names: 197 in English, 117 in the
//! others, and the same number is another name in each (docs/SPEECH_AUDIO_RESEARCH.md §21).
use std::path::Path;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Voices {
    #[default]
    English,
    French,
    German,
    Italian,
    Spanish,
}

impl Voices {
    pub const ALL: [Self; 5] = [Self::English, Self::French, Self::German, Self::Italian, Self::Spanish];

    /// The folder below `audio/speech`.
    pub fn folder(self) -> &'static str {
        ["en", "fr", "ge", "it", "sp"][self as usize]
    }

    /// The registry value and the part of `language/language_*.lng`.
    pub fn code(self) -> &'static str {
        ["eng", "fre", "ger", "ita", "spa"][self as usize]
    }

    /// The name in the settings, which is Steam's too.
    pub fn name(self) -> &'static str {
        ["english", "french", "german", "italian", "spanish"][self as usize]
    }

    /// From [`Self::code`] or [`Self::name`], in any letter case.
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|v| [v.code(), v.name()].iter().any(|t| t.eq_ignore_ascii_case(text)))
    }

    /// Whether the installation has these voices (a phone may hold only some).
    pub fn installed(self, root: &Path) -> bool {
        grid_formats::game_fs::is_dir(root.join("audio/speech").join(self.folder()))
    }

    /// The wanted voices, or the installed game's own language; English where they are missing.
    pub fn choose(root: &Path, wanted: Option<Self>) -> Self {
        wanted.or_else(|| crate::install::game_language(root)).filter(|v| v.installed(root)).unwrap_or_default()
    }
}

/// The original's three lists, in its order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Male,
    Female,
    Nickname,
}

impl Kind {
    pub const ALL: [Self; 3] = [Self::Male, Self::Female, Self::Nickname];

    pub fn letter(self) -> char {
        ['M', 'F', 'N'][self as usize]
    }
}

/// `M_01` (men), `F_01` (women), `N_01` (nicknames): `audio_name_format`, 0x470880.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NameId {
    pub kind: Kind,
    pub number: u8,
}

impl NameId {
    pub fn parse(text: &str) -> Option<Self> {
        let (letter, number) = text.split_once('_')?;
        let kind = Kind::ALL.into_iter().find(|k| letter.len() == 1 && letter.starts_with(k.letter()))?;
        let digits = number.len() >= 2 && number.bytes().all(|b| b.is_ascii_digit());
        Some(Self { kind, number: number.parse().ok().filter(|n| digits && *n > 0)? })
    }
}

impl std::fmt::Display for NameId {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}_{:02}", self.kind.letter(), self.number)
    }
}

/// A name the voices can say.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpokenName {
    pub id: NameId,
    pub name: String,
}

/// The names of a language in the original's order: men, women, nicknames
/// (`commentary_name_*` of the language file).
pub fn spoken_names(root: &Path, voices: Voices) -> Vec<SpokenName> {
    let path = root.join(format!("language/language_{}.lng", voices.code()));
    let Some(texts) = grid_formats::game_fs::read(path).ok().and_then(|b| grid_formats::language::read(&b).ok()) else {
        return Vec::new();
    };
    Kind::ALL
        .into_iter()
        .flat_map(|kind| (1..=100).map(move |number| NameId { kind, number }))
        .filter_map(|id| texts.get(&format!("commentary_name_{id}")).map(|name| SpokenName { id, name: name.into() }))
        .collect()
}

/// The name `id` of the language `of` with the voices `to`: the one spelled the same, if they say
/// it. The numbers are other names in each language.
pub fn carried<N: AsRef<[SpokenName]>>(of: Voices, id: NameId, to: Voices, names: impl Fn(Voices) -> N) -> Option<NameId> {
    if of == to {
        return Some(id);
    }
    let name = names(of).as_ref().iter().find(|n| n.id == id)?.name.to_lowercase();
    names(to).as_ref().iter().find(|n| n.name.to_lowercase() == name).map(|n| n.id)
}

/// `StateCommentaryNameCreator` (0x51F1E0): the first name that equals the typed first name, in any
/// letter case. The port has one field for the whole name, so its leading words count. The original's
/// loop never reaches the last name of each list; this one does.
pub fn name_like<'a>(names: &'a [SpokenName], player: &str) -> Option<&'a SpokenName> {
    let words: Vec<&str> = player.split_whitespace().collect();
    (1..=words.len()).rev().find_map(|n| {
        let typed = words[..n].join(" ").to_lowercase();
        names.iter().find(|s| s.name.to_lowercase() == typed)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn languages_have_the_originals_codes_and_steams_names() {
        for v in Voices::ALL {
            assert_eq!((Voices::parse(v.code()), Voices::parse(&v.name().to_uppercase())), (Some(v), Some(v)));
        }
        assert_eq!(Voices::parse("russian"), None);
    }

    #[test]
    fn name_ids_read_as_they_are_written() {
        for id in ["M_01", "F_55", "N_42", "M_100"] {
            assert_eq!(NameId::parse(id).unwrap().to_string(), id);
        }
        for wrong in ["", "M", "M_", "M_1", "M_00", "M_+1", "X_01", "MM_01", "m_01", "M_999"] {
            assert_eq!(NameId::parse(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn a_typed_name_finds_its_spoken_name() {
        let names = [("M_01", "ADRIÁN"), ("M_02", "Karl-Heinz"), ("F_01", "Mary Ann"), ("F_02", "Mary")]
            .map(|(id, name)| SpokenName { id: NameId::parse(id).unwrap(), name: name.into() });
        let id = |typed: &str| name_like(&names, typed).map(|n| n.id.to_string());
        assert_eq!(id("adrián lópez").as_deref(), Some("M_01"));
        assert_eq!(id("KARL-HEINZ").as_deref(), Some("M_02"));
        assert_eq!((id("Mary Ann Smith"), id("Mary Smith")), (Some("F_01".into()), Some("F_02".into())));
        assert_eq!((id("Smith Mary"), id("")), (None, None));
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn every_language_has_its_names_and_their_files() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT"));
        for v in Voices::ALL {
            assert!(v.installed(&root));
            assert_eq!(Voices::choose(&root, Some(v)), v);
            let names = spoken_names(&root, v);
            assert_eq!(names.len(), if v == Voices::English { 197 } else { 117 }, "{v:?}");
            let mut missing = Vec::new();
            for n in &names {
                for line in crate::speech::player_name_lines(&n.id.to_string()).into_iter().chain(crate::speech::guide_name_lines(&n.id.to_string())) {
                    if !grid_formats::game_fs::is_file(line.path(&root, v.folder())) {
                        missing.push(line.file);
                    }
                }
            }
            // The Spanish installation lacks one phrase.
            assert_eq!(missing.len(), usize::from(v == Voices::Spanish), "{v:?}: {missing:?}");
        }
        let name = |v, id: &str| spoken_names(&root, v).into_iter().find(|n| n.id.to_string() == id).unwrap().name;
        assert_eq!((name(Voices::English, "M_46"), name(Voices::German, "M_46")), ("Jack".into(), "Tobias".into()));
    }
}
