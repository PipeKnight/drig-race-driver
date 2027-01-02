// A window for `tools/import_autosport_track.py`: pick tracks and layouts,
// convert them, put them into DRIG and build career events on them
// (docs/AUTOSPORT_TRACK_IMPORT.md).
#![cfg_attr(not(test), windows_subsystem = "windows")]
mod events;
mod install;

use eframe::egui::{self, Color32, RichText};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc::{Receiver, Sender, channel},
    thread,
};

const GOOD: Color32 = Color32::from_rgb(90, 180, 90);
const BAD: Color32 = Color32::from_rgb(230, 100, 80);

#[derive(Deserialize, Clone)]
struct Track {
    name: String,
    title: String,
    /// GRID has this place too, in its own version.
    in_grid: bool,
    layouts: Vec<Layout>,
}

#[derive(Deserialize, Clone)]
struct Layout {
    route: String,
    title: String,
    /// Drift circuits, which DRIG offers for drift events instead of races.
    drift: bool,
    metres: u32,
    /// The lap from above, x and z in metres.
    course: Vec<[f32; 2]>,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
struct Settings {
    drig: PathBuf,
    grid: PathBuf,
    source: PathBuf,
    view: f32,
    crowd: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self { drig: PathBuf::new(), grid: PathBuf::new(), source: PathBuf::new(), view: 3., crowd: 1. }
    }
}

/// One track to convert with the options it was added with.
#[derive(Clone)]
struct Job {
    track: String,
    title: String,
    routes: Vec<String>,
    /// Race layouts that also get drift events.
    drift: Vec<String>,
    view: f32,
    crowd: f32,
}

impl Job {
    fn folder(&self) -> String {
        self.track.replace('_', "-")
    }
}

enum News {
    Tracks(Result<Vec<Track>, String>),
    /// The job begins; it has this many layouts.
    Started(usize, usize),
    Line(String),
    Finished(usize, Result<(), String>),
    AllDone,
}

/// Keeps a helper program from opening a console window.
fn hidden(command: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    command
}

/// The repository: the folder above this program, or the current one, that has the script.
fn repository() -> Option<PathBuf> {
    let starts = [std::env::current_exe().ok(), std::env::current_dir().ok()];
    starts.iter().flatten().flat_map(|p| p.ancestors()).find(|p| p.join(SCRIPT).is_file()).map(Path::to_path_buf)
}

const SCRIPT: &str = "tools/import_autosport_track.py";

fn script(repo: &Path, settings: &Settings) -> Command {
    let mut command = Command::new("python");
    hidden(&mut command).current_dir(repo).args(["-I", "-u", "-X", "utf8", SCRIPT]).arg(&settings.source).arg(&settings.grid);
    command.stdin(Stdio::null());
    command
}

fn read_tracks(repo: &Path, settings: &Settings) -> Result<Vec<Track>, String> {
    let out = script(repo, settings).arg("--json").output().map_err(|e| format!("Python did not start: {e}"))?;
    if !out.status.success() {
        return Err(last_line(&String::from_utf8_lossy(&out.stderr)));
    }
    let mut tracks: Vec<Track> = serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())?;
    // The ones GRID lacks first.
    tracks.sort_by(|a, b| (a.in_grid, &a.title).cmp(&(b.in_grid, &b.title)));
    if tracks.is_empty() { Err("no tracks in this folder".into()) } else { Ok(tracks) }
}

fn last_line(text: &str) -> String {
    text.lines().map(str::trim).rfind(|l| !l.is_empty()).unwrap_or("the script stopped without a message").into()
}

