//! Sponsors and Team Branding in the garage (`sponsor_designer`,
//! `livery_designer` of `system/states.bin`; docs/CAREER_SCREEN.md): their
//! menus, the ring of pills and the free view about the car. Devices without
//! the garage keep the text pages of the same `Page`s.
use super::*;
use crate::garage_menu::designer::{self, Content, Pressed, Ring, View};
use crate::input::Action as Held;
use grid_tools::career::state::SPONSOR_SLOTS;
use grid_tools::hud_audio::Cue;

/// The offers listed at once (`main.menu.available.0` to `3`) [D].
const LISTED: usize = 4;
/// `autoscroll` of the rings: pills a second at first and at most, and when
/// each is reached [D].
const PILLS: Pace = Pace { speed: [3., 25.], after: [0.1, 3.] };
const COLOURS: Pace = Pace { speed: [4., 150.], after: [0.1, 3.] };
const SLOTS: Pace = Pace { speed: [4., 30.], after: [0.2, 3.] };
/// `rotationcontrols` and `pitchcontrols`: acceleration and deceleration, and
/// the pitch's ends [D].
const ROTATION: [f32; 2] = [1.5, 2.];
const PITCH: [f32; 2] = [2., 3.];
const PITCH_ENDS: [f32; 2] = [-0.05, 0.4];
/// Radians a second at full speed: `scale` 0.1 each `timestep` 0.05 s [I].
const FASTEST: f32 = 0.1 / 0.05;
/// How fast the free view's end takes the car back, a second (AUTHORED).
const HOME: f32 = 8.;

/// How a held key runs through a ring.
#[derive(Clone, Copy)]
struct Pace {
    speed: [f32; 2],
    after: [f32; 2],
}

/// The key that is held on a ring.
#[derive(Clone, Copy, Debug, Default)]
struct Run {
    way: i32,
    held: f32,
    owed: f32,
}

impl Run {
    /// How many pills to go on, and whether the key has just gone down.
    fn step(&mut self, way: i32, pace: Pace, dt: f32) -> (i32, bool) {
        if way != self.way {
            *self = Run { way, ..Run::default() };
            return (way, way != 0);
        }
        self.held += dt;
        let [first, full] = pace.after;
        if way == 0 || self.held < first {
            return (0, false);
        }
        let share = ((self.held - first) / (full - first)).min(1.);
        self.owed += (pace.speed[0] + (pace.speed[1] - pace.speed[0]) * share) * dt;
        let whole = self.owed.floor();
        self.owed -= whole;
        (way * whole as i32, false)
    }
}

/// Where Team Branding is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Place {
    #[default]
    Main,
    Colours,
    Ring(LiveryPart),
}

impl Place {
    /// The menu a ring was opened from.
    fn before(self) -> Option<Place> {
        match self {
            Place::Main => None,
            Place::Ring(LiveryPart::Colour(_)) => Some(Place::Colours),
            Place::Colours | Place::Ring(_) => Some(Place::Main),
        }
    }
}

/// What the two pages keep while one of them is open.
#[derive(Clone, Debug, Default)]
pub(super) struct Bench {
    place: Place,
    /// The chosen item of the menu and of the colours' menu.
    item: [usize; 2],
    /// The livery the page opened with.
    before: Option<TeamLivery>,
    /// The two lines over the title take turns, one leaving while the other
    /// comes; true while the second is in.
    subtitles: ([String; 2], bool),
    /// Of the offers' list.
    top: usize,
    /// The slot in front while two are swapped.
    at: usize,
    /// How often the box has turned over.
    pub(super) flips: u32,
    free: bool,
    turn: [f32; 2],
    speed: [f32; 2],
    run: Run,
}

/// What is held down.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Hold {
    /// Left or right.
    way: i32,
    /// The free view's turn and pitch.
    stick: Vec2,
}

