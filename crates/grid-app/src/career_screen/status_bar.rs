//! The line in the strip over the career pages: the money, the player and
//! the team on the left, a licence with its reputation on the right
//! (`overlay_info_player`, `overlay_info_rep`; before the player has a team
//! `overlay_info_cash_required`) [D `frontend/fePersistentDatabase.pssg`].
//!
//! Sizes are the glyphs' own units, 31 to the height of the strip. Places,
//! colours and gaps [M]: 1920x1080 pictures of the original's GRID World, My
//! Team and Race Events. The licences' logos are read from the player's
//! installation when the app starts; nothing of them is shipped.
use super::*;
use crate::transition::{BARS_Z, bar_fit};

const LOGOS: &str = "frontend/b_garage.pssg";
/// The regions with a licence, in the order of `Career::reputation`.
const LICENCES: [(Region, &str); 4] = [
    (Region::Europe, "licence_icons_overlay_euro_ov"),
    (Region::UnitedStates, "licence_icons_overlay_usa_ov"),
    (Region::Japan, "licence_icons_overlay_j_speed_ov"),
    (Region::International, "licence_icons_overlay_global_ov"),
];
/// How long GRID World shows each licence [M]: the badge had changed in
/// pictures two seconds apart.
const TURN: f32 = 2.;
/// The two ends of the line from the middle of the picture.
const LEFT: f32 = 573.3;
const RIGHT: f32 = 570.2;
/// A plate, its rounding, its end pieces beside the text [D], and a licence's
/// plate with its logo.
const PLATE: f32 = 26.8;
const ROUND: f32 = 3.;
const END: f32 = 4.52;
const BADGE: f32 = 208.8;
/// The boxes of the texts on the plates: money or missing cash, and a
/// licence's reputation. A longer text is squeezed into its box
/// (`clampwidth`) [D].
const MONEY_BOX: f32 = 200.;
const POINTS_BOX: f32 = 111.6;
/// The letters' height (`swiss_black0`) [D].
const LETTERS: f32 = 23.;
const LOGO: Vec2 = Vec2::new(86.2, 21.6);

fn grey(v: u8) -> Color {
    Color::srgb_u8(v, v, v)
}

/// A plate and what stands on it, as its lower half shows them.
struct Paint {
    plate: [u8; 3],
    text: [u8; 3],
}

impl Paint {
    /// The upper halves of plate and letters lie under a bright band, white
    /// with an opacity of 0.13 (`overlay_pill_highlight`) [D].
    fn half([r, g, b]: [u8; 3], lower: bool) -> Color {
        let shown = |v: u8| if lower { v } else { (f32::from(v) * 0.87 + 255. * 0.13).round() as u8 };
        Color::srgb_u8(shown(r), shown(g), shown(b))
    }
}

/// Grey 0.7 with an opacity of 0.6, and black with 0.8 on it
/// (`overlay_money_pill`, `overlay_black_text`) [D].
fn money_paint() -> Paint {
    Paint { plate: [107; 3], text: [21; 3] }
}

fn paint(region: Region) -> Paint {
    let (plate, text) = match region {
        Region::Europe => ([3, 25, 120], [153, 150, 49]),
        Region::UnitedStates => ([116, 2, 1], [199, 154, 153]),
        Region::Japan => ([124, 124, 122], [139, 49, 50]),
        Region::International | Region::LeMans | Region::Extra => ([89, 89, 97], [186; 3]),
    };
    Paint { plate, text }
}

#[derive(Component, Clone, Copy, PartialEq)]
enum Part {
    Line,
    /// A plate; true for the licence's or the missing cash.
    Plate(bool),
    /// Half of a plate; the second flag is true for the lower one.
    Half(bool, bool),
    /// The place of a plate's text within a half.
    Box(bool, bool),
    /// A plate's text, cut to a half.
    Words(bool, bool),
    Player,
    Team,
    Logo,
}

/// What the line says; `badge` is the licence, or none before the team.
#[derive(Clone, Debug, PartialEq)]
struct Status {
    money: String,
    player: String,
    team: String,
    badge: Option<Region>,
    points: String,
}

impl Screen {
    /// The region a career page is about.
    fn page_region(&self) -> Option<Region> {
        let of = |i: usize| self.offers.get(i).and_then(|o| self.event_region(o.event_id));
        match &self.page {
            Page::Events(region) => Some(*region),
            Page::ExtraEvents(_) => Some(Region::Extra),
            Page::Regions => match self.actions().into_iter().nth(self.cursor)?.1 {
                Action::Go(Page::Events(region)) => Some(region),
                Action::Go(Page::ExtraEvents(_)) => Some(Region::Extra),
                _ => None,
            },
            Page::Details(i) | Page::Cars(i) | Page::Ebay(Some(i)) => of(*i),
            Page::Options(Entry::Event(i, _)) | Page::Aids(Entry::Event(i, _)) => of(*i),
            Page::Event => self.event_region(self.current.as_ref()?.event_id),
            _ => None,
        }
    }