/// Converts one job into `local/track-converter/new` and installs it.
fn convert(repo: &Path, settings: &Settings, job: &Job, tell: &dyn Fn(News)) -> Result<(), String> {
    let new = repo.join("local/track-converter/new");
    let finished = new.join(job.folder());
    if finished.exists() {
        fs::remove_dir_all(&finished).map_err(|e| format!("an unfinished conversion could not be cleared: {e}"))?;
    }
    fs::create_dir_all(&new).map_err(|e| e.to_string())?;
    if install::running() {
        return Err("DRIG is running: close it first".into());
    }
    let pack = install::pack_for(&install::list(&settings.drig, &settings.grid), &job.folder())
        .ok_or("DRIG has no place left (six, and your events take one): remove a track first")?;
    let mut child = script(repo, settings)
        .arg(format!("{}/{}", job.track, job.routes.join(",")))
        .args(["--title", job.title.trim(), "--pack", &pack.to_string(), "--drift", &job.drift.join(",")])
        .args(["--view", &job.view.to_string(), "--crowd", &job.crowd.to_string(), "--out"])
        .arg(&new)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Python did not start: {e}"))?;
    let errors = child.stderr.take().map(|mut e| {
        thread::spawn(move || {
            let mut text = Vec::new();
            let _ = e.read_to_end(&mut text);
            String::from_utf8_lossy(&text).into_owned()
        })
    });
    for line in child.stdout.take().into_iter().flat_map(|out| BufReader::new(out).lines()).map_while(Result::ok) {
        tell(News::Line(line));
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    let errors = errors.and_then(|t| t.join().ok()).unwrap_or_default();
    if !status.success() {
        errors.lines().for_each(|l| tell(News::Line(l.into())));
        return Err(last_line(&errors));
    }
    let work = repo.join("local/track-converter");
    install::install(&settings.drig, &work.join("previous"), &finished, &job.folder())
        .map_err(|e| format!("converted, but not installed: {e}"))?;
    events::refresh(&settings.grid, &settings.drig, &work).map_err(|e| format!("installed, but your events were not updated: {e}"))
}

struct App {
    repo: Option<PathBuf>,
    settings: Settings,
    saved: String,
    tracks: Vec<Track>,
    chosen: usize,
    ticked: BTreeSet<String>,
    /// Race layouts ticked for drift events as well.
    drifting: BTreeSet<String>,
    shown: Option<String>,
    title: String,
    jobs: Vec<(Job, State)>,
    installed: Vec<install::Installed>,
    /// The layout whose map is open, by the mod's folder.
    tested: BTreeMap<String, String>,
    /// The mod whose Remove was clicked once.
    removing: Option<String>,
    news: (Sender<News>, Receiver<News>),
    loading: bool,
    working: bool,
    progress: (usize, usize),
    log: Vec<String>,
    /// The last result, and whether it is good.
    notice: Option<(String, bool)>,
    on_events: bool,
    /// Why there is none is the error.
    game: Result<events::Game, String>,
    courses: Vec<events::Course>,
    events: Result<events::Events, String>,
    /// The event in the editor, and its place in the list unless it is new.
    draft: Option<(events::Event, Option<usize>)>,
    /// The track whose layouts the editor shows.
    place: String,
    /// The event whose Delete was clicked once.
    deleting: Option<usize>,
}

#[derive(PartialEq)]
enum State {
    Waiting,
    Working,
    Done,
    Failed(String),
}

impl App {
    fn new() -> Self {
        let repo = repository();
        let settings = repo
            .as_ref()
            .and_then(|r| fs::read(r.join("local/track-converter/settings.json")).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let mut app = Self {
            repo,
            settings,
            saved: String::new(),
            tracks: vec![],
            chosen: 0,
            ticked: BTreeSet::new(),
            drifting: BTreeSet::new(),
            shown: None,
            title: String::new(),
            jobs: vec![],
            installed: vec![],
            tested: BTreeMap::new(),
            removing: None,
            news: channel(),
            loading: false,
            working: false,
            progress: (0, 0),
            log: vec![],
            notice: None,
            on_events: false,
            game: Err(String::new()),
            courses: vec![],
            events: Ok(Default::default()),
            draft: None,
            place: String::new(),
            deleting: None,
        };
        app.saved = serde_json::to_string_pretty(&app.settings).unwrap_or_default();
        app.folders_changed();
        app
    }

    fn work(&self) -> PathBuf {
        self.repo.clone().unwrap_or_default().join("local/track-converter")
    }

    fn previous(&self) -> PathBuf {
        self.work().join("previous")
    }

    /// Reads again what is in the DRIG folder.
    fn look(&mut self) {
        let there = self.drig_problem().is_none();
        self.installed = if there { install::list(&self.settings.drig, &self.settings.grid) } else { vec![] };
        self.events = if there { events::load(&self.settings.drig) } else { Ok(Default::default()) };
        self.courses = self.game.as_ref().map(|g| g.courses(&self.settings.drig)).unwrap_or_default();
    }

    fn drig_problem(&self) -> Option<&'static str> {
        (!self.settings.drig.join("DRIG-data").is_dir()).then_some("no DRIG-data here (start DRIG once)")
    }

    fn grid_problem(&self) -> Option<&'static str> {
        (!self.settings.grid.join("database/schema.bin").is_file()).then_some("no GRID (2008) here")
    }

    fn source_problem(&self) -> Option<&'static str> {
        (!self.settings.source.join("tracks/locations").is_dir()).then_some("no GRID Autosport here")
    }

    fn folders_changed(&mut self) {
        self.game = match self.grid_problem() {
            None => events::Game::read(&self.settings.grid),
            Some(problem) => Err(problem.into()),
        };
        self.draft = None;
        self.look();
        self.tracks.clear();
        if let (Some(repo), None, None, false) = (self.repo.clone(), self.grid_problem(), self.source_problem(), self.loading) {
            self.loading = true;
            let (send, settings) = (self.news.0.clone(), self.settings.clone());
            thread::spawn(move || {
                let _ = send.send(News::Tracks(read_tracks(&repo, &settings)));
            });
        }
    }

    fn choose(&mut self, index: usize) {
        self.chosen = index;
        if let Some(track) = self.tracks.get(index) {
            self.title = track.title.clone();
            self.drifting.clear();
            self.ticked = track.layouts.iter().map(|l| l.route.clone()).collect();
            self.shown = track.layouts.first().map(|l| l.route.clone());
        }
    }

    fn start(&mut self) {
        let Some(repo) = self.repo.clone() else { return };
        let jobs: Vec<_> =
            self.jobs.iter().enumerate().filter(|(_, (_, s))| *s == State::Waiting).map(|(i, (j, _))| (i, j.clone())).collect();
        let (send, settings) = (self.news.0.clone(), self.settings.clone());
        self.working = true;
        self.notice = None;
        self.log.clear();
        thread::spawn(move || {
            let tell = |news| {
                let _ = send.send(news);
            };
            for (index, job) in jobs {
                tell(News::Started(index, job.routes.len()));
                tell(News::Finished(index, convert(&repo, &settings, &job, &tell)));
            }
            tell(News::AllDone);
        });
    }

    fn hear(&mut self) {
        while let Ok(news) = self.news.1.try_recv() {
            match news {
                News::Tracks(result) => {
                    self.loading = false;
                    match result {
                        Ok(tracks) => {
                            self.tracks = tracks;
                            self.choose(0);
                        }
                        Err(error) => self.notice = Some((format!("The tracks could not be read: {error}"), false)),
                    }
                }
                News::Started(index, layouts) => {
                    self.jobs[index].1 = State::Working;
                    self.progress = (0, layouts);
                }
                News::Line(line) => {
                    self.progress.0 += usize::from(line.starts_with("== route_"));
                    self.log.push(line);
                }
                News::Finished(index, result) => {
                    self.jobs[index].1 = result.map_or_else(State::Failed, |()| State::Done);
                    self.look();
                }
                News::AllDone => {
                    self.working = false;
                    let failed = self.jobs.iter().filter(|(_, s)| matches!(s, State::Failed(_))).count();
                    self.notice = Some(match failed {
                        0 => ("All converted and installed in DRIG.".into(), true),
                        n => (format!("{n} of the tracks did not work; the reason is beside each."), false),
                    });
                }
            }
        }
    }

    fn report(&mut self, result: Result<(), String>, good: String) {
        self.notice = Some(match result {
            Ok(()) => (good, true),
            Err(error) => (error, false),
        });
        self.look();
    }

    /// The events follow a track that came or went.
    fn refreshed(&self, result: std::io::Result<()>) -> Result<(), String> {
        result.map_err(|e| e.to_string())?;
        events::refresh(&self.settings.grid, &self.settings.drig, &self.work()).map_err(|e| format!("done, but your events were not updated: {e}"))
    }

    fn save(&mut self) {
        let text = serde_json::to_string_pretty(&self.settings).unwrap_or_default();
        if let Some(repo) = self.repo.as_ref().filter(|_| text != self.saved) {
            let folder = repo.join("local/track-converter");
            if fs::create_dir_all(&folder).and_then(|()| fs::write(folder.join("settings.json"), &text)).is_ok() {
                self.saved = text;
            }
        }
    }

    fn folders(&mut self, ui: &mut egui::Ui) {
        let problems = [self.drig_problem(), self.grid_problem(), self.source_problem()];
        let mut changed = false;
        egui::Grid::new("folders").num_columns(4).show(ui, |ui| {
            let rows = [
                ("DRIG folder", &mut self.settings.drig),
                ("GRID (2008) folder", &mut self.settings.grid),
                ("Import from: GRID Autosport", &mut self.settings.source),
            ];
            for ((label, path), problem) in rows.into_iter().zip(problems) {
                ui.label(label);
                let mut text = path.display().to_string();
                if ui.add_sized([480., 20.], egui::TextEdit::singleline(&mut text)).changed() {
                    *path = PathBuf::from(text.trim().trim_matches('"'));
                    changed = true;
                }
                if ui.button("Browse…").clicked()
                    && let Some(folder) = rfd::FileDialog::new().set_directory(&*path).pick_folder()
                {
                    *path = folder;
                    changed = true;
                }
                match problem {
                    None => ui.colored_label(GOOD, "✔"),
                    Some(problem) => ui.colored_label(BAD, problem),
                };
                ui.end_row();
            }
        });
        if changed {
            self.folders_changed();
        }
    }

    fn picker(&mut self, ui: &mut egui::Ui) {
        if self.loading {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Reading the tracks…");
            });
            return;
        }
        if self.tracks.is_empty() {
            ui.label("Set the folders above to see the tracks.");
            return;
        }
        let mut choice = self.chosen;
        ui.horizontal(|ui| {
            ui.label("Track");
            egui::ComboBox::from_id_salt("track").width(300.).height(500.).selected_text(&self.tracks[choice].title).show_ui(ui, |ui| {
                for (in_grid, heading) in [(false, "Not in GRID"), (true, "Also in GRID")] {
                    let count = self.tracks.iter().filter(|t| t.in_grid == in_grid).count();
                    if count == 0 {
                        continue;
                    }
                    ui.strong(format!("{heading} ({count})"));
                    for (i, track) in self.tracks.iter().enumerate().filter(|(_, t)| t.in_grid == in_grid) {
                        ui.selectable_value(&mut choice, i, &track.title);
                    }
                    ui.add_space(6.);
                }
            });
        });
        if choice != self.chosen {
            self.choose(choice);
        }
        let track = self.tracks[self.chosen].clone();
        ui.horizontal(|ui| {
            ui.label("Name in the menus");
            ui.add(egui::TextEdit::singleline(&mut self.title).desired_width(230.));
        });
        ui.add_space(4.);
        ui.columns(2, |columns| {
            let ui = &mut columns[0];
            ui.horizontal(|ui| {
                ui.strong("Layouts");
                if ui.small_button("All").clicked() {
                    self.ticked = track.layouts.iter().map(|l| l.route.clone()).collect();
                }
                if ui.small_button("None").clicked() {
                    self.ticked.clear();
                }
            });
            for layout in &track.layouts {
                let mut on = self.ticked.contains(&layout.route);
                let text = format!("{}  ({:.1} km)", layout.title, layout.metres as f32 / 1000.);
                let (answer, row) = ui
                    .horizontal(|ui| {
                        let answer = ui.checkbox(&mut on, text);
                        if !layout.drift {
                            let mut drift = on && self.drifting.contains(&layout.route);
                            let also = ui
                                .add_enabled(on, egui::Checkbox::new(&mut drift, "+ drift"))
                                .on_hover_text("Offer Drift Battle and Drift GP here too, besides the races");
                            if also.changed() {
                                if drift { self.drifting.insert(layout.route.clone()) } else { self.drifting.remove(&layout.route) };
                            }
                        }
                        (answer, ui.min_rect())
                    })
                    .inner;
                if answer.changed() {
                    if on { self.ticked.insert(layout.route.clone()) } else { self.ticked.remove(&layout.route) };
                }
                if ui.rect_contains_pointer(row) {
                    self.shown = Some(layout.route.clone());
                }
            }
            if let Some(layout) = track.layouts.iter().find(|l| Some(&l.route) == self.shown.as_ref()) {
                map(&mut columns[1], layout);
            }
        });
        ui.add_space(4.);
        ui.add(egui::Slider::new(&mut self.settings.view, 1.0..=5.0).step_by(0.5).text("view distance (× Autosport's)"));
        let mut crowd = self.settings.crowd * 100.;
        if ui.add(egui::Slider::new(&mut crowd, 0.0..=100.0).step_by(10.).suffix(" %").text("crowd")).changed() {
            self.settings.crowd = crowd / 100.;
        }
        ui.add_space(4.);
        let ready = !self.ticked.is_empty() && !self.title.trim().is_empty() && !self.working;
        if ui.horizontal(|ui| ui.add_enabled(ready, egui::Button::new("Add to the list")).clicked()).inner {
            let job = Job {
                track: track.name.clone(),
                title: self.title.clone(),
                routes: self.ticked.iter().cloned().collect(),
                drift: self.drifting.intersection(&self.ticked).cloned().collect(),
                view: self.settings.view,
                crowd: self.settings.crowd,
            };
            self.jobs.retain(|(j, _)| j.track != job.track);
            self.jobs.push((job, State::Waiting));
        }
    }

    fn queue(&mut self, ui: &mut egui::Ui) {
        ui.strong("To convert");
        if self.jobs.is_empty() {
            ui.weak("Nothing yet: pick a track and add it to the list.");
        }
        let mut drop = None;
        for (i, (job, state)) in self.jobs.iter().enumerate() {
            ui.horizontal_wrapped(|ui| {
                match state {
                    State::Waiting => ui.label("•"),
                    State::Working => ui.spinner(),
                    State::Done => ui.colored_label(GOOD, "✔"),
                    State::Failed(_) => ui.colored_label(BAD, "✖"),
                };
                let layouts = if job.routes.len() == 1 { "1 layout".into() } else { format!("{} layouts", job.routes.len()) };
                ui.label(format!("{}: {layouts}", job.title));
                if !self.working && ui.small_button("Take off").clicked() {
                    drop = Some(i);
                }
                if let State::Failed(reason) = state {
                    ui.colored_label(BAD, reason);
                }
            });
        }
        if let Some(i) = drop {
            self.jobs.remove(i);
        }
        let waiting = self.jobs.iter().any(|(_, s)| *s == State::Waiting);
        let ready = waiting && !self.working && self.drig_problem().is_none();
        let button = egui::Button::new(RichText::new("Convert and install").strong());
        if ui.horizontal(|ui| ui.add_enabled(ready, button).clicked()).inner {
            self.start();
        }
        if self.working {
            let (done, all) = self.progress;
            ui.add(egui::ProgressBar::new(done as f32 / all.max(1) as f32).text(format!("{done} of {all} layouts")).animate(true));
        }
        if !self.log.is_empty() {
            egui::CollapsingHeader::new("Details").show(ui, |ui| {
                egui::ScrollArea::both().max_height(180.).stick_to_bottom(true).show(ui, |ui| {
                    ui.add(egui::Label::new(RichText::new(self.log.join("\n")).monospace().size(10.)).extend());
                });
            });
        }
    }

    fn library(&mut self, ui: &mut egui::Ui) {
        let tracks = self.installed.iter().filter(|i| i.name != events::FOLDER).count();
        ui.strong(format!("In DRIG: {tracks} added tracks, room for {} more", 6_usize.saturating_sub(self.installed.len())))
            .on_hover_text("DRIG has six places; your events take one of them");
        let (mut remove, mut undo, mut test) = (None, None, None);
        let previous = self.previous();
        for item in self.installed.iter().filter(|i| i.name != events::FOLDER) {
            let id = ui.make_persistent_id(("installed", &item.name));
            egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false)
                .show_header(ui, |ui| {
                    ui.label(format!("{} ({})", item.title, item.layouts.len())).on_hover_text(format!("mods folder: {}", item.name));
                    ui.add_enabled_ui(!self.working, |ui| {
                        if previous.join(&item.name).is_dir() && ui.small_button("Undo").on_hover_text("Bring back the version before the last install").clicked() {
                            undo = Some((item.name.clone(), item.title.clone()));
                        }
                        // Two clicks, because it cannot be undone.
                        if self.removing.as_ref() != Some(&item.name) {
                            if ui.small_button("Remove").clicked() {
                                self.removing = Some(item.name.clone());
                            }
                        // Keep stands where Remove was, so that a double click removes nothing.
                        } else if ui.small_button("Keep").clicked() {
                            self.removing = None;
                        } else if ui.small_button(RichText::new("Really remove?").color(Color32::LIGHT_RED)).clicked() {
                            remove = Some((item.name.clone(), item.title.clone()));
                        }
                    });
                })
                .body(|ui| {
                    // The map beside the list is that of the layout last pointed at.
                    let shown = self.tested.get(&item.name).or(item.layouts.first()).cloned();
                    ui.columns(2, |columns| {
                        for (i, (layout, called)) in item.layouts.iter().zip(&item.called).enumerate() {
                            let row = columns[0].horizontal(|ui| {
                                let events = item.events[i];
                                let buttons = [
                                    ("Race", events.race, None, "Start DRIG on this layout in a race"),
                                    ("Battle", events.drift, Some("drift_battle"), "Start DRIG on this layout in a Drift Battle"),
                                    ("GP", events.drift, Some("drift_gp"), "Start DRIG on this layout in a Drift GP"),
                                ];
                                for (text, _, kind, hint) in buttons.into_iter().filter(|b| b.1) {
                                    if ui.add_enabled(!self.working, egui::Button::new(text).small()).on_hover_text(hint).clicked() {
                                        test = Some((item.routes[i].clone(), kind, format!("{called} ({text})")));
                                    }
                                }
                                let name = RichText::new(called);
                                ui.label(if shown.as_ref() == Some(layout) { name.strong() } else { name });
                            });
                            if columns[0].rect_contains_pointer(row.response.rect) {
                                self.tested.insert(item.name.clone(), layout.clone());
                            }
                        }
                        if let Some(known) = shown.as_ref().and_then(|l| of_folder(&self.tracks, l)) {
                            columns[1].weak(format!("{:.1} km", known.metres as f32 / 1000.));
                            map(&mut columns[1], known);
                        }
                    });
                });
        }
        if let Some((name, title)) = remove {
            self.removing = None;
            let result = self.refreshed(install::remove(&self.settings.drig, &previous, &name));
            self.report(result, format!("{title} removed."));
        }
        if let Some((name, title)) = undo {
            let result = self.refreshed(install::undo(&self.settings.drig, &previous, &name));
            self.report(result, format!("{title}: the earlier version is back."));
        }
        if let Some((route, kind, called)) = test {
            let drig = &self.settings.drig;
            let started = match install::executable(drig) {
                _ if install::running() => Err(std::io::Error::other("DRIG is running already")),
                Some(exe) => {
                    let mut command = Command::new(exe);
                    command.current_dir(drig);
                    // `--track` starts a layout's races where it has both, so a drift event is chosen as the menu does it.
                    match kind {
                        None => Ok(command.args(["--track", &route])),
                        Some(kind) => install::choose_event(drig, kind, &route).map(|()| command.arg("--race")),
                    }
                    .and_then(|c| c.spawn())
                    .map(drop)
                }
                None => Err(std::io::Error::other("no DRIG program in the DRIG folder")),
            };
            self.report(started.map_err(|e| e.to_string()), format!("DRIG starts on {called}."));
        }
    }

    fn event_list(&mut self, ui: &mut egui::Ui) {
        ui.strong("Your career events");
        let events = match &self.events {
            Ok(events) => events.clone(),
            Err(error) => {
                ui.colored_label(BAD, format!("They could not be read: {error}"));
                return;
            }
        };
        if events.list.is_empty() {
            ui.weak("None yet. An event is a series of races with prize money.");
        }
        let mut delete = None;
        for (i, event) in events.list.iter().enumerate() {
            ui.horizontal_wrapped(|ui| {
                let open = self.draft.as_ref().is_some_and(|d| d.1 == Some(i));
                let races = if event.races.len() == 1 { "1 race".into() } else { format!("{} races", event.races.len()) };
                if ui.selectable_label(open, format!("{} ({races})", event.name)).clicked() {
                    self.draft = Some((event.clone(), Some(i)));
                }
                if self.deleting != Some(i) {
                    if ui.small_button("Delete").clicked() {
                        self.deleting = Some(i);
                    }
                } else if ui.small_button("Keep").clicked() {
                    self.deleting = None;
                } else if ui.small_button(RichText::new("Really delete?").color(Color32::LIGHT_RED)).clicked() {
                    delete = Some(i);
                }
                let gone = event.races.iter().filter(|r| !self.courses.iter().any(|c| c.route == r.route)).count();
                if gone > 0 {
                    ui.colored_label(BAD, format!("{gone} left out: track not installed"));
                }
            });
        }
        ui.add_space(4.);
        if ui.horizontal(|ui| ui.button("New event").clicked()).inner
            && let Some(first) = self.game.as_ref().ok().and_then(|g| g.templates.first())
        {
            let event = events::Event { number: None, name: String::new(), like: first.id, prize: first.prize, races: vec![] };
            self.draft = Some((event, None));
        }
        ui.add_space(8.);
        ui.weak("In DRIG: GRID World > Race Events > MY EVENTS. You need a team of your own. They pay money, but no reputation.");
        if let Some(i) = delete {
            let mut left = events;
            let name = left.list.remove(i).name;
            (self.deleting, self.draft) = (None, None);
            self.keep(left, format!("{name} deleted."));
        }
    }

    fn keep(&mut self, events: events::Events, good: String) {
        let result = match &self.game {
            Ok(game) => events::save(game, &self.settings.drig, &self.work(), events).map(drop),
            Err(error) => Err(error.clone()),
        };
        if result.is_ok() {
            self.draft = None;
        }
        self.report(result, good);
    }

    fn event_editor(&mut self, ui: &mut egui::Ui) {
        let game = match &self.game {
            Ok(game) => game,
            Err(error) => {
                ui.label(format!("Set the GRID (2008) folder above: {error}"));
                return;
            }
        };
        let Some((event, at)) = &mut self.draft else {
            ui.weak("Pick an event on the left, or make a new one.");
            return;
        };
        egui::Grid::new("event").num_columns(2).show(ui, |ui| {
            ui.label("Name");
            ui.add(egui::TextEdit::singleline(&mut event.name).desired_width(300.).char_limit(40));
            ui.end_row();
            ui.label("Cars and opponents of");
            let called = |t: &events::Template| format!("{}: {}", t.kind, t.name);
            let now = game.template(event.like).map(called).unwrap_or_default();
            egui::ComboBox::from_id_salt("like").width(300.).height(500.).selected_text(now).show_ui(ui, |ui| {
                for (drift, heading) in [(false, "Races"), (true, "Drift battles")] {
                    ui.strong(heading);
                    for template in game.templates.iter().filter(|t| t.drift == drift) {
                        if ui.selectable_value(&mut event.like, template.id, called(template)).clicked() {
                            event.prize = template.prize;
                        }
                    }
                }
            });
            ui.end_row();
            ui.label("Prize for first");
            ui.add(egui::DragValue::new(&mut event.prize).range(1_000..=10_000_000).speed(1_000));
            ui.end_row();
        });
        let template = game.template(event.like);
        let drift = template.is_some_and(|t| t.drift);
        if let Some(template) = template {
            ui.weak(format!("Cars you can enter: {}", template.cars.join(", ")));
        }
        ui.add_space(6.);
        ui.strong(format!("Races ({} of {})", event.races.len(), events::MOST_RACES))
            .on_hover_text("On your first run DRIG drives them in this order, but a second layout of the same track comes after the others.");
        let (mut change, count) = (None, event.races.len());
        let mut wrong = 0;
        for (i, race) in event.races.iter_mut().enumerate() {
            ui.horizontal_wrapped(|ui| {
                if ui.add_enabled(i > 0, egui::Button::new("⬆").small()).clicked() {
                    change = Some((i, Some(i - 1)));
                }
                if ui.add_enabled(i + 1 < count, egui::Button::new("⬇").small()).clicked() {
                    change = Some((i, Some(i + 1)));
                }
                let unit = if race.laps == 1 { " lap" } else { " laps" };
                ui.add(egui::DragValue::new(&mut race.laps).range(1..=50).suffix(unit));
                ui.label(&race.title);
                if ui.small_button("✖").on_hover_text("Take this race out").clicked() {
                    change = Some((i, None));
                }
                match self.courses.iter().find(|c| c.route == race.route) {
                    None => _ = ui.colored_label(BAD, "not installed, left out"),
                    Some(course) if !course.fits(drift) => {
                        wrong += 1;
                        ui.colored_label(BAD, if drift { "has no drift battles" } else { "has no races" });
                    }
                    Some(_) => {}
                }
            });
        }
        match change {
            Some((i, Some(to))) => event.races.swap(i, to),
            Some((i, None)) => _ = event.races.remove(i),
            None => {}
        }
        if event.races.len() < events::MOST_RACES {
            ui.add_space(4.);
            let fitting: Vec<_> = self.courses.iter().filter(|c| c.fits(drift)).collect();
            if !fitting.iter().any(|c| c.place == self.place) {
                self.place = fitting.first().map(|c| c.place.clone()).unwrap_or_default();
            }
            ui.horizontal(|ui| {
                ui.label("Add a race at");
                egui::ComboBox::from_id_salt("place").width(230.).height(500.).selected_text(&self.place).show_ui(ui, |ui| {
                    for (added, heading) in [(true, "Added tracks"), (false, "GRID's tracks")] {
                        let mut places: Vec<_> = fitting.iter().filter(|c| c.added == added).map(|c| &c.place).collect();
                        places.dedup();
                        if !places.is_empty() {
                            ui.strong(heading);
                        }
                        for place in places {
                            ui.selectable_value(&mut self.place, place.clone(), place);
                        }
                    }
                });
            });
            ui.horizontal_wrapped(|ui| {
                for course in fitting.into_iter().filter(|c| c.place == self.place) {
                    if ui.button(format!("+ {} ({:.1} km)", course.name, course.km)).clicked() {
                        // About ten kilometres, as GRID's shorter career races.
                        let laps = (10. / course.km.max(1.)).round().clamp(1., 5.) as i32;
                        event.races.push(events::Race { route: course.route.clone(), title: format!("{}: {}", course.place, course.name), laps });
                    }
                }
            });
        }
        ui.add_space(8.);
        let problem = if event.name.trim().is_empty() {
            Some("Give it a name.")
        } else if event.races.is_empty() {
            Some("Add at least one race.")
        } else if wrong > 0 {
            Some("Take out the races that do not fit these cars.")
        } else {
            None
        };
        let (mut save, mut cancel) = (false, false);
        ui.horizontal(|ui| {
            save = ui.add_enabled(problem.is_none(), egui::Button::new(RichText::new("Save to DRIG").strong())).clicked();
            cancel = ui.button("Cancel").clicked();
            if let Some(problem) = problem {
                ui.weak(problem);
            }
        });
        if save && let Ok(mut events) = self.events.clone() {
            let (event, at) = (event.clone(), *at);
            let good = format!("{} is in DRIG, under Race Events > MY EVENTS.", event.name);
            match at {
                Some(i) if i < events.list.len() => events.list[i] = event,
                _ => events.list.push(event),
            }
            self.keep(events, good);
        } else if cancel {
            self.draft = None;
        }
    }
}

