//! One screen's text at a time (row 424; owner decision of 23 December 2026:
//! the text of one screen must never lie over the text of another).
//!
//! Every root that draws text names its [`TextLayer`]. While a layer shows,
//! the text of every lower layer is not drawn and takes no clicks; it comes
//! back when the upper one closes. The picture behind (garage, race) stays.
//! The original does the same with separate screens: its Options is a screen
//! of its own (`optionsmain`, zone `g_zone_options`) that the main menu's
//! `g_main` leaves for, and Back enters `g_main` again [D
//! `system/states.bin`, `system/flow.bin`].
//!
//! A covered UI root gets `Display::None`, so the screen's own `Visibility`
//! keeps saying whether it is open. The 3D menu words of the garage
//! (garage_menu.rs) read [`Covered`] themselves.
//!
//! `GRID_TEXT_LAYERS_CHECK=1` logs every change of the layers whose text is
//! really drawn, with `overlap=1` when there are two.
use bevy::prelude::*;

/// Whose text a root draws, from the bottom up.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TextLayer {
    /// The race HUD, its fallback panels and the touch zones.
    Hud,
    /// Stats, results and wreck after a race.
    Results,
    /// The front end's own menu: the garage's 3D words and what belongs to
    /// them (notice, help line).
    Menu,
    /// The front end's text pages and questions over that menu.
    Pages,
    /// The pause menu; in the front end the Options list.
    Pause,
    /// PC Settings and Race Options, with their questions.
    Settings,
    /// The editor for the touch buttons, opened from PC Settings.
    Editor,
    /// Belongs to no screen and may stay over any: the FPS counter, a menu's
    /// touch buttons at the screen's edges, and the black loading cover,
    /// which hides everything itself.
    Over,
}

/// The highest open layer; the text of all lower ones is hidden. The flag
/// lets the race HUD through beside the page that sets its size and margins
/// (`FrontEnd::previews_hud`).
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Covered(Option<TextLayer>, bool);

impl Covered {
    pub fn hides(self, layer: TextLayer) -> bool {
        self.0.is_some_and(|top| layer < top) && !(self.1 && layer == TextLayer::Hud)
    }
}

/// The `display` a covered root had.
#[derive(Component)]
struct Uncovered(Display);

/// After it, [`Covered`] and the UI roots are right for this frame.
#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub struct TextLayers;

/// Once per app, however many screens ask.
pub fn install(app: &mut App) {
    if app.world().contains_resource::<Covered>() {
        return;
    }
    app.init_resource::<Covered>().add_systems(
        PostUpdate,
        cover
            .in_set(TextLayers)
            .before(bevy::ui::UiSystems::Prepare),
    );
    if std::env::var_os("GRID_TEXT_LAYERS_CHECK").is_some() {
        app.add_systems(Last, check);
    }
}

#[allow(clippy::type_complexity)]
fn cover(
    mut commands: Commands,
    mut covered: ResMut<Covered>,
    front: Option<Res<crate::front_end::FrontEnd>>,
    mut roots: Query<(Entity, &TextLayer, Option<&Visibility>, &mut Node, Option<&Uncovered>)>,
) {
    let top = roots
        .iter()
        .filter(|(_, layer, visibility, node, kept)| {
            **layer != TextLayer::Over
                && visibility.is_none_or(|v| *v != Visibility::Hidden)
                && kept.map_or(node.display, |k| k.0) != Display::None
        })
        .map(|(_, layer, ..)| *layer)
        .max();
    covered.set_if_neq(Covered(top, front.is_some_and(|f| f.previews_hud())));
    for (entity, layer, _, mut node, kept) in &mut roots {
        match (covered.hides(*layer), kept) {
            (true, None) => {
                commands.entity(entity).insert(Uncovered(node.display));
                node.display = Display::None;
            }
            (false, Some(kept)) => {
                node.display = kept.0;
                commands.entity(entity).remove::<Uncovered>();
            }
            _ => {}
        }
    }
}

/// A root whose texture shows text: the race OSD, the results art, the livery
/// pills.
#[derive(Component)]
pub struct TextPicture;

type Drawn<'w, 's> = Query<
    'w,
    's,
    (Entity, Option<&'static Text>, Option<&'static TextLayer>, Has<Node>, Has<TextPicture>),
    Or<(With<Text>, With<TextLayer>)>,
>;
type Tree<'w, 's> = Query<
    'w,
    's,
    (Option<&'static Visibility>, Option<&'static Node>, Option<&'static TextLayer>, Option<&'static ChildOf>),
>;

/// The layers whose text is drawn now, lowest first; `None` stands for text
/// of a screen without a [`TextLayer`].
fn drawn(texts: Drawn, tree: Tree) -> Vec<Option<TextLayer>> {
    let mut found = Vec::new();
    for (entity, text, own, node, picture) in &texts {
        // UI text with letters, a 3D word (a layer without a node) or a
        // picture with text in it.
        if !(picture || text.map_or(own.is_some() && !node, |t| !t.0.trim().is_empty())) {
            continue;
        }
        let (mut at, mut layer) = (Some(entity), None);
        let mut visibility = Visibility::Inherited;
        let mut displayed = true;
        while let Some((shown, node, own, parent)) = at.and_then(|e| tree.get(e).ok()) {
            if visibility == Visibility::Inherited {
                visibility = shown.copied().unwrap_or_default();
            }
            displayed &= node.is_none_or(|n| n.display != Display::None);
            layer = layer.or(own.copied());
            at = parent.map(ChildOf::parent);
        }
        if displayed && visibility != Visibility::Hidden && layer != Some(TextLayer::Over) && !found.contains(&layer) {
            found.push(layer);
        }
    }
    found.sort();
    found
}