    /// The line over the page `seconds` after the start; none on the pages
    /// the original has without it.
    fn status(&self, seconds: f32) -> Option<Status> {
        if !self.career.first_race_done || self.page.saved_event_prompt() || self.designing() {
            return None;
        }
        let dollars = |v: i64| self.cat.money(v);
        let badge = self.career.team_founded.then(|| match self.page_region() {
            Some(Region::LeMans | Region::Extra) => Region::International,
            Some(region) => region,
            None if self.page == Page::Home => LICENCES[(seconds / TURN) as usize % LICENCES.len()].0,
            None => Region::International,
        });
        Some(Status {
            money: dollars(self.career.money),
            player: self.player_name.clone(),
            team: if self.career.team_founded { self.career.team_name.clone() } else { String::new() },
            badge,
            points: match badge {
                Some(region) => thousands(self.career.reputation[region as usize]),
                None => self
                    .text("amount_required_for_team", "Cash required: [VALUE]")
                    .replace("[VALUE]", &dollars(self.cat.start_money))
                    .to_uppercase(),
            },
        })
    }
}

/// The licences' logos of the player's installation.
#[derive(Resource)]
struct Logos([Option<Handle<Image>>; 4]);

fn logos(root: &Path) -> Result<Vec<(usize, Image)>, String> {
    let bytes = grid_formats::game_fs::read(root.join(LOGOS)).map_err(|e| format!("{LOGOS}: {e}"))?;
    let tree = grid_formats::pssg::read_tree(&bytes).map_err(|e| format!("{LOGOS}: {e}"))?;
    let wanted = LICENCES.map(|(_, id)| id.as_bytes());
    let mut found = Vec::new();
    for texture in grid_formats::texture::read_named(&tree, &wanted).map_err(|e| e.to_string())? {
        let Some(at) = wanted.iter().position(|id| *id == texture.id) else { continue };
        let mut image = crate::texture_upload::image_ui(
            &texture.base_dds(),
            bevy::image::ImageSampler::linear(),
            bevy::asset::RenderAssetUsages::all(),
        )
        .map_err(|e| e.to_string())?;
        // Four small pictures, and a phone's GPU has no BC.
        crate::texture_upload::decode_in_place(&mut image).map_err(|e| e.to_string())?;
        found.push((at, image));
    }
    Ok(found)
}

pub(super) fn install(app: &mut App, root: &Path) {
    let mut handles = Logos([const { None }; 4]);
    match logos(root) {
        Ok(found) => {
            if let Some(mut images) = app.world_mut().get_resource_mut::<Assets<Image>>() {
                for (at, image) in found {
                    handles.0[at] = Some(images.add(image));
                }
            }
        }
        Err(error) => warn!("licence logos of the installation unavailable: {error}"),
    }
    app.insert_resource(handles)
        .add_systems(PostStartup, spawn)
        .add_systems(Update, draw.after(super::present));
}

fn spawn(mut commands: Commands, viewer: Single<Entity, With<crate::ViewerCamera>>) {
    let one = |part| (part, Text::new(""), TextFont::default(), TextColor(Color::NONE), TextLayout { linebreak: LineBreak::NoWrap, ..default() }, Node::default());
    let row = || Node { align_items: AlignItems::Center, position_type: PositionType::Absolute, ..default() };
    commands
        .spawn((Part::Line, crate::text_layers::TextLayer::Over, UiTargetCamera(*viewer), GlobalZIndex(BARS_Z + 2), Visibility::Hidden, Node {
            position_type: PositionType::Absolute,
            width: percent(100.),
            ..default()
        }))
        .with_children(|line| {
            for right in [false, true] {
                line.spawn(Node { height: percent(100.), ..row() }).insert(Side(right)).with_children(|side| {
                    side.spawn((Part::Plate(right), Node { align_items: AlignItems::Center, ..default() })).with_children(|plate| {
                        for lower in [false, true] {
                            plate.spawn((Part::Half(right, lower), BackgroundColor(Color::NONE), Node {
                                position_type: PositionType::Absolute,
                                width: percent(100.),
                                height: percent(50.),
                                top: percent(if lower { 50. } else { 0. }),
                                overflow: Overflow::clip(),
                                ..default()
                            }))
                            .with_children(|half| {
                                // As high as the plate: each half shows its part of the same letters.
                                half.spawn((Part::Box(right, lower), Node {
                                    position_type: PositionType::Absolute,
                                    height: percent(200.),
                                    top: percent(if lower { -100. } else { 0. }),
                                    align_items: AlignItems::Center,
                                    justify_content: JustifyContent::Center,
                                    ..default()
                                }))
                                .with_children(|place| {
                                    let (.., node) = one(Part::Player);
                                    place.spawn(one(Part::Words(right, lower))).insert(crate::text_layers::Halved).insert(Node { flex_shrink: 0., ..node });
                                });
                            });
                        }
                        if right {
                            plate.spawn((Part::Logo, ImageNode::default(), Node { position_type: PositionType::Absolute, ..default() }));
                        }
                    });
                    if !right {
                        side.spawn(one(Part::Player));
                        side.spawn(one(Part::Team));
                    }
                });
            }
        });
}

