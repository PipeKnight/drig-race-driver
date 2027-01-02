//! PC Settings (backlog row 423; owner-endorsed PC Settings guidance of
//! 2026-12-15, OWNER_QUEUE Q54): one entry in Options that lists every
//! player setting by category ([research](../../../docs/OPTIONS_MENUS.md)).
//!
//! - AUTHORED: the original has no such hub. Its Options are six buttons
//!   (Profile, Driving, OSD, Graphics, Sound, Bonus) on the title screen and
//!   a shorter list in the pause menu (docs/OPTIONS_MENUS.md section 1). The
//!   hub is reached from both, as one more row of the Options list, and from
//!   Race Options.
//! - Seven categories in the guidance's order. Each page is a list of
//!   [`Entry`]s: section headers and [`Setting`]s. A setting reads and
//!   writes [`Values`], so Undo, reset to default and saving are the same
//!   for all of them.
//! - A setting that does nothing here, or not with another setting's value,
//!   is greyed and its help says why, as the original greys an item with
//!   nothing to choose (`disable_on_one_option`).
//! - A setting that does not take effect at once carries a mark
//!   ([`Applies`]), and leaving the settings in a race says which rows wait
//!   ([`waiting`]).
use crate::bindings::{self, Class};
use crate::front_end::{Aid, Video, VideoRow};
use crate::graphics_options::Opt;
use crate::input::Action;
use crate::menu_panel::{Applies, Key, Kind, Line, Page, Prompt};
use crate::pause_menu::{Field, Labels, Options};
use grid_tools::extra_content::{Content, Pack};
use grid_tools::source_vehicle::assists::Assists;

/// The hub's name: "PC" says nothing on a phone.
pub const TITLE: &str = if cfg!(target_os = "android") { "Settings" } else { "PC Settings" };

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Display,
    Graphics,
    Performance,
    Audio,
    Controls,
    Keys,
    System,
}

/// (category, label, help line). The labels are the port's own (no
/// language string exists for them; translations are row 432).
pub const CATEGORIES: [(Category, &str, &str); 7] = [
    (Category::Display, "Display", "Window, full screen, resolution, vsync, refresh rate and frame latency."),
    (Category::Graphics, "Graphics", "Anti-aliasing, detail, the picture's colours and effects, and the field of view."),
    (Category::Performance, "Performance", "The FPS counter, the frame rate limit and refresh pacing."),
    (Category::Audio, "Audio", "Volumes, speakers and headphones."),
    (Category::Controls, "Controls", "Driver aids, the input device, force feedback and dead zones."),
    (Category::Keys, "Buttons and keys", "Your own keys and buttons for driving, for each device."),
    (Category::System, "System", "Your packs and extra content, what the race shows, the units, your nationality, the game version, and reset to default."),
];

/// The hub's help line: a phone has no window and no anti-aliasing row.
fn category_help(row: usize, mobile: bool) -> &'static str {
    match CATEGORIES[row] {
        (Category::Display, ..) if mobile => "Resolution, upscaling, vsync, refresh rate and frame latency.",
        (Category::Graphics, ..) if mobile => "Detail, the picture's colours and effects, and the field of view.",
        (_, _, help) => help,
    }
}

/// The hub row of a category.
pub fn index(category: Category) -> usize {
    CATEGORIES.iter().position(|c| c.0 == category).unwrap_or(0)
}

/// Every value the pages set.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Values {
    pub video: Video,
    pub options: Options,
    pub aids: Assists,
    pub input: crate::input::Settings,
}

impl Values {
    /// What a fresh install has.
    pub fn defaults() -> Self {
        let s = crate::settings::Settings::default();
        Self {
            video: Video::from_settings(&s),
            options: Options::default(),
            aids: s.assists().unwrap_or_default(),
            input: Default::default(),
        }
    }
}

/// What the pages need to know besides the values.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Context {
    /// The race that these pages belong to has not started: driver aids
    /// still reach it.
    pub before_race: bool,
    /// The window's rows and the dynamic height's.
    pub rows: crate::render_scale::Rows,
    /// What the running race draws.
    pub picture: crate::picture::Running,
    /// It has force feedback.
    pub feedback: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    Video(VideoRow),
    Detail(Opt),
    Picture(crate::picture::Row),
    Option(Field),
    Aid(Aid),
    Input(crate::input_options::Row),
    /// A driving action's key or button on one kind of device.
    Bind(Class, Action),
    Version,
    File,
    /// A pack that this start found, by its place in the list; the first line
    /// also says that there is none.
    Pack(usize),
    /// Opens the folder for packs and mods.
    PacksFolder,
    ResetPage,
    ResetAll,
}

/// The packs that this start found ([`grid_tools::extra_content::report`]).
/// Phones do not take packs yet.
fn packs() -> Vec<Pack> {
    grid_tools::extra_content::report().unwrap_or_default().packs
}

/// What a choice of extra content changes.
fn content_help(content: Content) -> &'static str {
    match content {
        Content::Off => "The original game with nothing added. Packs in your folder are not used.",
        Content::Packs => "The original game, and the downloadable packs if you have them.",
        Content::All => {
            "Your packs, and what the original game holds but never offered: the Porsche 911 GT3 and more words from your engineer."
        }
    }
}