fn check(
    texts: Drawn,
    tree: Tree,
    warmup: Option<Res<crate::pipeline_warmup::Warmup>>,
    mut last: Local<Option<Vec<Option<TextLayer>>>>,
) {
    // The warm-up draws everything once behind its black cover.
    if warmup.is_some_and(|w| !w.ready()) {
        return;
    }
    let now = drawn(texts, tree);
    if last.as_ref() != Some(&now) {
        log_line!("text_layers version=1 overlap={} drawn={now:?}", u8::from(now.len() > 1));
        *last = Some(now);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use TextLayer::*;

    /// For the screens' own tests: the layer whose text is drawn. Panics when
    /// the text of two screens, or of a screen without a layer, is drawn.
    /// Call it after an update.
    pub(crate) fn one_text_layer(app: &mut App) -> Option<TextLayer> {
        let now = app.world_mut().run_system_cached(drawn).unwrap();
        assert!(now.len() < 2 && !now.contains(&None), "text of two screens at once: {now:?}");
        now.first().copied().flatten()
    }

    const ALL: [TextLayer; 7] = [Hud, Results, Menu, Pages, Pause, Settings, Editor];

    fn app() -> (App, Vec<Entity>) {
        let mut app = App::new();
        install(&mut app);
        install(&mut app);
        let roots = ALL
            .iter()
            .map(|&layer| {
                let node = Node { display: Display::Grid, ..default() };
                let root = app.world_mut().spawn((node, layer, Visibility::Hidden)).id();
                app.world_mut().spawn((Text::new("words"), ChildOf(root)));
                root
            })
            .collect();
        (app, roots)
    }

    fn open(app: &mut App, root: Entity, on: bool) {
        *app.world_mut().get_mut::<Visibility>(root).unwrap() = if on { Visibility::Inherited } else { Visibility::Hidden };
        app.update();
    }

    /// Any two screens, opened in either order: only the upper one's text,
    /// and the lower one is back, laid out as before, when it closes.
    #[test]
    fn an_open_screen_hides_the_text_of_every_lower_one() {
        for low in 0..ALL.len() {
            for high in low + 1..ALL.len() {
                for order in [[low, high], [high, low]] {
                    let (mut app, roots) = app();
                    assert_eq!(one_text_layer(&mut app), None);
                    for at in order {
                        open(&mut app, roots[at], true);
                    }
                    assert_eq!(one_text_layer(&mut app), Some(ALL[high]));
                    assert!(app.world().resource::<Covered>().hides(ALL[low]));
                    app.update();
                    assert_eq!(one_text_layer(&mut app), Some(ALL[high]));
                    open(&mut app, roots[high], false);
                    assert_eq!(one_text_layer(&mut app), Some(ALL[low]));
                    assert_eq!(app.world().get::<Node>(roots[low]).unwrap().display, Display::Grid);
                }
            }
        }
    }

    /// The FPS counter may stay; two roots of one screen show together.
    #[test]
    fn one_screen_may_have_several_roots_and_the_counter_stays() {
        let (mut app, roots) = app();
        let counter = app.world_mut().spawn((Node::default(), Over, Text::new("60"))).id();
        let help = app.world_mut().spawn((Node::default(), Menu, Text::new("help"))).id();
        open(&mut app, roots[2], true);
        assert_eq!(one_text_layer(&mut app), Some(Menu));
        open(&mut app, roots[4], true);
        assert_eq!(one_text_layer(&mut app), Some(Pause));
        let display = |app: &App, e| app.world().get::<Node>(e).unwrap().display;
        assert_eq!((display(&app, counter), display(&app, help)), (Display::Flex, Display::None));
    }

    /// The check itself sees both kinds of mistake.
    #[test]
    fn the_check_sees_two_screens_and_a_screen_without_a_layer() {
        let mut app = App::new();
        app.world_mut().spawn((Node::default(), Menu, Text::new("menu")));
        app.world_mut().spawn((Node::default(), Pause, TextPicture));
        app.world_mut().spawn((Node::default(), Text::new("stray")));
        app.world_mut().spawn((Node::default(), Text::new(" ")));
        assert_eq!(app.world_mut().run_system_cached(drawn).unwrap(), [None, Some(Menu), Some(Pause)]);
    }

    /// Every source file that puts text on a camera names a layer, so a new
    /// screen cannot be forgotten.
    #[test]
    fn every_file_with_screen_text_names_its_layer() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut missing = Vec::new();
        let mut folders = vec![src];
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                    continue;
                }
                if path.extension().is_none_or(|e| e != "rs") {
                    continue;
                }
                let source = std::fs::read_to_string(&path).unwrap();
                let code = source.split("#[cfg(test)]\nmod tests").next().unwrap();
                let roots = code.matches("UiTargetCamera(").count();
                if roots > 0 && code.contains("Text::new(") && !code.contains("TextLayer::") {
                    missing.push(path);
                }
            }
        }
        assert!(missing.is_empty(), "add a text_layers::TextLayer to the roots of {missing:?}");
    }
}
