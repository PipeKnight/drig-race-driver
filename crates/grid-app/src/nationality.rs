//! The player's nationality (`[game] nationality`, docs/CAREER_RESEARCH.md
//! §15): the list to choose from, and what follows the choice outside the
//! career's rules. `grid_tools::career::currency` holds the rows themselves.
use grid_tools::career::currency::Nation;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, RwLock};

static ROOT: OnceLock<PathBuf> = OnceLock::new();
static CHOSEN: RwLock<Option<&'static str>> = RwLock::new(None);

/// Tells the list where the game is.
pub(crate) fn install(root: &Path) {
    let _ = ROOT.set(root.to_owned());
}

/// Every nationality in the database's order; read once, when first asked for.
/// Empty without a game.
pub(crate) fn all() -> &'static [Nation] {
    static ALL: OnceLock<Vec<Nation>> = OnceLock::new();
    ALL.get_or_init(|| {
        // The tests share a process: their list may not depend on their order.
        let root = if cfg!(test) { std::env::var_os("GRID_GAME_ROOT").map(PathBuf::from) } else { ROOT.get().cloned() };
        let read = |root: PathBuf| {
            grid_tools::read_database(&root)
                .map_err(|e| e.to_string())
                .and_then(|db| grid_tools::career::currency::nations(&db).map_err(|e| e.to_string()))
        };
        match root.map(read) {
            Some(Ok(nations)) => nations,
            Some(Err(error)) => {
                eprintln!("nationalities: {error}");
                Vec::new()
            }
            None if cfg!(test) => ["english", "german"]
                .iter()
                .enumerate()
                .map(|(i, key)| Nation {
                    id: i as i32 + 1,
                    key: (*key).into(),
                    flag: format!("f_{key}"),
                    imperial: i == 0,
                    currency: Default::default(),
                })
                .collect(),
            None => Vec::new(),
        }
    })
}

/// The nationality of that name.
pub(crate) fn find(key: &str) -> Option<&'static Nation> {
    all().iter().find(|n| n.key.eq_ignore_ascii_case(key))
}

/// The name as a value that copies. A run has few of them.
pub(crate) fn name(key: &str) -> &'static str {
    static NAMES: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
    let mut names = NAMES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(known) = names.iter().find(|n| **n == key) {
        return known;
    }
    let new: &'static str = Box::leak(key.to_owned().into_boxed_str());
    names.push(new);
    new
}

/// The next or previous choice; none stands before the first.
pub(crate) fn step(now: Option<&str>, up: bool) -> Option<&'static Nation> {
    let count = all().len() + 1;
    let at = now.and_then(|key| all().iter().position(|n| n.key.eq_ignore_ascii_case(key))).map_or(0, |i| i + 1);
    let next = if up { at + 1 } else { at + count - 1 } % count;
    next.checked_sub(1).map(|i| &all()[i])
}

/// The choice the numbers on screen follow from now on.
pub(crate) fn choose(key: Option<&'static str>) {
    *CHOSEN.write().unwrap_or_else(|e| e.into_inner()) = key;
}

/// The player's choice, as the settings or the menu last gave it.
pub(crate) fn chosen() -> Option<&'static str> {
    *CHOSEN.read().unwrap_or_else(|e| e.into_inner())
}

/// What stands between a number's thousands: the original groups every number
/// with the currency's separator (0x4E3660, 0x4DF2F0) [D].
pub(crate) fn separator() -> &'static str {
    separator_of(chosen())
}

fn separator_of(key: Option<&str>) -> &'static str {
    key.and_then(find).map_or(",", |n| n.currency.separator())
}

/// A length with its unit: miles or kilometres (0x4C8430) [D].
pub(crate) fn length(kilometres: f32, imperial: bool, decimals: usize, text: impl Fn(&str, &str) -> String) -> String {
    const MILES: f32 = 0.621_371;
    let (value, unit) = if imperial {
        (kilometres * MILES, text("miles_short", "miles"))
    } else {
        (kilometres, text("kilometers_short", "km"))
    };
    format!("{value:.decimals$} {unit}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_choice_goes_round_through_none() {
        let first = &all()[0];
        let last = all().last().unwrap();
        assert_eq!((step(None, true), step(None, false)), (Some(first), Some(last)));
        assert_eq!((step(Some(&first.key), false), step(Some(&last.key), true)), (None, None));
        // A name the game does not know counts as none.
        assert_eq!(step(Some("martian"), true), Some(first));
        assert!(std::ptr::eq(name("german"), name("german")));
    }

    #[test]
    fn a_length_has_its_own_unit() {
        let english = |_: &str, text: &str| text.to_owned();
        assert_eq!(length(5., true, 2, english), "3.11 miles");
        assert_eq!(length(5., false, 2, english), "5.00 km");
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn euros_group_with_a_dot() {
        let of = |key| separator_of(Some(key));
        assert_eq!((separator_of(None), of("english"), of("german"), of("american")), (",", ",", ".", ","));
        assert_eq!(all().len(), 60);
    }
}