fn pack_now(at: usize) -> (String, String, String) {
    pack_line(at, grid_tools::extra_content::report().as_ref(), &crate::game_root::mods_report().archives)
}

/// What the page says of the packs: the line's name and value, and its help.
/// `report` is None when nobody looked for them.
fn pack_line(
    at: usize,
    report: Option<&grid_tools::extra_content::Report>,
    archives: &[String],
) -> (String, String, String) {
    const FOLDER: &str = "Choose \"Open the packs folder\", put the unpacked pack there and start DRIG again.";
    let Some(report) = report else {
        return ("Packs found".into(), "Not looked for".into(), "Extra content was set to the original game when DRIG was started.".into());
    };
    let Some(pack) = report.packs.get(at) else {
        let (value, help) = if let Some(file) = report.damaged.first() {
            ("Damaged".into(), format!("This file of a pack cannot be read: {file}. Unpack the pack again."))
        } else if let Some(archive) = archives.first() {
            ("Not unpacked".into(), format!("{archive} is still packed. Unpack it (right-click, Extract), then start DRIG again."))
        } else {
            ("None".into(), FOLDER.into())
        };
        return ("Packs found".into(), value, help);
    };
    let cars = match pack.cars {
        0 => None,
        1 => Some("1 car".into()),
        n => Some(format!("{n} cars")),
    };
    let mut parts: Vec<String> = cars.into_iter().chain(pack.tracks.iter().cloned()).collect();
    if !pack.left_out.is_empty() {
        parts.push(format!("{} damaged", pack.left_out.len()));
    }
    let value = match parts.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => parts.concat(),
    };
    let help = if pack.left_out.is_empty() {
        "In use. Its cars and tracks are in Race Day, its events in GRID World and its cars in the career's shop.".into()
    } else {
        format!("Files are missing or damaged, so these are left out: {}. Unpack the pack again.", pack.left_out.join(", "))
    };
    (pack.name.clone(), value, help)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry {
    Header(&'static str),
    Row(Setting),
}

/// Why a music row does nothing: the installation holds no songs for it.
fn without_music(field: Field, found: grid_tools::music::Installed) -> Option<&'static str> {
    let silent = match field {
        Field::Music => !found.menu && !found.race,
        Field::RaceMusic => !found.race,
        _ => false,
    };
    let why = if cfg!(target_os = "android") { "The phone version has no music yet." } else { "Your game folder has no music files." };
    silent.then_some(why)
}

/// Whether this device has more than one way to stretch the picture: GSR 2 on
/// a phone, MetalFX on a Mac. A PC's DLSS is on the Anti-aliasing line.
fn has_upscaling() -> bool {
    cfg!(target_os = "macos") || crate::mobile::enabled()
}

/// A category's page, in order.
pub fn entries(category: Category) -> Vec<Entry> {
    use Entry::{Header, Row};
    use Setting as S;
    use VideoRow as V;
    let video = |rows: &[VideoRow]| rows.iter().map(|r| Row(S::Video(*r))).collect::<Vec<_>>();
    let fields = |rows: &[(&str, Field)]| rows.iter().map(|r| Row(S::Option(r.1))).collect::<Vec<_>>();
    let mut page = match category {
        Category::Display => [
            vec![Header("Window")],
            video(&[V::DisplayMode, V::WindowSize]),
            vec![Header("Picture on the screen")],
            video(&[V::Dynamic, V::RenderHeight]),
            video(if has_upscaling() { &[V::Upscaler] } else { &[] }),
            video(&[V::PresentMode, V::Refresh, V::Latency]),
        ]
        .concat(),
        Category::Graphics => [
            vec![Header("Quality")],
            // Phones draw neither SMAA nor a native reconstruction.
            video(if crate::mobile::enabled() { &[V::Detail] } else { &[V::AntiAliasing, V::Detail] }),
            crate::graphics_options::rows(crate::mobile::enabled()).map(|opt| Row(S::Detail(opt))).collect(),
            vec![Header("Colours and effects")],
            crate::picture::ROWS.iter().map(|r| Row(S::Picture(r.0))).collect(),
            vec![Header("Field of view")],
            video(&[V::CockpitFov, V::BonnetFov, V::ChaseFov]),
        ]
        .concat(),
        Category::Performance => {
            let mut page = video(&[V::Fps, V::FpsLimit, V::Pacing]);
            if crate::mobile::enabled() {
                page.push(Row(S::Video(V::Heat)));
            }
            page
        }
        Category::Audio => [
            vec![Header("Volume")],
            fields(&crate::pause_menu::SOUND),
            vec![Header("Speech")],
            fields(&crate::pause_menu::VOICES),
            vec![Header("Race"), Row(S::Option(Field::RaceMusic)), Row(S::Option(Field::ExtraDamage))],
            vec![Header("Output"), Row(S::Option(Field::Speakers)), Row(S::Option(Field::Hrtf))],
        ]
        .concat(),
        Category::Controls => {
            let mut page = vec![Header("Driver aids")];
            page.extend(crate::front_end::AIDS.iter().map(|a| Row(S::Aid(a.0))));
            page.push(Header("Realism, beyond the original"));
            page.extend(fields(&crate::pause_menu::REALISM));
            for (section, name) in [
                ("device", "Input device"),
                ("phone", "Touch and tilt"),
                ("feedback", "Force feedback"),
                ("tunes", "Dead zones"),
            ] {
                let rows = crate::input_options::section(section);
                if !rows.is_empty() {
                    page.push(Header(name));
                    page.extend(rows.into_iter().map(|r| Row(S::Input(r))));
                }
            }
            page
        }
        Category::Keys => {
            let mut page = Vec::new();
            for class in bindings::CLASSES.into_iter().filter(|c| c.here()) {
                page.push(Header(class.names().0));
                page.extend(bindings::ACTIONS.iter().map(|a| Row(S::Bind(class, a.0))));
            }
            page
        }
        Category::System => [
            // First, so that a player with a pack sees at once what was found.
            vec![Header("Extra content")],
            fields(&crate::pause_menu::CONTENT),
            if cfg!(target_os = "android") {
                Vec::new()
            } else {
                (0..packs().len().max(1)).map(|i| Row(S::Pack(i))).chain([Row(S::PacksFolder)]).collect()
            },
            vec![Header("Shown in the race")],
            fields(&crate::pause_menu::SCREEN),
            fields(&crate::pause_menu::HUD),
            vec![Header("Player")],
            fields(&crate::pause_menu::PLAYER),
            vec![Header("This game"), Row(S::Version), Row(S::File)],
        ]
        .concat(),
    };
    page.push(Header("Default values"));
    page.push(Row(S::ResetPage));
    if category == Category::System {
        page.push(Row(S::ResetAll));
    }
    page
}