/// The layout that the converter puts in this track folder: `chicago` for route 0, `chicago_2` for route 2.
fn of_folder<'a>(tracks: &'a [Track], folder: &str) -> Option<&'a Layout> {
    tracks.iter().find_map(|track| {
        let rest = folder.strip_prefix(&track.name)?;
        let route = if rest.is_empty() { "0" } else { rest.strip_prefix('_')? };
        track.layouts.iter().find(|l| l.route == route)
    })
}

/// The lap from above, north up, with its start.
fn map(ui: &mut egui::Ui, layout: &Layout) {
    let (space, painter) = ui.allocate_painter(egui::vec2(ui.available_width(), 170.), egui::Sense::hover());
    let points: Vec<_> = layout.course.iter().map(|[x, z]| egui::pos2(*x, *z)).collect();
    let bounds = egui::Rect::from_points(&points);
    if points.len() < 2 || !(bounds.width() > 0. && bounds.height() > 0.) {
        return;
    }
    let area = space.rect.shrink(10.);
    let scale = (area.width() / bounds.width()).min(area.height() / bounds.height());
    let place = |p: egui::Pos2| area.center() + (p - bounds.center()) * scale;
    let line: Vec<_> = points.iter().map(|p| place(*p)).collect();
    painter.add(egui::Shape::closed_line(line.clone(), egui::Stroke::new(3_f32, ui.visuals().text_color())));
    // An arrow head at the start tells a layout from its reverse.
    let after = line.iter().find(|p| p.distance(line[0]) > 8.).unwrap_or(&line[1]);
    let ahead = (*after - line[0]).normalized();
    let head = [line[0] + ahead * 16., line[0] + ahead.rot90() * 9., line[0] - ahead.rot90() * 9.];
    painter.add(egui::Shape::convex_polygon(head.to_vec(), BAD, egui::Stroke::NONE));
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.hear();
        if self.working || self.loading {
            ctx.request_repaint_after(std::time::Duration::from_millis(150));
        }
        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                if self.repo.is_none() {
                    ui.colored_label(BAD, format!("Keep this program inside the DRIG source folder: {SCRIPT} was not found."));
                    return;
                }
                ui.add_enabled_ui(!self.working, |ui| self.folders(ui));
                ui.separator();
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.on_events, false, RichText::new("Tracks").heading());
                    ui.selectable_value(&mut self.on_events, true, RichText::new("Events").heading());
                });
                ui.separator();
                ui.columns(2, |columns| {
                    if self.on_events {
                        // A conversion rebuilds the events when it is done.
                        columns[0].add_enabled_ui(!self.working, |ui| self.event_list(ui));
                        columns[1].add_enabled_ui(!self.working, |ui| self.event_editor(ui));
                        return;
                    }
                    self.picker(&mut columns[0]);
                    self.queue(&mut columns[1]);
                    columns[1].separator();
                    self.library(&mut columns[1]);
                });
                if let Some((text, good)) = &self.notice {
                    ui.separator();
                    ui.colored_label(if *good { GOOD } else { BAD }, text);
                }
            });
        });
        self.save();
    }
}

