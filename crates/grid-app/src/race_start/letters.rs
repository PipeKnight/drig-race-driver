//! The 3D lettering of a race intro: the title (round or kind of race, place,
//! event) and the names beside the cars.
//!
//! [D] A grid intro (StateRaceIntro 0x59DC10) writes the title into the
//! `<track_info_glyph>.round`, `.track_name` and `.track_type` texts of its
//! route's camera group (0x58CC00) and the introduced car's names into
//! `pre_race_info_1.left` or `.right` (0x58C150). The staged intros
//! (StateRaceIntroDrift 0x5A1BD0) write the title into `drift_gp_info`
//! (0x5A0CC0) and both drivers' names. Everything stands in the scene from the
//! first frame; the camera moves past it. Both title writers then align the
//! lines with SetRelativePosition (0x489940), which moves a text's box and not
//! its letters. The boxes already share both edges, so nothing moves and the
//! centred lines stay centred [V, original recorded on Detroit].

use super::{name_fit, reveal::Reveal};
use crate::{
    fe3d,
    pause_menu::Labels,
    post_race::{drift_scene::panels, DriverRoster},
    scene_letters::{self, Field, GlyphParts, Panel},
};
use bevy::prelude::*;
use grid_formats::{database::Database, osd, pssg};
use grid_tools::{route::Route, track::Track};
use std::{collections::HashMap, error::Error, path::Path};

/// Where one panel of the design stands and which texts it gets.
enum Place {
    /// The title, in its camera group.
    Title(Mat4),
    /// The panel of the car a grid intro introduces.
    Introduced(Introduced),
    /// The two panels of a staged pair.
    Pair { stand: panels::Stand, frames: [f32; 2] },
    /// A test offer's one panel, which names the target.
    Target { stand: panels::Stand, frame: f32 },
}

/// 0x58C150: the introduced car, its grid slot and the side of the panel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Introduced {
    pub(super) car: usize,
    pub(super) slot: usize,
    pub(super) right: bool,
    /// `info_glyph_height`: metres above the ground.
    pub(super) height: f32,
}

impl Introduced {
    /// Even slots take the right panel, odd ones the left; a route with an
    /// inverted grid swaps them.
    pub(super) fn right_panel(slot: usize, inverted_grid: bool) -> bool {
        slot.is_multiple_of(2) != inverted_grid
    }
}

/// The intro's panels before the race's names are known.
pub(super) struct Design {
    letters: scene_letters::Design,
    places: Vec<Place>,
}

impl Design {
    /// `pair` brings the staged drivers' panels; the derby has none [V], and a
    /// test offer has the left one alone (0x5991E9, 0x58D440).
    pub(super) fn load(
        tree: &pssg::Tree<'_>, scene: &osd::Scene<'_>, reveal: &Reveal, pair: Option<panels::Stand>, alone: bool,
    ) -> Result<Self, Box<dyn Error>> {
        let (node, anchor) = reveal.title();
        let title = Panel::read(scene, node, &[], 3)?;
        let mut design = Self {
            letters: scene_letters::Design::read(scene, vec![title])?,
            places: vec![Place::Title(anchor)],
        };
        if let Some(shown) = reveal.introduced {
            let side = if shown.right { "object/prerace_info_right=right" } else { "object/prerace_info_left=left" };
            let magnet = scene.node("magnet=pre_race_info_1").ok_or("introduced car's magnet missing")?;
            let root = scene.node_in(magnet, side).ok_or("introduced car's panel missing")?;
            design.letters.add(scene, Panel::read(scene, root, &[], 6)?)?;
            design.places.push(Place::Introduced(shown));
        }
        if let Some(stand) = pair {
            let sides = panels::read_pair(tree, scene)?;
            let frames = sides.each_ref().map(|side| side.default_frame);
            for side in sides.into_iter().take(if alone { 1 } else { 2 }) {
                design.letters.add(scene, side.panel)?;
            }
            design.places.push(if alone { Place::Target { stand, frame: frames[0] } } else { Place::Pair { stand, frames } });
        }
        Ok(design)
    }