/// The next line the cursor can stand on.
pub fn step_row(page: &[Entry], from: usize, up: bool) -> usize {
    let n = page.len();
    let mut at = from;
    for _ in 0..n {
        at = if up { (at + n - 1) % n } else { (at + 1) % n };
        if matches!(page[at], Entry::Row(_)) {
            break;
        }
    }
    at
}

/// The first line the cursor can stand on.
pub fn first_row(page: &[Entry]) -> usize {
    page.iter().position(|e| matches!(e, Entry::Row(_))).unwrap_or(0)
}

/// Sets every setting of `page` in `to` to its value in `from`.
pub fn copy(page: &[Entry], from: &Values, to: &mut Values) {
    for entry in page {
        if let Entry::Row(setting) = entry {
            setting.copy(from, to);
        }
    }
}

/// Sets every setting of every page to its default.
pub fn reset_all(values: &mut Values) {
    let defaults = Values::defaults();
    for (category, ..) in CATEGORIES {
        copy(&entries(category), &defaults, values);
    }
}

impl Setting {
    fn copy(self, from: &Values, to: &mut Values) {
        match self {
            Setting::Video(row) => to.video.copy(row, &from.video),
            // The preset and its options are one choice.
            Setting::Detail(_) => to.video.copy(VideoRow::Detail, &from.video),
            Setting::Picture(row) => to.video.picture.copy(row, &from.video.picture),
            Setting::Option(field) => crate::pause_menu::copy(&mut to.options, field, &from.options),
            Setting::Aid(aid) => aid.copy(&from.aids, &mut to.aids),
            Setting::Input(row) => row.copy((&from.input, &from.options), (&mut to.input, &mut to.options)),
            Setting::Bind(class, action) => to.input.bindings.copy(class, action, &from.input.bindings),
            Setting::Version
            | Setting::File
            | Setting::Pack(_)
            | Setting::PacksFolder
            | Setting::ResetPage
            | Setting::ResetAll => {}
        }
    }

    /// Left or right (`up`) on the row.
    pub fn step(self, values: &mut Values, up: bool) {
        match self {
            Setting::Video(row) => values.video.change(row, up),
            Setting::Detail(opt) => values.video.step_option(opt, up),
            Setting::Picture(row) => values.video.picture.change(row, up),
            Setting::Option(field) => crate::pause_menu::change(&mut values.options, field, up),
            Setting::Aid(aid) => aid.step(&mut values.aids, up),
            Setting::Input(row) => row.step(&mut values.input, &mut values.options, up),
            Setting::Bind(..)
            | Setting::Version
            | Setting::File
            | Setting::Pack(_)
            | Setting::PacksFolder
            | Setting::ResetPage
            | Setting::ResetAll => {}
        }
    }

    /// The place on the row's slider, 0..1; `None` for a row without one.
    pub fn slider(self, values: &Values) -> Option<f32> {
        match self {
            Setting::Video(row) => values.video.slider(row),
            Setting::Option(field) => crate::pause_menu::slider(&values.options, field),
            Setting::Input(row) => row.slider(&values.input, &values.options),
            _ => None,
        }
    }

    /// Puts the slider at `at` (0..1), on its nearest step.
    pub fn slide(self, values: &mut Values, at: f32) {
        match self {
            Setting::Video(row) => values.video.slide(row, at),
            Setting::Option(field) => crate::pause_menu::slide(&mut values.options, field, at),
            Setting::Input(row) => row.slide(&mut values.input, &mut values.options, at),
            _ => {}
        }
    }