impl Hold {
    pub(super) fn read(actions: &crate::input::Actions) -> Self {
        let on = |action| f32::from(u8::from(actions.down(action)));
        let keys = Vec2::new(on(Held::MenuRight) - on(Held::MenuLeft), on(Held::MenuUp) - on(Held::MenuDown));
        Hold { way: keys.x as i32, stick: (keys + Vec2::from(actions.fe_view_tweak())).clamp(Vec2::NEG_ONE, Vec2::ONE) }
    }
}

/// `value` on its way to `to`: `rate` holds what it gains and loses a second.
fn towards(value: f32, to: f32, [gain, lose]: [f32; 2], dt: f32) -> f32 {
    let step = if to == 0. { lose } else { gain } * dt;
    value + (to - value).clamp(-step, step)
}

impl Bench {
    /// Turns the free view, or takes the car back.
    fn look(&mut self, stick: Vec2, dt: f32) {
        if self.free {
            self.speed = [towards(self.speed[0], stick.x, ROTATION, dt), towards(self.speed[1], stick.y, PITCH, dt)];
            self.turn[0] += self.speed[0] * FASTEST * dt;
            self.turn[1] = (self.turn[1] + self.speed[1] * FASTEST * dt).clamp(PITCH_ENDS[0], PITCH_ENDS[1]);
            return;
        }
        self.speed = [0.; 2];
        // The shorter way round.
        self.turn[0] -= (self.turn[0] / std::f32::consts::TAU).round() * std::f32::consts::TAU;
        for angle in &mut self.turn {
            *angle *= (-HOME * dt).exp();
            if angle.abs() < 0.0005 {
                *angle = 0.;
            }
        }
    }

    fn subtitle(&mut self, text: String) {
        let (texts, second) = &mut self.subtitles;
        if texts[usize::from(*second)] != text {
            *second = !*second;
            texts[usize::from(*second)] = text;
        }
    }
}

/// Goes `by` places on in a list; the same place at its ends.
fn along(at: usize, by: i32, places: usize) -> usize {
    (at as i64 + i64::from(by)).min(places as i64 - 1).max(0) as usize
}

const MENU: &str = "main/liv_titles/4_button";
const COLOUR_MENU: &str = "main/liv_titles/4_c_button";
const BOX: &str = "main/menu/current";

impl Page {
    /// One of the two designers' pages, or a question over them.
    pub(super) fn designer(&self) -> bool {
        matches!(
            self,
            Page::Livery(_) | Page::LiveryUndo(_) | Page::Sponsors | Page::SponsorSlot(_) | Page::SponsorSwap(_)
                | Page::SponsorClear(_) | Page::SponsorNone(_)
        )
    }
}

impl Screen {
    /// Whether the garage shows the page itself.
    pub(super) fn designing(&self) -> bool {
        self.designers && self.page.designer()
    }

    /// The bench is cleared behind a page that has closed.
    pub(super) fn tidy_bench(&mut self) {
        if !self.page.designer() {
            self.bench = Bench::default();
        } else if let (Page::Livery(l), None) = (&self.page, &self.bench.before) {
            self.bench.before = Some(*l);
        }
    }

    pub(super) fn undone_livery(&self, l: TeamLivery) -> TeamLivery {
        self.bench.before.unwrap_or(l)
    }

    /// The free view's turn, for the garage's camera.
    pub(super) fn orbit(&self) -> Option<(&'static str, [f32; 2])> {
        self.designing().then(|| (self.glyph(), self.bench.turn))
    }