fn main() -> eframe::Result {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).unwrap_or_default();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1040., 720.]).with_min_inner_size([760., 480.]).with_icon(icon),
        ..Default::default()
    };
    eframe::run_native("Track Converter", options, Box::new(|_| Ok(Box::new(App::new()))))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One whole conversion into a DRIG folder made for the test. Needs the
    /// games: TRACK_CONVERTER_GRID and TRACK_CONVERTER_AUTOSPORT.
    #[test]
    #[ignore = "reads the installed games"]
    fn a_layout_is_converted_and_installed() {
        let folder = |name| PathBuf::from(std::env::var(name).unwrap());
        let repo = std::env::current_dir().unwrap().ancestors().find(|p| p.join(SCRIPT).is_file()).unwrap().to_path_buf();
        let drig = repo.join("local/track-converter/test-drig");
        let _ = fs::remove_dir_all(&drig);
        fs::create_dir_all(drig.join("DRIG-data")).unwrap();
        let settings = Settings {
            drig: drig.clone(),
            grid: folder("TRACK_CONVERTER_GRID"),
            source: folder("TRACK_CONVERTER_AUTOSPORT"),
            ..Default::default()
        };
        let tracks = read_tracks(&repo, &settings).unwrap();
        let track = tracks.iter().find(|t| t.name == "brands_hatch").unwrap();
        let shared = |name| tracks.iter().find(|t| t.name == name).unwrap().in_grid;
        assert!(!track.in_grid && !shared("chicago") && shared("san_francisco") && shared("okutama_gp"));
        let job = Job { track: track.name.clone(), title: track.title.clone(), routes: vec!["2".into(), "4".into()], drift: vec!["2".into()], view: 3., crowd: 0.5 };
        assert!(track.layouts.iter().any(|l| l.route == "4" && l.drift));
        assert_eq!(of_folder(&tracks, "brands_hatch").map(|l| &l.route[..]), Some("0"));
        assert_eq!(of_folder(&tracks, "brands_hatch_4").map(|l| &l.route[..]), Some("4"));
        assert!(of_folder(&tracks, "brands_hatch_99").is_none());
        let heard = std::cell::RefCell::new(0);
        convert(&repo, &settings, &job, &|news| {
            *heard.borrow_mut() += usize::from(matches!(&news, News::Line(l) if l.starts_with("== route_")));
        })
        .unwrap();
        let found = install::list(&drig, &settings.grid);
        assert_eq!((*heard.borrow(), found.len(), found[0].pack), (2, 1, 4));
        assert_eq!(found[0].layouts, ["brands_hatch_2", "brands_hatch_4"]);
        let offered: Vec<_> = found[0].events.iter().map(|e| (e.race, e.drift)).collect();
        assert_eq!(offered, [(true, true), (false, true)]);
        // The names of the menus, not those of the folders.
        assert_eq!(found[0].title, track.title);
        assert!(found[0].called.iter().zip(&found[0].layouts).all(|(called, layout)| called != layout));
        // A failure comes back as the script's own reason.
        let wrong = Job { routes: vec!["99".into()], ..job };
        assert!(convert(&repo, &settings, &wrong, &|_| {}).unwrap_err().contains("no track brands_hatch/99"));
        fs::remove_dir_all(&drig).unwrap();
    }
}