    #[cfg(test)]
    pub(super) fn title(&self) -> (&Panel, Mat4) {
        let Place::Title(anchor) = self.places[0] else { unreachable!("the title comes first") };
        (self.letters.panel(0), anchor)
    }

    #[cfg(test)]
    pub(super) fn introduced(&self) -> Option<(&Panel, Introduced)> {
        self.places.iter().enumerate().find_map(|(index, place)| match place {
            Place::Introduced(shown) => Some((self.letters.panel(index), *shown)),
            _ => None,
        })
    }

    #[cfg(test)]
    pub(super) fn pair_panels(&self) -> Option<([&Panel; 2], panels::Stand, [f32; 2])> {
        self.places.iter().enumerate().find_map(|(index, place)| match place {
            Place::Pair { stand, frames } => Some(([self.letters.panel(index), self.letters.panel(index + 1)], *stand, *frames)),
            _ => None,
        })
    }

    #[cfg(test)]
    pub(super) fn has_pair(&self) -> bool {
        self.places.iter().any(|place| matches!(place, Place::Pair { .. }))
    }

    #[cfg(test)]
    pub(super) fn target_panel(&self) -> Option<(&Panel, panels::Stand, f32)> {
        match self.places[..] {
            [Place::Title(_), Place::Target { stand, frame }] => Some((self.letters.panel(1), stand, frame)),
            _ => None,
        }
    }
}

/// The race a title names.
pub(super) struct Race<'a> {
    pub(super) grid_intro: bool,
    /// The target of a driver's test offer.
    pub(super) test_offer: Option<super::TestTarget>,
    pub(super) route: &'a Route,
    /// The career event's id and the race's zero-based number in it; `None`
    /// in Race Day.
    pub(super) event: Option<(i32, usize)>,
    /// `[drive] discipline`, which names a Race Day event.
    pub(super) discipline: Option<&'a str>,
}

/// The first line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Heading {
    /// `race_intro_round`, counted from zero.
    Round(usize),
    Text(&'static str),
}

/// 0x58CC00: a grid intro always counts the round. 0x5A0CC0: Race Day (mode 5)
/// is a single race; the formats with knock-out rounds (0x4D11B0: Drift GP and
/// both touges) name the last two; a derby counts its rounds; what is left is
/// a head-to-head. A test offer has a title of its own.
fn heading(grid_intro: bool, event: Option<(usize, Format)>) -> Heading {
    const DEMOLITION: i32 = 2;
    const KNOCK_OUT: [i32; 3] = [4, 6, 7];
    match event {
        Some((round, _)) if grid_intro => Heading::Round(round),
        None if grid_intro => Heading::Round(0),
        None => Heading::Text("race_intro_single_race"),
        Some((round, format)) if KNOCK_OUT.contains(&format.id) => {
            // The bracket's depth by its entrants (0x672970).
            let rounds = match format.entrants {
                16 => 4,
                8 => 3,
                _ => 1,
            };
            match rounds - round.min(rounds) {
                1 => Heading::Text("comp_tree_final_title"),
                2 => Heading::Text("comp_tree_semifinal_title"),
                _ => Heading::Round(round),
            }
        }
        Some((round, format)) if format.id == DEMOLITION => Heading::Round(round),
        Some(_) => Heading::Text("cpodium_h2h_title"),
    }
}

/// `event.competition_format_id` and the number of the event's drivers.
#[derive(Clone, Copy, Debug)]
struct Format {
    id: i32,
    entrants: usize,
}

type Texts = HashMap<Field, String>;

/// A database name in the player's language (0x4C7390: `db_<name>`).
fn named(labels: &Labels, name: &str) -> String {
    let id = format!("db_{name}");
    let text = labels.get(&id);
    if text == id { name.replace('_', " ") } else { text.to_owned() }
}