    fn glyph(&self) -> &'static str {
        if matches!(self.page, Page::Livery(_) | Page::LiveryUndo(_)) { designer::BRANDING } else { designer::SPONSORS }
    }

    /// The slot in front of the ring.
    fn front_slot(&self) -> usize {
        match self.page {
            Page::SponsorSlot(slot) | Page::SponsorClear(slot) | Page::SponsorNone(slot) => slot,
            Page::SponsorSwap(_) => self.bench.at,
            _ => self.cursor.min(SPONSOR_SLOTS - 1),
        }
    }

    /// One frame of a designer's input; what it leads to outside the bench.
    pub(super) fn design(&mut self, nav: &Nav, hold: Hold, pressed: Option<Pressed>, dt: f32) -> Option<Action> {
        self.bench.look(hold.stick, dt);
        let back = nav.back || nav.pause;
        if self.bench.free {
            if back || nav.button6 {
                self.bench.free = false;
                self.sounds.push(Cue::Back);
            }
            return None;
        }
        if nav.button6 {
            self.bench.free = true;
            self.bench.run = Run::default();
            self.sounds.push(Cue::Select);
            return None;
        }
        // A finger on a hint's arrow holds nothing.
        let way = if hold.way != 0 { hold.way } else { i32::from(nav.right) - i32::from(nav.left) };
        match self.page.clone() {
            Page::Livery(l) => self.design_livery(l, nav, way, pressed, dt),
            Page::Sponsors => {
                let at = self.cursor.min(SPONSOR_SLOTS - 1);
                let (to, again) = self.ring(at, SPONSOR_SLOTS, way, pressed, SLOTS, dt);
                self.cursor = to;
                let filled = self.career.slot_sponsor(to).is_some();
                if back {
                    return self.parent().map(Action::Go);
                }
                if nav.button3 && filled {
                    return Some(Action::Go(Page::SponsorClear(to)));
                }
                if nav.button4 && filled {
                    self.bench.at = to;
                    return Some(Action::Go(Page::SponsorSwap(to)));
                }
                if nav.select || again || pressed == Some(Pressed::Choice(0)) {
                    self.bench.top = 0;
                    let none = self.career.available_sponsors(&self.cat).is_empty();
                    return Some(Action::Go(if none { Page::SponsorNone(to) } else { Page::SponsorSlot(to) }));
                }
                None
            }
            Page::SponsorSwap(from) => {
                let (to, again) = self.ring(self.bench.at, SPONSOR_SLOTS, way, pressed, SLOTS, dt);
                self.bench.at = to;
                if back {
                    return Some(Action::Go(Page::Sponsors));
                }
                (nav.select || again).then_some(Action::SwapSponsors(from, to))
            }
            Page::SponsorSlot(slot) => {
                let offers = self.career.available_sponsors(&self.cat);
                let was = self.cursor;
                let by = i32::from(nav.down) - i32::from(nav.up);
                self.cursor = along(self.cursor, by, offers.len());
                let mut select = nav.select;
                if let Some(Pressed::Choice(row)) = pressed {
                    let to = along(self.bench.top + row, 0, offers.len());
                    select |= to == self.cursor;
                    self.cursor = to;
                }
                self.bench.top = self.bench.top.clamp((self.cursor + 1).saturating_sub(LISTED), self.cursor);
                if back || select {
                    // What the list has shown is no longer new.
                    self.career.sponsors_seen.extend(offers.iter().take(self.bench.top + LISTED));
                }
                if back {
                    if let Err(error) = self.save() {
                        warn!("career: {error}");
                    }
                    return Some(Action::Go(Page::Sponsors));
                }
                if select {
                    return offers.get(self.cursor).map(|&offer| Action::PlaceSponsor(slot, offer));
                }
                if self.cursor != was {
                    self.sounds.push(Cue::UdlrMove);
                }
                None
            }
            _ => None,
        }
    }

    /// Turns a ring; true when the pill in front was pressed.
    fn ring(&mut self, at: usize, pills: usize, way: i32, pressed: Option<Pressed>, pace: Pace, dt: f32) -> (usize, bool) {
        let (steps, fresh) = self.bench.run.step(way, pace, dt);
        let mut to = along(at, steps, pills);
        if let Some(Pressed::Pill(pill)) = pressed {
            if pill == at {
                return (at, true);
            }
            to = along(pill, 0, pills);
        }
        if to != at {
            self.sounds.push(Cue::ItemDiscrete);
        } else if fresh {
            self.sounds.push(Cue::DeadEnd);
        }
        (to, false)
    }

    fn design_livery(&mut self, mut l: TeamLivery, nav: &Nav, way: i32, pressed: Option<Pressed>, dt: f32) -> Option<Action> {
        if nav.button3 {
            return Some(Action::Go(Page::LiveryUndo(l)));
        }
        if nav.button4 {
            return Some(Action::RandomiseLivery);
        }
        let place = self.bench.place;
        if nav.back || nav.pause {
            // The way out keeps the livery (`l_d_exit`) [D].
            let Some(before) = place.before() else { return Some(Action::PaintTeam(l)) };
            self.open_place(before);
            self.sounds.push(Cue::Back);
            return None;
        }
        if let Place::Ring(part) = place {
            let view = carousel_view(&l, part, &self.cat.livery_choices);
            let pace = if matches!(part, LiveryPart::Colour(_)) { COLOURS } else { PILLS };
            let (to, _) = self.ring(view.index, view.pills.len(), way, pressed, pace, dt);
            if to != view.index {
                step_livery(&mut l, part, to as i32 - view.index as i32, &self.cat.livery_choices);
                self.page = Page::Livery(l);
            }
            return None;
        }
        let menu = usize::from(place == Place::Colours);
        let was = self.bench.item[menu];
        let by = usize::from(nav.down) + 2 * usize::from(nav.up);
        let mut item = (was + by) % 3;
        let mut select = nav.select;
        if let Some(Pressed::Choice(at)) = pressed {
            select |= at == item;
            item = at.min(2);
        }
        self.bench.item[menu] = item;
        if select {
            let next = match (place, item) {
                (Place::Colours, item) => Place::Ring(LiveryPart::Colour(item)),
                (_, 0) => Place::Ring(LiveryPart::Pattern),
                (_, 1) => Place::Colours,
                _ => Place::Ring(LiveryPart::Number),
            };
            self.open_place(next);
            self.sounds.push(Cue::Select);
        } else if item != was {
            self.sounds.push(Cue::UdlrMove);
        }
        None
    }

    fn open_place(&mut self, place: Place) {
        self.bench.place = place;
        self.bench.run = Run::default();
        if let Some(text) = self.branding_subtitle() {
            self.bench.subtitle(text);
        }
    }

    /// The line over the title (`subheader` of the state) [D].
    fn branding_subtitle(&self) -> Option<String> {
        let (key, fallback) = match self.bench.place {
            Place::Main => return None,
            Place::Colours => ("livery_designer_colour_menu_sub_header", "Colour Menu"),
            Place::Ring(LiveryPart::Pattern) => ("livery_designer_patterns_subheader", "Pattern"),
            Place::Ring(LiveryPart::Number) => ("livery_designer_numbers_subheader", "Number"),
            Place::Ring(LiveryPart::Colour(0)) => ("livery_designer_primary_colour_subheader", "Base Colour"),
            Place::Ring(LiveryPart::Colour(1)) => ("livery_designer_secondary_colour_subheader", "Primary Colour"),
            Place::Ring(LiveryPart::Colour(_)) => ("livery_designer_tertiary_colour_subheader", "Secondary Colour"),
        };
        Some(self.text(key, fallback))
    }

    /// The page as the garage's glyph shows it.
    pub(super) fn designer_view(&self) -> Option<View> {
        if !self.designing() {
            return None;
        }
        let mut view = match &self.page {
            Page::Livery(l) | Page::LiveryUndo(l) => self.branding_view(l),
            _ => self.sponsors_view(),
        };
        view.glyph = self.glyph();
        view.turn = self.bench.turn;
        view.flips = self.bench.flips;
        if self.bench.free {
            // Only the car.
            view.shown.clear();
            view.choices.clear();
        }
        Some(view)
    }

    fn branding_view(&self, l: &TeamLivery) -> View {
        let choices = &self.cat.livery_choices;
        let mut view = View::default();
        let mut text = |path: String, key: &str, fallback: &str| {
            view.texts.insert(path, self.text(key, fallback));
        };
        text("main/liv_titles/title".into(), "livery_designer_title", "Team Branding");
        for (i, (key, fallback)) in [
            ("livery_designer_main_menu_edit_pattern", "Pattern"),
            ("livery_designer_main_menu_edit_colours", "Colours"),
            ("livery_designer_main_menu_edit_numbers", "Number"),
        ].into_iter().enumerate() {
            text(format!("{MENU}/{}/header", i + 1), key, fallback);
        }
        for (i, (key, fallback)) in [
            ("livery_designer_colour_menu_primary", "Base"),
            ("livery_designer_colour_menu_secondary", "Primary"),
            ("livery_designer_colour_menu_tertiary", "Secondary"),
        ].into_iter().enumerate() {
            text(format!("{COLOUR_MENU}/{}/header", i + 1), key, fallback);
        }
        let ([first, second], other) = &self.bench.subtitles;
        view.texts.insert("main/liv_titles/sub_header".into(), first.clone());
        view.texts.insert("main/liv_titles/sub_header1".into(), second.clone());
        view.hidden = ["4_button/p2", "4_button/4", "4_button/p4", "4_button/5", "4_c_button/4", "4_c_button/c4"]
            .map(|part| format!("main/liv_titles/{part}")).to_vec();
        for (c, id) in l.colours.iter().enumerate() {
            if let Some(rgb) = choices.colour(*id) {
                for menu in [format!("{MENU}/4colours"), COLOUR_MENU.to_owned()] {
                    view.contents.insert(format!("{menu}/c{}", c + 1), Content::Colour(rgb));
                }
            }
        }
        let shown_in = |part| {
            let ring = ring_of(l, part, choices);
            ring.items.get(ring.index).cloned()
        };
        view.contents.extend(shown_in(LiveryPart::Pattern).map(|pattern| (format!("{MENU}/p1"), pattern)));
        view.contents.extend(shown_in(LiveryPart::Number).map(|number| (format!("{MENU}/p3"), number)));
        view.shown.push(("main/liv_titles", "header_in"));
        if self.bench.place != Place::Main {
            view.shown.push(("main/liv_titles", if *other { "sub_header_2_in" } else { "sub_header_in" }));
        }
        let (path, previews, item) = match self.bench.place {
            Place::Ring(part) => {
                let ring = ring_of(l, part, choices);
                view.shown.extend([("main/pill_b", "in"), (ring.pills, "carousel_in")]);
                view.chosen = vec!["main/pill_b/pill_boarder".to_owned()];
                view.ring = Some(ring);
                return view;
            }
            Place::Main => (MENU, ["p1", "4colours", "p3"], self.bench.item[0]),
            Place::Colours => (COLOUR_MENU, ["c1", "c2", "c3"], self.bench.item[1]),
        };
        view.shown.push((path, "menu_in"));
        view.chosen = vec![format!("{path}/{}", item + 1), format!("{path}/{}", previews[item])];
        view.choices = (1..=3).map(|item| format!("{path}/{item}")).collect();
        view
    }

    /// An offer's lines and logo in a box; nothing but "Empty" without one.
    fn fill_box(&self, view: &mut View, part: &str, offer: Option<i32>) {
        let offer = offer.and_then(|id| self.cat.sponsor_offer(id));
        let mut text = |name: &str, text: String| {
            view.texts.insert(format!("{part}/{name}"), text);
        };
        let Some(offer) = offer else {
            text("sponsor", self.text("sponsor_designer_empty_slot", "Empty"));
            view.contents.insert(format!("{part}/logo"), Content::Picture(format!("{}empty", designer::LOGO)));
            return;
        };
        text("sponsor", self.sponsor_name(offer.sponsor_id));
        text("bonus_title", self.text("current_sponsor_bonus_title", "Objective Bonus:"));
        text("bonus_value", self.cat.money(offer.money_reward));
        text("objective_title", self.text("current_sponsor_objective_title", "Objective:"));
        text("objective_value", sponsor_objective(&self.labels, offer));
        view.contents.extend(self.logo(offer.sponsor_id).map(|logo| (format!("{part}/logo"), logo)));
    }

    /// The first of a sponsor's logos [I: the original steps through them].
    fn logo(&self, sponsor_id: i32) -> Option<Content> {
        Some(Content::Picture(format!("{}{}_0", designer::LOGO, self.cat.sponsors.get(&sponsor_id)?.file)))
    }

    fn sponsors_view(&self) -> View {
        let mut view = View::default();
        let slot = self.front_slot();
        view.texts.insert("main/menu/sponsors".into(), self.text("sponsor_designer_title", "Sponsors"));
        let kind = |of: &str| match slot.checked_sub(1) {
            None => format!("{of}major_0"),
            Some(minor) => format!("{of}minor_{minor}"),
        };
        let fallback = Self::slot_name(slot);
        view.texts.insert(format!("{BOX}/sponsor_type"), self.text(&kind("sponsor_"), &fallback));
        view.texts.insert("main/boarder/boarder/sponsor".into(), self.text(&kind("sponsor_cursor_"), &fallback));
        view.texts.insert(format!("{BOX}/x2/pays_double"), self.text("sponsor_pays_double", "Pays Double"));
        if slot != 0 {
            view.hidden.push(format!("{BOX}/x2"));
        }
        self.fill_box(&mut view, &format!("{BOX}/cursor"), self.career.slot_sponsor(slot));
        view.shown.extend([("main/menu", "top_in"), ("main/menu", "title_in")]);
        // The list keeps its rows while it leaves.
        let offers = self.career.available_sponsors(&self.cat);
        for row in 0..LISTED {
            let part = format!("main/menu/available/{row}");
            let Some(&offer) = offers.get(self.bench.top + row) else {
                view.hidden.push(part);
                continue;
            };
            self.fill_box(&mut view, &part, Some(offer));
            if !self.career.sponsors_seen.contains(&offer) {
                view.contents.insert(format!("{part}/new_icon"), Content::Picture(designer::NEW.to_owned()));
            }
            // Which of a sponsor's logos stands on the car cannot be chosen yet.
            view.hidden.extend(["left", "right"].map(|arrow| format!("{part}/{arrow}")));
        }
        view.hidden.extend(["left", "right"].map(|arrow| format!("{BOX}/cursor/{arrow}")));
        if matches!(self.page, Page::SponsorSlot(_)) {
            view.shown.push(("main/menu", "bottom_in"));
            view.chosen = vec![format!("main/menu/available/{}", self.cursor.saturating_sub(self.bench.top))];
            view.choices = (0..LISTED).map(|row| format!("main/menu/available/{row}")).collect();
            return view;
        }
        view.shown.extend([("main/boarder", "in"), ("pills", "carousel_in")]);
        view.chosen = vec!["main/boarder/boarder".to_owned()];
        view.choices = vec![BOX.to_owned()];
        view.ring = Some(Ring {
            pills: "pills",
            separation: designer::SPONSOR_SEPARATION,
            items: (0..SPONSOR_SLOTS)
                .map(|slot| {
                    let sponsor = self.career.slot_sponsor(slot).and_then(|offer| self.cat.sponsor_offer(offer));
                    sponsor.and_then(|offer| self.logo(offer.sponsor_id))
                        .unwrap_or_else(|| Content::Picture(format!("{}empty", designer::LOGO)))
                })
                .collect(),
            index: slot,
            marked: match self.page {
                Page::SponsorSwap(from) => Some(from),
                _ => None,
            },
        });
        view
    }

    /// The button hints (`overlay` of each state) [D].
    pub(super) fn design_prompts(&self) -> Vec<Prompt> {
        let hint = |key, id: &str, fallback: &str| Prompt::new(key, self.text(id, fallback));
        let select = hint(Key::Select, "default_buttontext_select", "Select");
        let back = hint(Key::Back, "default_buttontext_back", "Back");
        if self.bench.free {
            return vec![back];
        }
        let free = hint(Key::Button6, "sponsor_buttontext_free_view", "Free View");
        match self.page {
            Page::Livery(_) => {
                let mut prompts = if matches!(self.bench.place, Place::Ring(_)) { vec![back] } else { vec![select, back] };
                prompts.extend([
                    hint(Key::Button3, "default_buttontext_undo", "Undo"),
                    hint(Key::Button4, "livery_buttontext_randomise", "Randomise"),
                    hint(Key::Button6, "livery_buttontext_free_view", "Toggle Free View"),
                ]);
                prompts
            }
            Page::SponsorSlot(_) => vec![hint(Key::Select, "sponsor_buttontext_replace", "Add to slot"), back, free],
            Page::SponsorSwap(_) => vec![
                hint(Key::Select, "sponsor_buttontext_swap_confirm", "Swap With This"),
                hint(Key::Back, "sponsor_buttontext_swap_back", "Don't Swap"),
                free,
            ],
            _ => {
                let mut prompts = vec![hint(Key::Select, "sponsor_buttontext_view_replacements", "Available Sponsors"), back];
                if self.career.slot_sponsor(self.front_slot()).is_some() {
                    prompts.push(hint(Key::Button3, "sponsor_buttontext_remove", "Remove"));
                    prompts.push(hint(Key::Button4, "sponsor_buttontext_swap", "Swap"));
                }
                prompts.push(free);
                prompts
            }
        }
    }
}