    /// Why the row does nothing now, if so.
    pub fn off(self, values: &Values) -> Option<&'static str> {
        const DEVICE: &str = "Not used on this device.";
        use crate::picture::Row as P;
        let phone = cfg!(target_os = "android");
        let grade_off = values.video.picture.track_grade == Some(false);
        match self {
            Setting::Video(VideoRow::DisplayMode | VideoRow::WindowSize) if phone => Some(DEVICE),
            Setting::Video(VideoRow::Refresh) if !phone => Some(DEVICE),
            Setting::Video(VideoRow::Heat) if crate::thermal::missing() => Some("Not available on this phone."),
            Setting::Video(VideoRow::RenderHeight) if values.video.dynamic => Some("Needs Dynamic resolution off."),
            Setting::Video(VideoRow::Upscaler)
                if values.video.height() == crate::render_scale::RenderHeight::Native =>
            {
                Some("Needs a render resolution below 100%.")
            }
            Setting::Video(VideoRow::WindowSize)
                if values.video.window == Some(crate::settings::WindowMode::Fullscreen) =>
            {
                Some("Full screen takes the display's size.")
            }
            Setting::Video(VideoRow::AntiAliasing) if values.video.graphics.knobs().anti_aliasing_off => {
                Some("Needs Multisampling on.")
            }
            Setting::Picture(P::Look) if crate::mobile::enabled() => Some("Phones always use Base."),
            Setting::Picture(P::LightShafts | P::Mist) if crate::mobile::enabled() => Some("Phones always use Base."),
            Setting::Picture(P::LightShafts | P::Mist) if values.video.picture.look == Some(crate::graphics::Preset::Baseline) => {
                Some("Needs the Enhanced look.")
            }
            Setting::Picture(P::ToneMap | P::Saturation) if !grade_off => Some("Needs the track colour grade off."),
            Setting::Picture(P::Tint) if grade_off => Some("Needs the track colour grade on."),
            Setting::Option(Field::Hrtf) if values.options.speakers == crate::voice_out::Speakers::Mono => {
                Some("Not with mono speakers.")
            }
            Setting::Option(Field::HeatDisplay) if !values.options.heat.any() => {
                Some("Needs realistic tyre temperature or brake fade on (Controls).")
            }
            Setting::Input(row) => row.off(&values.input),
            Setting::Option(field) => without_music(field, crate::music_sound::installed()),
            _ => None,
        }
    }

    pub fn applies(self, context: Context) -> Applies {
        match self {
            Setting::Video(VideoRow::Latency) => Applies::Restart,
            Setting::Picture(row) if context.picture.live(row) => Applies::Now,
            Setting::Video(VideoRow::AntiAliasing | VideoRow::Detail)
            | Setting::Detail(_)
            | Setting::Picture(_) => Applies::NextRace,
            Setting::Option(field) => crate::pause_menu::applies(field),
            Setting::Aid(_) if !context.before_race => Applies::NextRace,
            Setting::Input(row) if !row.live(context.feedback) => Applies::NextRace,
            _ => Applies::Now,
        }
    }

    fn label(self, labels: &Labels) -> String {
        let id = match self {
            Setting::Video(row) => crate::front_end::video_row(row).1,
            Setting::Detail(opt) => crate::graphics_options::spec(opt).title,
            Setting::Picture(row) => crate::picture::row(row).1,
            Setting::Option(field) => crate::pause_menu::label(field),
            Setting::Aid(aid) => aid.row().1,
            Setting::Input(row) => crate::input_options::row(row).1,
            Setting::Bind(_, action) => bindings::label(action).0,
            Setting::Version => "Version",
            Setting::File => "Settings file",
            Setting::Pack(at) => return pack_now(at).0,
            Setting::PacksFolder => "Open the packs folder",
            Setting::ResetPage => "Reset this page",
            Setting::ResetAll => "Reset all settings",
        };
        labels.get(id).to_owned()
    }

    fn value(self, values: &Values, context: Context, labels: &Labels) -> String {
        match self {
            // [`FrontEnd::page`] fills it in from the bindings in use.
            Setting::Bind(..) => String::new(),
            // The Overall Detail value is a language id.
            Setting::Video(row) => labels.get(&values.video.value(row, context.rows)).to_owned(),
            Setting::Detail(opt) => labels.get(values.video.option_label(opt)).to_owned(),
            Setting::Picture(row) => values.video.picture.value(row),
            Setting::Option(field) => crate::pause_menu::value(&values.options, field, labels),
            Setting::Aid(aid) => aid.value(&values.aids, labels),
            Setting::Input(row) => labels.get(&row.value(&values.input, &values.options)).to_owned(),
            Setting::Version => env!("CARGO_PKG_VERSION").into(),
            Setting::File => "settings.ini".into(),
            Setting::Pack(at) => pack_now(at).1,
            Setting::PacksFolder | Setting::ResetPage | Setting::ResetAll => String::new(),
        }
    }

    fn help(self, labels: &Labels) -> String {
        match self {
            Setting::Video(row) => crate::front_end::video_row(row).2.into(),
            Setting::Detail(opt) => crate::graphics_options::help(opt, crate::mobile::enabled()).into(),
            Setting::Picture(row) => crate::picture::row(row).2.into(),
            Setting::Option(field) => crate::pause_menu::help(field).into(),
            Setting::Aid(aid) => match aid.row().2 {
                "" => String::new(),
                id => labels.get(id).to_owned(),
            },
            Setting::Input(row) => crate::input_options::row(row).2.into(),
            Setting::Bind(..) => "Choose the row, then press the new key or button. It leaves the action it was on; menus keep their own keys.".into(),
            Setting::Version => "The DRIG version you are running.".into(),
            Setting::File => format!(
                "Every setting is kept in this file: {}",
                crate::settings::data_dir().join("settings.ini").display()
            ),
            Setting::Pack(at) => pack_now(at).2,
            Setting::PacksFolder => match crate::settings::mods_dir() {
                Some(dir) => format!("Put an unpacked pack or mod here, then start DRIG again. The folder: {}", dir.display()),
                None => "Mods are off in settings.ini.".into(),
            },
            Setting::ResetPage => "Sets everything on this page to its default value.".into(),
            Setting::ResetAll => {
                "Sets everything in all the categories to its default value. Careers and records stay.".into()
            }
        }
    }

    fn line(self, values: &Values, context: Context, labels: &Labels, selected: bool) -> Line {
        let kind = match self {
            Setting::PacksFolder | Setting::ResetPage | Setting::ResetAll | Setting::Bind(..) => Kind::Button,
            Setting::Input(crate::input_options::Row::Layout) => Kind::Button,
            Setting::Version | Setting::File | Setting::Pack(_) => Kind::Info,
            _ => self.slider(values).map_or(Kind::Choice, Kind::Slider),
        };
        Line {
            label: self.label(labels),
            value: self.value(values, context, labels),
            marks: Vec::new(),
            applies: self.applies(context),
            kind,
            enabled: self.off(values).is_none(),
            selected,
            selectable: true,
        }
    }
}