/// One end of the line; true for the right one.
#[derive(Component)]
struct Side(bool);

type Drawn<'a> = (
    &'a Part,
    &'a mut Node,
    Option<&'a mut Text>,
    Option<&'a mut TextFont>,
    Option<&'a mut TextColor>,
    Option<&'a mut BackgroundColor>,
    Option<&'a mut ImageNode>,
    Option<&'a mut Visibility>,
    &'a mut UiTransform,
);

#[allow(clippy::too_many_arguments)]
fn draw(
    screen: Res<Screen>,
    logos: Res<Logos>,
    camera: Option<Res<crate::garage_world::GarageCamera>>,
    options: Option<Res<crate::front_end::FrontEnd>>,
    fonts: Option<Res<crate::front_font::FrontFonts>>,
    viewer: Single<&Camera, With<crate::ViewerCamera>>,
    time: Res<Time<Real>>,
    mut last: Local<Option<(Option<Status>, f32)>>,
    mut parts: Query<Drawn, Without<Side>>,
    mut sides: Query<(&Side, &mut Node)>,
) {
    let Some(size) = viewer.logical_viewport_size().filter(|s| s.y > 0.) else { return };
    let aspect = size.x / size.y;
    let elsewhere = camera.as_ref().is_some_and(|c| matches!(c.zone(), 1 | OPTIONS_ZONE))
        || options.is_some_and(|o| o.busy())
        || screen.behind_scene(camera.as_deref());
    let status = if elsewhere { None } else { screen.status(time.elapsed_secs()) };
    if last.as_ref().is_some_and(|(s, a)| *s == status && *a == aspect) {
        return;
    }
    *last = Some((status.clone(), aspect));
    let fit = bar_fit(aspect);
    let share = fit.strip / 31.;
    let u = |units: f32| Val::Vh(100. * share * units);
    for (side, mut node) in &mut sides {
        let end = percent(100. * (0.5 - if side.0 { RIGHT } else { LEFT } * share / aspect).max(0.005));
        if side.0 { node.right = end } else { node.left = end }
    }
    let shown = status.is_some();
    let Some(status) = status.or_else(|| screen.status(0.)) else {
        for (part, .., visibility, _) in &mut parts {
            if let (Part::Line, Some(mut v)) = (part, visibility) {
                *v = Visibility::Hidden;
            }
        }
        return;
    };
    let money = money_paint();
    let badge = status.badge.map_or_else(money_paint, paint);
    let logo = status.badge.and_then(|region| logos.0[LICENCES.iter().position(|(r, _)| *r == region)?].clone());
    // How long the text of a plate would be, and what its box leaves of it.
    let room = |right: bool| {
        let words = if right { &status.points } else { &status.money };
        let long = LETTERS * fonts.as_ref().map_or(0.5 * words.chars().count() as f32, |f| f.text.width(words));
        (long, long.min(if right && status.badge.is_some() { POINTS_BOX } else { MONEY_BOX }))
    };
    for (part, mut node, text, font, colour, ground, image, visibility, mut turned) in &mut parts {
        let (words, tint) = match part {
            Part::Line => {
                node.top = Val::Vh(100. * fit.top);
                node.height = Val::Vh(100. * fit.strip);
                if let Some(mut v) = visibility {
                    *v = if shown { Visibility::Inherited } else { Visibility::Hidden };
                }
                continue;
            }
            Part::Plate(right) => {
                node.height = u(PLATE);
                node.width = u(if *right && status.badge.is_some() { BADGE } else { room(*right).1 + 2. * END });
                continue;
            }
            Part::Half(right, lower) => {
                let round = u(ROUND);
                node.left = px(0.);
                node.border_radius = if *lower { BorderRadius::bottom(round) } else { BorderRadius::top(round) };
                if let Some(mut ground) = ground {
                    ground.0 = Paint::half(if *right { &badge } else { &money }.plate, *lower);
                }
                continue;
            }
            Part::Logo => {
                (node.left, node.width, node.height) = (u(3.1), u(LOGO.x), u(LOGO.y));
                node.top = u((PLATE - LOGO.y) / 2.);
                node.display = if logo.is_some() { Display::Flex } else { Display::None };
                if let (Some(mut image), Some(logo)) = (image, &logo) {
                    image.image = logo.clone();
                    image.color = Color::srgb(0.91, 0.91, 0.91);
                }
                continue;
            }
            Part::Box(right, _) => {
                (node.right, node.width) = (u(END), u(room(*right).1));
                continue;
            }
            Part::Words(right, lower) => {
                let (long, kept) = room(*right);
                turned.scale.x = if long > 0. { kept / long } else { 1. };
                if *right { (&status.points, Paint::half(badge.text, *lower)) } else { (&status.money, Paint::half(money.text, *lower)) }
            }
            Part::Player => {
                node.margin = UiRect::left(u(9.2));
                (&status.player, grey(170))
            }
            Part::Team => {
                node.margin = UiRect::left(u(9.3));
                (&status.team, grey(117))
            }
        };
        if let (Some(mut text), Some(mut font), Some(mut colour)) = (text, font, colour) {
            text.0.clone_from(words);
            font.font_size = FontSize::Vh(100. * share * LETTERS);
            colour.0 = tint;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn the_line_names_the_money_the_team_and_the_pages_licence() {
        let (cat, _, root) = crate::career_screen::tests::catalogue();
        assert_eq!(logos(&root).unwrap().len(), LICENCES.len());
        let career = new_career(&cat);
        let labels = Labels::load(&root);
        let mut s = Screen::new(cat, career, std::env::temp_dir(), labels, root);
        assert_eq!(s.status(0.), None, "no career yet");
        s.career.first_race_done = true;
        let needs = format!("CASH REQUIRED: {}", s.cat.money(s.cat.start_money));
        let shown = s.status(0.).unwrap();
        assert_eq!((shown.badge, shown.points, shown.team.as_str()), (None, needs, ""));
        s.career.team_founded = true;
        s.career.team_name = "Team".into();
        s.career.reputation = [1, 2_000, 3, 0, 5];
        s.page = Page::Events(Region::UnitedStates);
        let shown = s.status(9.).unwrap();
        assert_eq!((shown.badge, shown.points.as_str(), shown.team.as_str()), (Some(Region::UnitedStates), "2,000", "Team"));
        s.page = Page::Team;
        assert_eq!(s.status(9.).unwrap().badge, Some(Region::International));
        // GRID World turns through the licences.
        s.page = Page::Home;
        let badges: Vec<_> = (0..5).map(|i| s.status(i as f32 * TURN + 0.1).unwrap().badge.unwrap()).collect();
        assert_eq!(badges, [Region::Europe, Region::UnitedStates, Region::Japan, Region::International, Region::Europe]);
        s.page = Page::ExitAsk;
        assert_eq!(s.status(0.), None);
        // My Team's six buttons each open their page.
        s.page = Page::Team;
        s.career.ensure_leaderboards(&s.cat);
        assert!(s.garage_words());
        for link in ["team_name", "team_branding", "team_mates", "sponsors", "tleaderboard", "dleaderboard"] {
            assert!(matches!(s.team_action(link), Some(Action::Go(page)) if page != Page::Team), "{link}");
        }
        s.career.team_founded = false;
        assert!(!s.garage_words());
    }

    /// A label longer than its box is squeezed into it, and each half of a
    /// plate has its own shade for plate and letters, as in the original's
    /// pictures (126 over 107 and about 50 over 21).
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn the_missing_cash_fits_its_box_and_shines_above() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let mut app = App::new();
        app.init_resource::<Assets<Font>>();
        crate::front_font::install_faces(&mut app, &root);
        let text = &app.world().resource::<crate::front_font::FrontFonts>().text;
        assert!(LETTERS * text.width("CASH REQUIRED: $80,000") > MONEY_BOX);
        assert!((18. ..25.).contains(&(LETTERS * text.width("$0"))));
        // The font's own space.
        assert!((text.width("A A") - 2. * text.width("A") - 0.263).abs() < 0.03, "{}", text.width("A A"));
        let shades = |rgb| [false, true].map(|lower| Paint::half(rgb, lower));
        assert_eq!(shades(money_paint().plate), [grey(126), grey(107)]);
        assert_eq!(shades(money_paint().text), [grey(51), grey(21)]);
        assert_eq!(shades(paint(Region::Japan).text)[0], Color::srgb_u8(154, 76, 77));
    }
}
