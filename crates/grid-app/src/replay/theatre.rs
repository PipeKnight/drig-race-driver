//! The Replay Theatre: the page with the saved races, to play and to delete
//! (docs/REPLAY.md "Saved replays"). The original has its texts ("View all
//! your saved replays") and no screen; the page is a shared panel
//! (menu_panel.rs) and does not know who opened it. An extra: only with
//! `[game] extra_content = on`.
use super::{file, save, scene::Scene};
use crate::{
    menu_panel::{Key, Kind, Line, Page, Prompt},
    pause_menu::{Labels, Nav},
};
use grid_tools::hud_audio::Cue;
use std::path::{Path, PathBuf};

pub const TITLE: &str = "extra_menu_replay_theatre_button_title";

/// How the opener names tracks and cars.
pub struct Names<'a> {
    /// A route's path.
    pub track: &'a dyn Fn(&str) -> Option<String>,
    /// A car's model stem.
    pub car: &'a dyn Fn(&str) -> Option<String>,
}

/// What the opener does after a step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    Stay,
    Back,
    /// `save::choose` holds the file: start a race.
    Play,
}

#[derive(Clone, Debug)]
struct Entry {
    path: PathBuf,
    name: String,
    date: String,
    help: String,
    playable: bool,
    size: u64,
}

#[derive(Clone, Debug)]
enum Ask {
    /// Delete the chosen race? 1 is Yes.
    Delete(usize),
    Told(String),
}

#[derive(Clone, Debug)]
pub struct Theatre {
    entries: Vec<Entry>,
    row: usize,
    ask: Option<Ask>,
    pub sounds: Vec<Cue>,
}

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// Year, month, day, hour and minute.
type Clock = [u64; 5];

fn utc(saved: u64) -> Clock {
    let (y, m, d) = save::civil(saved / 86_400);
    [y, m, d, saved / 3600 % 24, saved / 60 % 60]
}

/// The time on the player's own clock; `None` if the system does not tell it.
#[cfg(windows)]
fn local(saved: u64) -> Option<Clock> {
    /// `SYSTEMTIME`: year, month, day of the week, day, hour, minute, second,
    /// milliseconds.
    type Fields = [u16; 8];
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SystemTimeToTzSpecificLocalTime(zone: *const std::ffi::c_void, utc: *const Fields, local: *mut Fields) -> i32;
    }
    let [y, m, d, hour, minute] = utc(saved).map(|v| v as u16);
    let (from, mut to) = ([y, m, 0, d, hour, minute, 0, 0], [0; 8]);
    // SAFETY: a null zone is the system's own; both times are readable and
    // writable for the call and laid out as SYSTEMTIME.
    let told = unsafe { SystemTimeToTzSpecificLocalTime(std::ptr::null(), &from, &mut to) } != 0;
    told.then(|| [to[0], to[1], to[3], to[4], to[5]].map(u64::from))
}

/// The time on the player's own clock; `None` if the system does not tell it.
#[cfg(unix)]
fn local(saved: u64) -> Option<Clock> {
    let time = libc::time_t::try_from(saved).ok()?;
    // SAFETY: all-zero bytes are a valid `tm`; both pointers are good for the call.
    let tm = unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        (!libc::localtime_r(&time, &mut tm).is_null()).then_some(tm)
    }?;
    Some([tm.tm_year + 1900, tm.tm_mon + 1, tm.tm_mday, tm.tm_hour, tm.tm_min].map(|v| v as u64))
}

fn date([y, m, d, hour, minute]: Clock) -> String {
    format!("{d} {} {y}, {hour:02}:{minute:02}", MONTHS[m as usize - 1])
}

fn size_text(bytes: u64) -> String {
    if bytes < 1_000_000_000 { format!("{:.1} MB", bytes as f64 / 1e6) } else { format!("{:.1} GB", bytes as f64 / 1e9) }
}

fn entry(l: file::Listed, names: &Names) -> Entry {
    let stem = l.path.file_stem().map_or_else(String::new, |s| s.to_string_lossy().into_owned());
    let size = size_text(l.size);
    let meta = match l.meta {
        Ok(meta) => meta,
        Err(error) => {
            let why = match error {
                file::Error::Newer => "It was saved by a newer version of DRIG.",
                _ => "The file is damaged.",
            };
            let help = format!("This replay cannot be played. {why} {size}");
            return Entry { path: l.path, name: stem, date: String::new(), help, playable: false, size: l.size };
        }
    };
    let scene = Scene(meta.scene.clone());
    let track = scene.route().map(|r| r.path().to_owned());
    let mut name = track.as_deref().and_then(names.track).unwrap_or(stem);
    let length = meta.seconds().round() as u64;
    let length = format!("{}:{:02}", length / 60, length % 60);
    if meta.clip {
        // The clips of one race differ in nothing else.
        name.push_str(&format!(" (clip {length})"));
    }
    let car = scene.car().map(|c| (names.car)(c).unwrap_or_else(|| c.to_owned()));
    let mut told: Vec<String> = car.into_iter().collect();
    if let Some(place) = meta.place {
        told.push(format!("Place {place}"));
    }
    if let Some(time) = meta.time {
        told.push(crate::race_hud::lap_time(time));
    }
    told.push(format!("Length {length}"));
    told.push(size);
    Entry { path: l.path, name, date: date(local(meta.saved).unwrap_or_else(|| utc(meta.saved))), help: told.join(", "), playable: true, size: l.size }
}