/// The hub's page with the cursor on `row`.
pub fn hub(row: usize, labels: &Labels) -> Page {
    Page {
        title: TITLE.into(),
        help: category_help(row, crate::mobile::enabled()).into(),
        lines: CATEGORIES
            .iter()
            .enumerate()
            .map(|(i, (_, name, _))| Line {
                label: (*name).into(),
                value: String::new(),
                marks: Vec::new(),
                applies: Applies::Now,
                kind: Kind::Button,
                enabled: true,
                selected: i == row,
                selectable: true,
            })
            .collect(),
        prompts: vec![
            Prompt::new(Key::Select, labels.get("default_buttontext_select")),
            Prompt::new(Key::Back, labels.get("default_buttontext_back")),
        ],
        wide: true,
        metal: true,
        ..Default::default()
    }
}

/// A category's page with the cursor on line `row`.
pub fn page(category: Category, row: usize, values: &Values, context: Context, labels: &Labels) -> Page {
    let entries = entries(category);
    let help = match entries.get(row) {
        Some(Entry::Row(setting)) => {
            let parts = [
                setting.off(values).unwrap_or_default().to_owned(),
                match setting {
                    Setting::Option(Field::ExtraContent) => content_help(values.options.extra_content).to_owned(),
                    _ => setting.help(labels),
                },
            ];
            parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" ")
        }
        _ => String::new(),
    };
    Page {
        title: CATEGORIES[index(category)].1.into(),
        help,
        lines: entries
            .iter()
            .enumerate()
            .map(|(i, entry)| match entry {
                Entry::Header(name) => Line::header(name),
                Entry::Row(setting) => setting.line(values, context, labels, i == row),
            })
            .collect(),
        prompts: vec![
            // A row that opens something is chosen, the others are changed.
            match entries.get(row) {
                Some(Entry::Row(setting)) if setting.line(values, context, labels, true).kind == Kind::Button => {
                    Prompt::new(Key::Select, labels.get("default_buttontext_select"))
                }
                _ => Prompt::new(Key::Change, "Change"),
            },
            Prompt::new(Key::Back, labels.get("default_buttontext_back")),
            Prompt::new(Key::Button3, labels.get("default_buttontext_undo")),
            Prompt::new(Key::Button4, "Reset"),
        ],
        wide: true,
        ..Default::default()
    }
}

/// The rows that changed from `before` to `now` and that the race started
/// with `running` does not follow, though they do something here.
pub fn waiting(before: &Values, running: &Values, now: &Values, context: Context) -> Vec<Setting> {
    let labels = Labels::default();
    let rows = CATEGORIES.iter().flat_map(|c| entries(c.0));
    rows.filter_map(|entry| match entry {
        Entry::Row(setting) => Some(setting),
        Entry::Header(_) => None,
    })
    .filter(|setting| {
        let value = |values: &Values| setting.value(values, context, &labels);
        setting.applies(context) != Applies::Now
            && setting.off(now).is_none()
            && ![value(before), value(running)].contains(&value(now))
    })
    .collect()
}

/// What the player reads about them on leaving the settings.
pub fn told(waiting: &[Setting], context: Context, labels: &Labels) -> Page {
    let sentences = Applies::LATER.into_iter().filter_map(|applies| {
        let rows = waiting.iter().filter(|s| s.applies(context) == applies);
        applies.told(&rows.map(|s| s.label(labels)).collect::<Vec<_>>())
    });
    Page::message(TITLE.into(), sentences.collect::<Vec<_>>().join(" "), labels)
}