fn title(db: &Database, labels: &Labels, race: &Race<'_>) -> Texts {
    let row = race.event.and_then(|(id, _)| db.table("event")?.rows().find(|row| row.int("id") == Some(id)));
    let format = row.as_ref().map(|row| Format {
        id: row.int("competition_format_id").unwrap_or_default(),
        entrants: db.table("event_driver").map_or(0, |table| {
            table.rows().filter(|driver| driver.int("event_id") == row.int("id")).count()
        }),
    });
    let heading = if race.test_offer.is_some() {
        Heading::Text("test_offer_test_intro_title")
    } else {
        heading(race.grid_intro, race.event.map(|(_, round)| round).zip(format))
    };
    let first = match heading {
        Heading::Round(round) => labels.get("race_intro_round").replace("[ROUND]", &(round + 1).to_string()),
        Heading::Text(id) => labels.get(id).to_owned(),
    };
    // 0x4E0DF0: the place, not the layout.
    let routes = crate::career_screen::track_routes(db);
    let place = db.table("track_model")
        .and_then(|table| table.rows().find(|row| {
            row.int("id").is_some_and(|id| routes.get(&id).is_some_and(|path| path == race.route.path()))
        }))
        .and_then(|layout| db.table("track")?.rows().find(|row| row.int("id") == layout.int("track_id")))
        .and_then(|row| row.text("name_string_id"));
    // 0x4D2240, 0x4D8D20: the event's discipline, in Race Day the chosen kind of race.
    let kind = match &row {
        Some(row) => db.table("discipline")
            .and_then(|table| table.rows().find(|discipline| discipline.int("id") == row.int("discipline")))
            .and_then(|discipline| discipline.text("name_string_id")),
        None => match race.discipline {
            Some("pro_touge") => Some("Pro_Touge"),
            Some("midnight_touge") => Some("Midnight_Touge"),
            Some("drift_grand_prix") => Some("Drift_GP"),
            Some("demolition_derby") => Some("demolition_derby"),
            _ => None,
        },
    };
    [
        (Field::Round, first),
        (Field::TrackName, place.map(|name| named(labels, name)).unwrap_or_default()),
        (Field::TrackType, kind.map(|name| named(labels, name)).unwrap_or_default()),
    ].into()
}

/// A grid slot's marker corners.
pub(super) type Corners = [[f32; 3]; 3];
/// The staged pair's slots and body poses.
pub(super) type Pair = ([Corners; 2], [Mat4; 2]);

/// The race side of the panels: the field, its driver names and its poses.
pub(super) struct Cast<'a> {
    pub(super) track: &'a Track,
    pub(super) roster: &'a DriverRoster,
    pub(super) labels: &'a Labels,
    pub(super) profile: &'a crate::settings::Settings,
    pub(super) touge: bool,
    pub(super) pair: Option<Pair>,
    /// The introduced car's body and slot.
    pub(super) introduced: Option<(Mat4, Corners)>,
}

pub(super) fn plugin(app: &mut App) {
    fe3d::plugin(app);
    app.add_systems(Update, draw.run_if(resource_exists::<Live>));
}