impl Theatre {
    /// The races in `dir`; the cursor on `at`, else on the newest.
    pub fn open(dir: &Path, names: &Names, at: Option<&Path>) -> Self {
        let entries: Vec<_> = file::list(dir).into_iter().map(|l| entry(l, names)).collect();
        let row = at.and_then(|at| entries.iter().position(|e| e.path == at)).unwrap_or(0);
        log_line!("replay_theatre version=1 event=open files={} playable={}", entries.len(), entries.iter().filter(|e| e.playable).count());
        Self { entries, row, ask: None, sounds: vec![Cue::ScreenWhooshIn] }
    }

    pub fn page(&self, labels: &Labels) -> Page {
        let title = labels.get(TITLE).to_owned();
        let chosen = self.entries.get(self.row);
        match (&self.ask, chosen) {
            (Some(Ask::Delete(answer)), Some(e)) => {
                return Page::yes_no(labels.get("delete").into(), format!("Delete the replay \"{}\"?", e.name), *answer, labels);
            }
            (Some(Ask::Told(text)), _) => return Page::message(title, text.clone(), labels),
            _ => {}
        }
        let mut prompts = Vec::new();
        if chosen.is_some_and(|e| e.playable) {
            prompts.push(Prompt::new(Key::Select, "Play"));
        }
        prompts.push(Prompt::new(Key::Back, labels.get("default_buttontext_back")));
        if chosen.is_some() {
            prompts.push(Prompt::new(Key::Button3, labels.get("delete")));
        }
        let used = self.entries.iter().map(|e| e.size).sum();
        let help = chosen.map_or_else(
            || "No saved replays yet. Press S after a race, in its replay or on the results.".to_owned(),
            |e| format!("{}. All replays: {} of {}", e.help, size_text(used), size_text(save::FOLDER_BYTES)),
        );
        Page {
            title,
            help,
            lines: self
                .entries
                .iter()
                .enumerate()
                .map(|(i, e)| Line {
                    value: e.date.clone(),
                    kind: Kind::Button,
                    enabled: e.playable,
                    ..Line::button(e.name.clone(), i == self.row)
                })
                .collect(),
            prompts,
            wide: true,
            ..Page::default()
        }
    }

    /// The pointer stands on a line of the page.
    pub fn point(&mut self, line: usize) {
        let row = match &mut self.ask {
            Some(Ask::Delete(answer)) => answer,
            Some(Ask::Told(_)) => return,
            None if line < self.entries.len() => &mut self.row,
            None => return,
        };
        if std::mem::replace(row, line) != line {
            self.sounds.push(Cue::UdlrMove);
        }
    }

    pub fn step(&mut self, nav: Nav) -> Step {
        match &mut self.ask {
            Some(Ask::Told(_)) => {
                if nav.select || nav.back {
                    self.ask = None;
                }
                return Step::Stay;
            }
            Some(Ask::Delete(answer)) => {
                if nav.left || nav.right || nav.up || nav.down {
                    *answer = 1 - *answer;
                    self.sounds.push(Cue::UdlrMove);
                }
                let yes = nav.select && *answer == 1;
                if nav.select || nav.back {
                    self.ask = None;
                    self.sounds.push(Cue::Select);
                }
                if yes {
                    self.delete();
                }
                return Step::Stay;
            }
            None => {}
        }
        if nav.back {
            return Step::Back;
        }
        let n = self.entries.len();
        if n == 0 {
            return Step::Stay;
        }
        let row = self.row;
        if nav.up {
            self.row = (self.row + n - 1) % n;
        }
        if nav.down {
            self.row = (self.row + 1) % n;
        }
        if self.row != row {
            self.sounds.push(Cue::UdlrMove);
        }
        let e = &self.entries[self.row];
        if nav.button3 {
            self.ask = Some(Ask::Delete(0));
            self.sounds.push(Cue::Select);
        } else if nav.select && e.playable {
            // The list read the description alone; the file itself may be cut
            // short or gone since.
            match file::open(&e.path) {
                Ok(_) => {
                    log_line!("replay_theatre version=1 event=play file={}", e.path.display());
                    save::choose(e.path.clone());
                    self.sounds.push(Cue::Select);
                    return Step::Play;
                }
                Err(error) => self.ask = Some(Ask::Told(format!("This replay cannot be played: {error}."))),
            }
        }
        Step::Stay
    }