/// The question before a reset (the original's button4 asks first); `answer`
/// 1 is Yes.
pub fn reset_question(category: Option<Category>, answer: usize, labels: &Labels) -> Page {
    let what = category.map_or("Reset all settings", |c| CATEGORIES[index(c)].1);
    let question = match category {
        Some(_) => "Set everything on this page to its default value?",
        None => "Set everything in all the categories to its default value?",
    };
    Page::yes_no(what.into(), question.into(), answer, labels)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows() -> impl Iterator<Item = Setting> {
        CATEGORIES.iter().flat_map(|c| entries(c.0)).filter_map(|e| match e {
            Entry::Row(setting) => Some(setting),
            Entry::Header(_) => None,
        })
    }

    #[test]
    fn seven_categories_in_the_guidance_order() {
        let labels: Vec<_> = CATEGORIES.iter().map(|c| c.1).collect();
        assert_eq!(
            labels,
            ["Display", "Graphics", "Performance", "Audio", "Controls", "Buttons and keys", "System"]
        );
        for (category, ..) in CATEGORIES {
            assert!(!entries(category).is_empty(), "{category:?}");
        }
        assert_eq!((index(Category::Display), index(Category::System)), (0, 6));
        let names = ["Window", "Anti-aliasing"];
        for (row, name) in names.into_iter().enumerate() {
            assert!(category_help(row, false).contains(name) && !category_help(row, true).contains(name));
        }
    }

    /// Every option of the old Video, Picture, Advanced, Sound, Screen and
    /// Driver Assists screens is on exactly one page.
    #[test]
    fn every_option_is_on_one_page() {
        let all: Vec<Setting> = rows().filter(|r| *r != Setting::ResetPage).collect();
        for (i, row) in all.iter().enumerate() {
            assert!(!all[..i].contains(row), "{row:?} twice");
        }
        // A phone has no anti-aliasing to choose.
        let phone = crate::mobile::enabled();
        for (row, ..) in crate::front_end::VIDEO_ROWS {
            if row == VideoRow::Upscaler && !has_upscaling() {
                continue;
            }
            let here = match row {
                VideoRow::Heat => phone,
                VideoRow::AntiAliasing => !phone,
                _ => true,
            };
            assert_eq!(all.contains(&Setting::Video(row)), here, "{row:?}");
        }
        for spec in &crate::graphics_options::SPECS {
            assert_eq!(all.contains(&Setting::Detail(spec.opt)), !(phone && spec.opt == Opt::Multisampling), "{:?}", spec.opt);
        }
        for (row, ..) in crate::picture::ROWS {
            assert!(all.contains(&Setting::Picture(row)), "{row:?}");
        }
        for (_, field) in crate::pause_menu::SOUND.iter().chain(&crate::pause_menu::SCREEN).chain(&crate::pause_menu::VOICES) {
            assert!(all.contains(&Setting::Option(*field)), "{field:?}");
        }
        for (aid, ..) in crate::front_end::AIDS {
            assert!(all.contains(&Setting::Aid(aid)), "{aid:?}");
        }
        use crate::input_options::Row as I;
        for (row, ..) in crate::input_options::ROWS {
            let phone = matches!(
                row,
                I::Touch
                    | I::Steering
                    | I::Sensitivity
                    | I::DeadZone
                    | I::Mirrored
                    | I::Layout
                    | I::TiltAngle
                    | I::TiltNeutral
                    | I::TiltSmoothing
            );
            let here = crate::mobile::enabled() || !phone;
            assert_eq!(all.contains(&Setting::Input(row)), here, "{row:?}");
        }
    }

    /// Row 429: each setting that can change goes back to its default by the
    /// page's reset and by the reset of everything, and no other changes.
    #[test]
    fn a_changed_setting_resets_alone_and_with_all() {
        let defaults = Values::defaults();
        for (category, ..) in CATEGORIES {
            let page = entries(category);
            for entry in &page {
                let Entry::Row(setting) = entry else { continue };
                let mut changed = defaults;
                setting.step(&mut changed, false);
                if changed == defaults {
                    setting.step(&mut changed, true);
                }
                let fixed = matches!(
                    setting,
                    Setting::Bind(..)
                        | Setting::Version
                        | Setting::File
                        | Setting::Pack(_)
                        | Setting::PacksFolder
                        | Setting::ResetPage
                        | Setting::ResetAll
                        | Setting::Input(crate::input_options::Row::Layout)
                ) || (cfg!(target_os = "android")
                    && matches!(setting, Setting::Video(VideoRow::DisplayMode | VideoRow::WindowSize)));
                assert_eq!(changed == defaults, fixed, "{setting:?}");
                let mut all = changed;
                reset_all(&mut all);
                assert_eq!(all, defaults, "{setting:?} with all");
                // Another page's reset leaves it.
                for (other, ..) in CATEGORIES.iter().filter(|c| c.0 != category) {
                    let mut values = changed;
                    copy(&entries(*other), &defaults, &mut values);
                    assert_eq!(values, changed, "{setting:?} by {other:?}");
                }
                copy(&page, &defaults, &mut changed);
                assert_eq!(changed, defaults, "{setting:?}");
            }
        }
    }

    /// Every row with every value it can have, measured with the original's
    /// own letters: one row of letters, inside its bar. A page is as high as
    /// the window allows and 800/720 of that wide, so it is the same on every
    /// screen that is at least that wide.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT purchased source"]
    fn no_value_leaves_its_row() {
        use crate::menu_panel::{bar, fit, needs};
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let labels = Labels::load(&root);
        let bytes = grid_formats::game_fs::read(root.join("frontend/fonts/swiss_black1.PSSG")).unwrap();
        let font = grid_formats::osd::read_font(&grid_formats::pssg::read_tree(&bytes).unwrap()).unwrap();
        let text = |t: &str, size: f32| -> f32 {
            // A text with a letter that the face lacks is drawn in Bevy's font.
            let advance = |c: char| font.glyphs.iter().find(|g| g.code == u32::from(c)).map(|g| g.advance);
            let own: Option<f32> = t.chars().map(|c| if c == ' ' { advance(c).or(Some(0.3)) } else { advance(c) }).sum();
            own.unwrap_or(t.chars().count() as f32 * 0.6) * size
        };
        let contexts = [Context::default(), Context { rows: crate::render_scale::Rows { window: Some(1440), dynamic: Some(1440) }, feedback: true, ..Context::default() }];
        let (mut seen, mut least, mut tight) = (std::collections::BTreeSet::new(), 20f32, 0f32);
        // The spoken names are other lists in each language.
        let voices = |r: Setting| {
            let of = grid_tools::voices::Voices::ALL.map(Some);
            if r == Setting::Option(Field::AudioName) { of.to_vec() } else { vec![None] }
        };
        for (row, context, voices) in rows().flat_map(|r| contexts.map(|c| (r, c))).flat_map(|(r, c)| voices(r).into_iter().map(move |v| (r, c, v))) {
            for up in [false, true] {
                let mut values = Values::defaults();
                values.options.voices = voices;
                for _ in 0..if voices.is_some() { 100 } else { 60 } {
                    let line = row.line(&values, context, &labels, true);
                    let size = fit(&line, 20.);
                    let width = needs(&line, size, text);
                    if seen.insert((line.label.clone(), line.value.clone(), line.applies.mark())) {
                        (least, tight) = (least.min(size), tight.max(width));
                        if size < 20. || width > 0.95 * bar() {
                            println!("{width:.0} at {size}: {}{} | {}", line.label, line.applies.mark(), line.value);
                        }
                    }
                    assert!(width <= bar(), "{width} at {size}: {line:?}");
                    row.step(&mut values, up);
                }
            }
        }
        println!("{} rows with values, letters of at least {least}, at most {tight:.0} of {}", seen.len(), bar());
        assert!(seen.len() > 200 && least >= 14., "{} {least}", seen.len());
        // 5:4, 16:9 and a phone.
        assert!([5. / 4., 16. / 9., 20. / 9.].iter().all(|aspect| bar() <= 720. * aspect));
    }

    /// Row 427: a slider steps to its ends without wrapping, and any place
    /// under the pointer is one of its steps.
    #[test]
    fn sliders_stop_at_their_ends_and_take_the_pointer() {
        // A dead zone ends below its saturation, not at the slider's end.
        let pair = |r: &Setting| matches!(r, Setting::Input(crate::input_options::Row::Tune(..)));
        let sliders: Vec<Setting> =
            rows().filter(|r| r.slider(&Values::defaults()).is_some() && !pair(r)).collect();
        assert!(sliders.len() >= 9, "volumes, fields of view and feedback strengths: {sliders:?}");
        for row in sliders {
            let mut values = Values::defaults();
            let mut places = vec![];
            for _ in 0..60 {
                row.step(&mut values, false);
            }
            assert_eq!(row.slider(&values), Some(0.), "{row:?}");
            loop {
                let at = row.slider(&values).unwrap();
                if places.last() == Some(&at) {
                    break;
                }
                places.push(at);
                row.step(&mut values, true);
            }
            assert_eq!(places.last(), Some(&1.), "{row:?}");
            for at in [0., 0.13, 0.5, 0.77, 1.] {
                row.slide(&mut values, at);
                let got = row.slider(&values).unwrap();
                assert!(places.contains(&got), "{row:?} {at} -> {got}");
                assert!((got - at).abs() <= 0.5 / (places.len() - 1) as f32 + 1e-5, "{row:?} {at} -> {got}");
            }
        }
    }

    #[test]
    fn the_music_rows_say_when_there_is_no_music() {
        use grid_tools::music::Installed;
        let off = |field, menu, race| without_music(field, Installed { menu, race }).is_some();
        assert!(off(Field::RaceMusic, true, false) && off(Field::Music, false, false));
        assert!(!off(Field::RaceMusic, false, true) && !off(Field::Music, true, false) && !off(Field::Music, false, true));
        assert!(!off(Field::Speech, false, false));
    }

    #[test]
    fn rows_grey_by_platform_and_by_other_settings() {
        use crate::picture::Row as P;
        let phone = cfg!(target_os = "android");
        let mut values = Values::defaults();
        let off = |values: &Values, setting: Setting| setting.off(values).is_some();
        assert_eq!(off(&values, Setting::Video(VideoRow::DisplayMode)), phone);
        assert_eq!(off(&values, Setting::Video(VideoRow::Refresh)), !phone);
        // The render resolution counts only without the dynamic one, and the
        // ways to stretch the picture only when there is something to stretch.
        let [resolution, upscaling] = [VideoRow::RenderHeight, VideoRow::Upscaler].map(Setting::Video);
        values.video.dynamic = true;
        assert!(off(&values, resolution) && !off(&values, upscaling));
        values.video.dynamic = false;
        values.video.render_height = crate::render_scale::RenderHeight::Native;
        assert!(!off(&values, resolution) && off(&values, upscaling));
        values.video.render_height = crate::render_scale::RenderHeight::Share(75);
        assert!(!off(&values, resolution) && !off(&values, upscaling));
        assert_eq!(rows().any(|r| r == upscaling), cfg!(target_os = "macos") || crate::mobile::enabled());
        assert!(off(&values, Setting::Picture(P::ToneMap)));
        assert!(!off(&values, Setting::Picture(P::Tint)));
        for row in [P::LightShafts, P::Mist] {
            assert_eq!(off(&values, Setting::Picture(row)), crate::mobile::enabled());
        }
        values.video.picture.look = Some(crate::graphics::Preset::Baseline);
        assert!(off(&values, Setting::Picture(P::LightShafts)) && off(&values, Setting::Picture(P::Mist)));
        values.video.picture.track_grade = Some(false);
        assert!(!off(&values, Setting::Picture(P::ToneMap)));
        assert!(off(&values, Setting::Picture(P::Tint)));
        values.video.window = Some(crate::settings::WindowMode::Fullscreen);
        assert!(off(&values, Setting::Video(VideoRow::WindowSize)));
        values.options.speakers = crate::voice_out::Speakers::Mono;
        assert!(off(&values, Setting::Option(Field::Hrtf)));
    }

    /// Row 430's marker: rows that wait have the same mark after the name, and
    /// the page's footnote, not the help, says what it means.
    #[test]
    fn rows_that_wait_are_marked_alike() {
        let labels = Labels::default();
        let values = Values::defaults();
        let context = Context::default();
        let graphics = entries(Category::Graphics);
        let at = graphics.iter().position(|e| *e == Entry::Row(Setting::Video(VideoRow::Detail))).unwrap();
        let shown = page(Category::Graphics, at, &values, context, &labels);
        assert_eq!(shown.lines[at].applies, Applies::NextRace);
        assert_eq!(shown.footnote(), "* Applies from the next race");
        let notes: Vec<_> = CATEGORIES.iter().map(|c| page(c.0, 1, &values, context, &labels).footnote()).collect();
        assert_eq!(notes[0], "** Applies when the game is started again");
        assert_eq!((notes[2].as_str(), notes[3].as_str(), notes[5].as_str(), notes[6].as_str()), ("", shown.footnote().as_str(), "", notes[0].as_str()));
        assert_eq!(hub(0, &labels).footnote(), "");
        let aid = Setting::Aid(Aid::Traction);
        assert_eq!(aid.applies(context), Applies::NextRace);
        assert_eq!(aid.applies(Context { before_race: true, ..context }), Applies::Now);
        for row in rows() {
            let help = row.help(&labels);
            assert!(!help.contains("Applies"), "{row:?} says it twice: {help}");
        }
    }

    #[test]
    fn the_page_says_in_words_what_was_found_of_the_packs() {
        use grid_tools::extra_content::Report;
        let pack = |name: &str, cars, tracks: &[&str], left_out: &[&str]| Pack {
            name: name.into(),
            cars,
            tracks: tracks.iter().map(|t| (*t).into()).collect(),
            left_out: left_out.iter().map(|t| (*t).into()).collect(),
        };
        let report = Report {
            packs: vec![pack("8 Ball Pack", 8, &[], &[]), pack("Prestige Pack", 9, &["Bathurst"], &["cars/lgt"]), pack("X", 1, &[], &[]), pack("Y", 0, &[], &["cars/abc"])],
            damaged: Vec::new(),
        };
        let line = |at| pack_line(at, Some(&report), &[]);
        assert_eq!((line(0).0.as_str(), line(0).1.as_str()), ("8 Ball Pack", "8 cars"));
        assert_eq!(line(1).1, "9 cars, Bathurst and 1 damaged");
        assert!(line(1).2.contains("cars/lgt"));
        assert_eq!((line(2).1.as_str(), line(3).1.as_str()), ("1 car", "1 damaged"));
        // Each choice says what it changes, on the page.
        let at = entries(Category::System).iter().position(|e| *e == Entry::Row(Setting::Option(Field::ExtraContent))).unwrap();
        let mut values = Values::defaults();
        let mut helps = std::collections::BTreeSet::new();
        for _ in Content::ALL {
            helps.insert(page(Category::System, at, &values, Context::default(), &Labels::default()).help);
            Setting::Option(Field::ExtraContent).step(&mut values, true);
        }
        assert_eq!((helps.len(), values), (3, Values::defaults()), "{helps:?}");
        // None found: why, as far as DRIG can tell.
        let none = Report::default();
        assert_eq!(pack_line(0, None, &[]).1, "Not looked for");
        assert_eq!(pack_line(0, Some(&none), &[]).1, "None");
        assert_eq!(pack_line(0, Some(&none), &["Pack.rar".into()]).1, "Not unpacked");
        let damaged = Report { damaged: vec!["database/dlc-database-a1.bin".into()], ..none };
        assert_eq!(pack_line(0, Some(&damaged), &[]).1, "Damaged");
    }

    #[test]
    fn the_cursor_skips_headers_and_wraps() {
        let page = entries(Category::Audio);
        assert_eq!(first_row(&page), 1);
        assert_eq!(step_row(&page, 3, false), 5, "over Speech");
        assert_eq!(step_row(&page, 5, true), 3);
        assert_eq!(step_row(&page, 1, true), page.len() - 1);
        assert_eq!(step_row(&page, page.len() - 1, false), 1);
    }
}