/// Puts up the panels of this race, in place of another's.
pub(super) fn place(
    design: Design, world: &mut World, root: &Path, zone: &str, race: &Race<'_>, cast: Cast<'_>,
) -> Result<(), Box<dyn Error>> {
    let db = grid_tools::read_database(root)?;
    let (mut anchors, mut texts) = (Vec::new(), Vec::<(Texts, f32)>::new());
    let mut paired = false;
    for place in design.places {
        match place {
            Place::Title(anchor) => {
                let title = title(&db, cast.labels, race);
                log_line!("race_intro_title event=ready zone={zone} lines={:?}",
                    [Field::Round, Field::TrackName, Field::TrackType].map(|field| title[&field].as_str()));
                anchors.push((anchor, 0.));
                texts.push((title, 0.));
            }
            Place::Introduced(shown) => {
                let Some((body, corners)) = cast.introduced else {
                    return Err("the introduced car is not on the grid".into());
                };
                let [first, name, team] = cast.roster.introduced(cast.labels, cast.profile, shown.car);
                // The original's text nodes: the first name goes to `team`, the
                // team to `car` and the place to `grid`.
                let names = Texts::from([
                    (Field::Team, first), (Field::Name, name), (Field::Car, team),
                    (Field::Grid, (shown.slot + 1).to_string()),
                ]);
                log_line!("race_intro_panel event=ready car={} right={} names={:?}", shown.car, shown.right,
                    [Field::Team, Field::Name, Field::Car, Field::Grid].map(|field| names[&field].as_str()));
                let stand = panels::Stand { height: shown.height, sideways: 0. };
                let level = stand.level(cast.track, corners)?;
                anchors.push((stand.beside(level, corners, body, shown.right), 0.));
                texts.push((names, 0.));
            }
            Place::Pair { stand, frames } => {
                let (corners, bodies) = cast.pair.ok_or("the staged pair is missing")?;
                let drivers = cast.roster.paired_drivers(cast.labels, cast.profile, cast.touge);
                log_line!("paired_intro_panels event=ready zone={zone} drivers={drivers:?}");
                let places = stand.pair(cast.track, corners, bodies)?;
                for ((anchor, frame), driver) in places.into_iter().zip(frames).zip(drivers) {
                    anchors.push((anchor, frame));
                    // 0x58D440: the largest text is the driver.
                    texts.push(([
                        (Field::Name, driver.name), (Field::Car, driver.vehicle), (Field::Team, driver.team),
                    ].into(), frame));
                }
                paired = true;
            }
            Place::Target { stand, frame } => {
                let (Some(target), Some(([corners, _], [body, _]))) = (race.test_offer, cast.pair) else {
                    return Err("the test offer's target or car is missing".into());
                };
                let [task, value] = target.texts(cast.labels, cast.profile.osd_mph.unwrap_or(false));
                log_line!("race_intro_target event=ready task={task:?} target={value:?}");
                anchors.push((stand.beside(stand.level(cast.track, corners)?, corners, body, false), frame));
                texts.push(([(Field::Team, task), (Field::Name, value)].into(), frame));
            }
        }
    }
    // The `material` cue of the grid and staged clips names `pre_race_info_1`,
    // where the introduced car's or the first driver's panel stands; the
    // derby's names the title's own node.
    let lock = anchors.get(1).unwrap_or(&anchors[0]).0;
    let letters = design.letters.spawn(world, root, zone, lock, &anchors)?;
    if let Some(before) = world.remove_resource::<Live>() {
        before.letters.despawn(world);
    }
    world.insert_resource(Live { letters, texts, paired, fitted: None });
    Ok(())
}

#[derive(Resource)]
struct Live {
    letters: scene_letters::Letters,
    /// Each panel's texts and animation frame.
    texts: Vec<(Texts, f32)>,
    paired: bool,
    /// The window shape the drivers' lines are placed for.
    fitted: Option<f32>,
}

impl Live {
    /// Keeps the drivers' lines whole in the picture ([`name_fit`]). Their
    /// place holds for the whole intro; only a window of another shape asks
    /// for a new one.
    fn fit_names(&mut self, aspect: f32, views: &[crate::camera::Shot]) {
        let panels: Vec<_> = self.texts.iter().enumerate().skip(1).filter_map(|(panel, (texts, frame))| {
            let names = self.letters.names(panel, *frame, |field| texts.get(&field).map_or("", String::as_str))?;
            Some((panel, names))
        }).collect();
        name_fit::keep_whole(&mut self.letters, panels, views, aspect);
        self.fitted = Some(aspect);
    }
}

/// What the intro's pictures depend on besides the presentation itself.
type Shown<'w, 's> = (
    Query<'w, 's, &'static Window, With<bevy::window::PrimaryWindow>>,
    Option<Res<'w, crate::Driving>>,
    Option<Res<'w, crate::speech_sound::IntroVoice>>,
);