    fn delete(&mut self) {
        let e = &self.entries[self.row];
        match std::fs::remove_file(&e.path) {
            Ok(()) => {
                log_line!("replay_theatre version=1 event=delete file={}", e.path.display());
                self.entries.remove(self.row);
                self.row = self.row.min(self.entries.len().saturating_sub(1));
            }
            Err(error) => self.ask = Some(Ask::Told(format!("The replay was not deleted: {error}."))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(f: impl Fn(&mut Nav)) -> Nav {
        let mut nav = Nav::default();
        f(&mut nav);
        nav
    }

    fn fixture(name: &str, n: usize) -> (PathBuf, Theatre) {
        let dir = std::env::temp_dir().join(format!("grid-theatre-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for k in 0..n {
            let path = dir.join(format!("race{k:02}.drigreplay"));
            std::fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/replay/saved/v1.drigreplay"), &path).unwrap();
        }
        let names = Names { track: &|route| Some(format!("Track {route}")), car: &|_| None };
        let theatre = Theatre::open(&dir, &names, Some(&dir.join("race01.drigreplay")));
        (dir, theatre)
    }

    #[test]
    fn a_race_is_deleted_only_after_yes() {
        let (dir, mut t) = fixture("delete", 3);
        let labels = Labels::default();
        assert_eq!(t.entries[t.row].path, dir.join("race01.drigreplay"));
        let files = || std::fs::read_dir(&dir).unwrap().count();
        assert_eq!(t.step(press(|n| n.button3 = true)), Step::Stay);
        assert!(t.page(&labels).popup);
        // No is chosen first; Back is No.
        t.step(press(|n| n.select = true));
        assert_eq!((files(), t.ask.is_none()), (3, true));
        t.step(press(|n| n.button3 = true));
        t.step(press(|n| n.left = true));
        t.step(press(|n| n.back = true));
        assert_eq!(files(), 3);
        t.step(press(|n| n.button3 = true));
        t.step(press(|n| n.left = true));
        t.step(press(|n| n.select = true));
        assert_eq!((files(), t.entries.len()), (2, 2));
        assert!(!dir.join("race01.drigreplay").exists());
        assert_eq!(t.step(press(|n| n.back = true)), Step::Back);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_good_file_plays_and_a_bad_one_says_why() {
        let (dir, mut t) = fixture("play", 2);
        let labels = Labels::default();
        assert!(t.page(&labels).prompts.iter().any(|p| p.key == Key::Select));
        // Cut short after the list was read.
        let bytes = std::fs::read(&t.entries[t.row].path).unwrap();
        std::fs::write(&t.entries[t.row].path, &bytes[..bytes.len() / 2]).unwrap();
        assert_eq!(t.step(press(|n| n.select = true)), Step::Stay);
        assert!(t.page(&labels).question.contains("damaged"), "{}", t.page(&labels).question);
        t.step(press(|n| n.select = true));
        t.step(press(|n| n.down = true));
        assert_eq!(t.step(press(|n| n.select = true)), Step::Play);
        assert_eq!(save::take_chosen(), Some(t.entries[t.row].path.clone()));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_clip_is_named_as_one() {
        let names = Names { track: &|_| Some("Haruna".into()), car: &|_| None };
        let scene = [("game.route".to_owned(), "tracks/japan/haruna/route_1".to_owned())].into();
        let meta = file::Meta { clip: true, ticks: (4000, 4500), scene, ..Default::default() };
        let e = entry(file::Listed { path: "x.drigreplay".into(), size: 1, meta: Ok(meta) }, &names);
        assert!(e.name.ends_with(" (clip 0:08)") && e.help.contains("Length 0:08"), "{} {}", e.name, e.help);
    }

    #[test]
    fn the_date_has_the_time_on_the_players_clock() {
        // 31 December 2026, 22:35 UTC, and half a year later.
        for saved in [1_798_756_500_u64, 1_814_394_900] {
            let minutes = |c: Clock| {
                let day = (saved / 86_400 - 1..=saved / 86_400 + 1).find(|d| save::civil(*d) == (c[0], c[1], c[2])).unwrap();
                (day * 1440 + c[3] * 60 + c[4]) as i64
            };
            assert_eq!(minutes(utc(saved)), (saved / 60) as i64);
            let zone = minutes(local(saved).unwrap()) - minutes(utc(saved));
            assert!(zone.abs() <= 14 * 60 && zone % 15 == 0, "{zone}");
        }
        assert_eq!(date(utc(1_798_756_500)), "31 Dec 2026, 22:35");
        assert_eq!(date([2027, 1, 1, 0, 5]), "1 Jan 2027, 00:05");
    }

    #[test]
    fn an_empty_list_says_how_to_save_and_a_long_one_wraps() {
        let (dir, mut t) = fixture("empty", 0);
        let labels = Labels::default();
        let page = t.page(&labels);
        assert!(page.lines.is_empty() && page.help.contains("Press S"));
        for f in [|n: &mut Nav| n.select = true, |n: &mut Nav| n.button3 = true, |n: &mut Nav| n.down = true] {
            assert_eq!(t.step(press(f)), Step::Stay);
        }
        assert!(t.ask.is_none());
        std::fs::remove_dir_all(dir).unwrap();
        let (dir, mut t) = fixture("long", 40);
        t.row = 0;
        t.step(press(|n| n.up = true));
        assert_eq!(t.row, 39);
        assert_eq!(t.page(&labels).lines.iter().filter(|l| l.selected).count(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