/// The ring of a livery part.
fn ring_of(l: &TeamLivery, part: LiveryPart, choices: &grid_tools::career::LiveryChoices) -> Ring {
    use crate::livery_carousel::Content as Pill;
    let view = carousel_view(l, part, choices);
    Ring {
        pills: view.kind.glyph(),
        separation: designer::LIVERY_SEPARATION,
        items: view.pills.into_iter()
            .map(|pill| match pill {
                Pill::Colour(rgb) => Content::Colour(rgb),
                Pill::Pattern(name) => Content::Picture(format!("{}{name}", designer::PATTERN)),
                Pill::Number(number) => Content::Number(number),
            })
            .collect(),
        index: view.index,
        marked: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_held_key_steps_once_then_runs_faster_and_faster() {
        let mut run = Run::default();
        assert_eq!(run.step(1, PILLS, 0.02), (1, true));
        assert_eq!(run.step(1, PILLS, 0.05), (0, false));
        let mut seconds = [0; 4];
        for (second, sum) in seconds.iter_mut().enumerate() {
            for _ in 0..50 {
                *sum += run.step(1, PILLS, 0.02).0;
            }
            assert!(*sum > 0, "second {second}");
        }
        assert!(seconds[0] < 9 && seconds[0] < seconds[1] && (24..=26).contains(&seconds[3]), "{seconds:?}");
        // The other way starts anew, and a release stops.
        assert_eq!(run.step(-1, PILLS, 0.02), (-1, true));
        assert_eq!(run.step(0, PILLS, 0.02), (0, false));
    }

    #[test]
    fn the_free_view_turns_within_its_pitch_and_comes_back() {
        let mut bench = Bench { free: true, ..Bench::default() };
        for _ in 0..100 {
            bench.look(Vec2::new(1., 1.), 0.05);
        }
        assert!(bench.turn[0] > 6. && bench.turn[1] == PITCH_ENDS[1], "{:?}", bench.turn);
        bench.free = false;
        bench.look(Vec2::ZERO, 0.);
        assert!(bench.turn[0].abs() <= std::f32::consts::PI, "the shorter way: {:?}", bench.turn);
        for _ in 0..60 {
            bench.look(Vec2::ONE, 0.05);
        }
        assert_eq!(bench.turn, [0.; 2]);
    }

    #[test]
    fn the_lines_over_the_title_take_turns() {
        let mut bench = Bench::default();
        bench.subtitle("Colour Menu".into());
        bench.subtitle("Base Colour".into());
        assert_eq!(bench.subtitles.0, ["Base Colour", "Colour Menu"]);
        bench.subtitle("Base Colour".into());
        assert!(!bench.subtitles.1, "the same line stays");
        assert_eq!([along(0, -1, 8), along(6, 5, 8), along(3, 1, 0)], [0, 7, 0]);
    }
}