#[allow(clippy::too_many_arguments)]
fn draw(
    mut live: ResMut<Live>,
    presentation: Res<super::Presentation>,
    (windows, driving, voice): Shown,
    around: scene_letters::Surroundings,
    mut was_visible: Local<bool>,
    mut glyphs: GlyphParts,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<fe3d::Fe3dMaterial>>,
) {
    let active = presentation.letters_frame();
    let visible = active.is_some();
    let aspect = windows.single().map_or(16. / 9., |window| window.width() / window.height().max(1.));
    if visible && live.texts.len() > 1 && live.fitted != Some(aspect) && let Some(driving) = &driving {
        // The line starts a moment after its cue.
        let voice = voice.map_or(0., |voice| voice.seconds + 0.2);
        live.fit_names(aspect, &presentation.reading(aspect, voice, driving));
    }
    let Live { letters, texts, paired, .. } = &mut *live;
    if *was_visible != visible {
        let event = if visible { "visible" } else { "hidden" };
        log_line!("race_intro_title event={event}");
        if *paired {
            log_line!("paired_intro_panels event={event}");
        }
        *was_visible = visible;
    } else if !visible {
        return;
    }
    if let Some(elapsed) = active {
        letters.light(elapsed, &around, &mut materials);
    }
    for (panel, (texts, frame)) in texts.iter().enumerate() {
        letters.draw(panel, *frame, |field| {
            if visible { texts.get(&field).map_or("", String::as_str) } else { "" }
        }, &mut glyphs, &mut meshes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_line_names_the_round_or_the_kind_of_race() {
        let event = |round, id, entrants| Some((round, Format { id, entrants }));
        // A grid intro counts the round, in the recording's Race Day run too.
        assert_eq!(heading(true, None), Heading::Round(0));
        assert_eq!(heading(true, event(2, 1, 12)), Heading::Round(2));
        assert_eq!(heading(false, None), Heading::Text("race_intro_single_race"));
        // A career derby is no single race: event 3 has two rounds.
        assert_eq!(heading(false, event(1, 2, 12)), Heading::Round(1));
        // Knock-outs: eight entrants meet in three rounds, sixteen in four.
        let knock_out = |entrants| [0, 1, 2, 3].map(|round| heading(false, event(round, 6, entrants)));
        let (semi, last) = (Heading::Text("comp_tree_semifinal_title"), Heading::Text("comp_tree_final_title"));
        assert_eq!(knock_out(16), [Heading::Round(0), Heading::Round(1), semi, last]);
        assert_eq!(knock_out(8)[..3], [Heading::Round(0), semi, last]);
        assert_eq!(knock_out(2)[0], last);
        for format in [1, 3] {
            assert_eq!(heading(false, event(0, format, 1)), Heading::Text("cpodium_h2h_title"));
        }
    }

    #[test]
    fn the_panel_stands_on_the_side_the_grid_leaves_free() {
        // Detroit's grid is inverted: the recorded fourth car has the right panel.
        assert!(Introduced::right_panel(3, true) && !Introduced::right_panel(2, true));
        assert!(Introduced::right_panel(0, false) && !Introduced::right_panel(1, false));
    }

    /// Every kind of title in the shipped data: no line is left as an id.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn every_career_event_and_place_has_its_title() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let db = grid_tools::read_database(&root).unwrap();
        let labels = Labels::load(&root);
        let detroit = Route::new("tracks/usa/detroit/route_8").unwrap();
        let lines = |grid_intro, route: &Route, event, discipline| {
            let texts = title(&db, &labels, &Race { grid_intro, test_offer: None, route, event, discipline });
            [Field::Round, Field::TrackName, Field::TrackType].map(|field| texts[&field].clone())
        };
        assert_eq!(lines(false, &detroit, None, Some("demolition_derby")), ["Single Race", "Detroit", "Demolition Derby"]);
        assert_eq!(lines(false, &detroit, Some((3, 1)), Some("demolition_derby")), ["Round 02", "Detroit", "Stock Car"]);
        assert_eq!(lines(false, &detroit, Some((40, 0)), Some("pro_touge"))[0], "Round 01");
        assert_eq!(lines(false, &detroit, Some((69, 0)), None), ["Head 2 Head", "Detroit", "Club GT"]);
        for event in db.table("event").unwrap().rows() {
            let id = event.int("id").unwrap();
            let [first, place, kind] = lines(event.int("competition_format_id") == Some(1), &detroit, Some((id, 0)), None);
            assert!(!first.is_empty() && !first.contains(['[', '_']), "{id}: {first}");
            assert!(place == "Detroit" && !kind.is_empty() && !kind.contains('_'), "{id}: {kind}");
        }
        for path in crate::career_screen::track_routes(&db).into_values() {
            let Ok(route) = Route::new(&path) else { continue };
            let place = &lines(true, &route, None, None)[1];
            assert!(!place.is_empty() && !place.contains('_'), "{path}: {place}");
        }
    }
}
