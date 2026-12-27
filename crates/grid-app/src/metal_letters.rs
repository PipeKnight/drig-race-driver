//! The original's metal letters: the pause menu's heading and entries, and any
//! other word a page casts in them (docs/PAUSE_MENU.md section 3).
//!
//! [D] The front end keeps two fonts as solid glyph models (`microgramma1`,
//! `microgramma2` in `frontend/fonts`). A heading is a `text=title` node with
//! the material `in_game_titles`, an entry the gadget `in_game_button` with
//! `main_menu_text`, both `fe3d_genericGD.fx`: a grey with a reflection cube,
//! a dirt map and the lights of `fe_paramcontrol.xml`. The gadget's
//! `activate` event moves the chosen entry forward and turns it gold,
//! `deactivate` puts it back. The screens stand at scale 4 before
//! `pause_root`'s camera while the menu is open. A text has a `depth` next to
//! its `height`: the model's z in the node's units per em, and its back, not
//! its face, stands on the node's plane (0x4A31C0).
//!
//! The port draws the same nodes with the same material ([`crate::fe3d`]) and
//! camera, but takes each word's place from the page's own layout: a UI node
//! with a [`Cast`] keeps the room, takes the clicks and scrolls, and its flat
//! text is not drawn. So a page the original does not have gets the same
//! letters, and words can only meet where the page's boxes do.
//!
//! Without the game's files, or for a character the fonts lack, the page
//! keeps its flat text ([`Letters::cover`]).
use crate::fe3d::{self, Fe3dMaterial};
use crate::garage_menu::{FocusArt, FocusCue};
use crate::osd_scene::{self, OsdDisplay};
use crate::track_grade::overlay::Overlay;
use crate::results_art::{BUNDLE, CUBES, PACKAGES, PARAMS};
use bevy::camera::{RenderTarget, visibility::RenderLayers};
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureFormat};
use bevy::ui::{ComputedNode, UiGlobalTransform, UiSystems};
use bevy::ui_render::prelude::MaterialNode;
use grid_formats::{game_fs, osd, osd_glyph, pssg, texture};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

/// The render layer of the letters, used by nothing else.
const LAYER: usize = 48;
/// How far the faces of the entries stand from the camera. [D] `pause_root` is
/// at scale 4, and the event of the paused view (0x597430; `chase_close_back`
/// for the view a race starts in) leaves its menus 52.596 before the camera
/// (`Anim!96`); the letters stand `depth` 7 times 0.27 em in front of that.
const DISTANCE: f32 = 4. * (52.596 - 7. * 0.27);
/// The height of the capitals, in em.
const CAPITALS: f32 = 0.67;
/// The lens in the menu, vertical. [D] 0x4EDA90 takes the place of the menu's
/// camera (`camera1`) but not its lens: that stays the paused view's, 52
/// degrees for `chase_close` (`cars/*/cameras.xml`).
const FOV_DEGREES: f32 = 52.;
/// The gap between two words, in em; the fonts have no space. [M] 0.26 and
/// 0.29 in the original's pause menu at 2560x1440.
const SPACE: f32 = 0.28;
/// The glyphs whose nodes give the two styles.
const HEADING: &str = "in_game_5_button_root";
const ENTRY: &str = "in_game_button_root";

/// The light: the game has it for letters that go through the race's final
/// merge with the picture (`update_lighting_pause`), and a second zone,
/// `default_notonemap`, for a race whose pause has another merge
/// (`update_lighting_pause_dark`) [D].
const ZONE: &str = "default";
/// The race's exposure for the letters. [D] The merge's exposure is
/// `clamp(luminance, luminance_min, luminance_max) / luminance`, so 1 for
/// every picture between the two (San Francisco: 0.445 to 0.838).
const EXPOSURE: f32 = 1.;

/// The size of a garage page's letters in the game's units, times their file's.
const GARAGE_LETTERS: f32 = 3.;

/// How a word looks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Style {
    #[default]
    Heading,
    Entry,
}

/// On a UI text node: what is written there in metal; empty for nothing.
#[derive(Component, Clone, Debug, Default, PartialEq)]
#[require(CastArea)]
pub struct Cast {
    pub text: String,
    pub style: Style,
    /// The height of the letters' em, in 1/720 of the window's height.
    pub em: f32,
    /// The widest the word may be, in the same unit; longer ones are fitted
    /// as the original does (headings smaller, entries narrower).
    pub room: f32,
    pub chosen: bool,
    /// An entry that cannot be used.
    pub dim: bool,
}

/// Where the word of a [`Cast`] is drawn, in physical pixels.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct CastArea(pub Option<Rect>);

/// On a page's root node: the letters of its [`Cast`] nodes are drawn there.
#[derive(Component)]
pub struct Ground;

struct Word {
    layout: osd::TextLayout,
    bounds: [f32; 6],
    material: osd::Material,
    family: u32,
}

struct Prepared {
    /// Heading, entry.
    words: [Word; 2],
    fonts: [osd_scene::Font; 2],
    images: HashMap<String, Image>,
    cubes: [Image; 2],
    focus: FocusArt,
    lights: fe3d::Lights,
}

fn prepare(root: &Path) -> Result<Prepared, String> {
    let read = |p: &str| game_fs::read(root.join(p)).map_err(|e| format!("{p}: {e}"));
    let package = PACKAGES[0];
    let bytes = read(package)?;
    let tree = pssg::read_tree(&bytes).map_err(|e| format!("{package}: {e}"))?;
    let scene = osd::read_scene(&tree).map_err(|e| format!("{package}: {e}"))?;
    let word = |glyph: &str, name: &str| -> Result<Word, String> {
        let at = scene.node(glyph).ok_or_else(|| format!("no {glyph}"))?;
        osd_glyph::expand(&[&scene], 0, at)
            .iter()
            .map(|p| &scene.nodes[p.node])
            .find(|n| n.name() == name && n.text.is_some() && n.render.is_some())
            .and_then(|n| {
                let material = scene.materials[n.render.as_ref()?.material].clone();
                let family = fe3d::family(&material.effect)?;
                Some(Word { layout: n.text.clone()?, bounds: n.bounds, material, family })
            })
            .ok_or_else(|| format!("no {name} in {glyph}"))
    };
    let words = [word(HEADING, "text=title")?, word(ENTRY, "text=header")?];
    let gadget = scene.node(ENTRY).ok_or("no entry gadget")?;
    let animations = scene.root_animations(&tree, gadget).map_err(|e| e.to_string())?;
    let focus = animations
        .into_iter()
        .find(|a| a.event("activate").is_some())
        .ok_or("no entry focus animation")
        .and_then(|a| FocusArt::read(a).map_err(|_| "entry focus animation without its channels"))?;
    let font = |name: &str| -> Result<osd_scene::Font, String> {
        let bytes = read(&format!("frontend/fonts/{name}.PSSG")).or_else(|_| read(&format!("frontend/fonts/{name}.pssg")))?;
        let tree = pssg::read_tree(&bytes).map_err(|e| format!("{name}: {e}"))?;
        Ok(osd_scene::font(osd::read_font(&tree).map_err(|e| format!("{name}: {e}"))?).with_space(SPACE))
    };
    let fonts = [font(&words[0].layout.font)?, font(&words[1].layout.font)?];
    let bundle_bytes = read(BUNDLE)?;
    let bundle = pssg::read_tree(&bundle_bytes).map_err(|e| format!("{BUNDLE}: {e}"))?;
    let names: Vec<&[u8]> =
        words.iter().filter_map(|w| w.material.texture("TDirt1")).map(str::as_bytes).collect();
    let mut images = HashMap::new();
    for t in texture::read_named(&bundle, &names).map_err(|e| format!("{BUNDLE}: {e}"))? {
        images.insert(String::from_utf8_lossy(t.id).into_owned(), crate::results_art::bundle_image(&bundle, &t)?);
    }
    let (cubes, _) = osd_scene::cubes(&read, &[(CUBES, ["env_soft.dds", "env_sharp.dds"])])?;
    let xml = String::from_utf8_lossy(&read(PARAMS)?).into_owned();
    let lights = fe3d::Lights::read(&xml, "ingame", Some(ZONE)).ok_or("no in-game lights")?;
    Ok(Prepared { words, fonts, images, cubes, focus, lights })
}

#[derive(Resource)]
struct Loading(Arc<Mutex<Option<Result<Prepared, String>>>>);

/// One word on the screen.
struct Drawn {
    mesh: Entity,
    material: Handle<Fe3dMaterial>,
    /// What the mesh spells, in which style and with how much room.
    spelled: (String, Style, u32),
    focus: Option<FocusCue>,
    seen: bool,
}

/// The letters, once the game's files are read.
#[derive(Resource)]
pub struct Letters {
    words: [Word; 2],
    fonts: [osd_scene::Font; 2],
    materials: [Fe3dMaterial; 2],
    focus: FocusArt,
    lights: fe3d::Lights,
    pulse: fe3d::Pulse,
    camera: Entity,
    image: Handle<Image>,
    display: Handle<OsdDisplay>,
    size: UVec2,
    drawn: HashMap<Entity, Drawn>,
    rest: Rest,
}

/// A glow that shows: the clip of an entry that is not chosen ends at 6e-12.
const SEEN_GLOW: f32 = 1e-4;

/// The letters are a whole 3D view of their own. They stand still on most
/// pages, so the finished picture stays and the camera rests until something
/// about them changes.
#[derive(Clone, Copy, Debug, Default)]
struct Rest {
    /// When the letters last changed, and when they are drawn next.
    changed: f32,
    next: f32,
}

impl Rest {
    /// Whether the letters are drawn in the frame at `now`: while they change
    /// and one second longer, then once a second and later every five, for a
    /// pipeline or texture that was still on its way.
    fn draws(&mut self, now: f32, moved: bool) -> bool {
        if moved {
            self.changed = now;
        }
        let still = now - self.changed;
        let due = still < 1. || now >= self.next;
        if due {
            self.next = now + if still < 10. { 1. } else { 5. };
        }
        due
    }
}

impl Letters {
    /// Whether the fonts have every character of `text`.
    pub fn cover(&self, style: Style, text: &str) -> bool {
        self.fonts[style as usize].covers(&text.to_uppercase())
    }
}

/// Reads the letters in the background; the pages write flat text until then.
pub fn install(app: &mut App, root: &Path) {
    // The screens' own tests have no renderer.
    if app.world().contains_resource::<Loading>()
        || !app.world().contains_resource::<Assets<Mesh>>()
        || !app.is_plugin_added::<bevy::ui_render::UiRenderPlugin>()
    {
        return;
    }
    fe3d::plugin(app);
    osd_scene::display_plugin(app);
    let slot = Arc::new(Mutex::new(None));
    let (fill, root) = (slot.clone(), root.to_path_buf());
    std::thread::spawn(move || {
        let result = prepare(&root);
        if let Ok(mut s) = fill.lock() {
            *s = Some(result);
        }
    });
    app.insert_resource(Loading(slot)).init_resource::<Place>().add_systems(Update, spawn).add_systems(
        PostUpdate,
        (place, draw)
            .chain()
            .after(UiSystems::Layout)
            .after(crate::text_layers::TextLayers)
            .before(bevy::transform::TransformSystems::Propagate)
            .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate)
            .before(bevy::asset::AssetEventSystems),
    );
}

fn spawn(
    mut commands: Commands,
    loading: Res<Loading>,
    letters: Option<Res<Letters>>,
    mut images: ResMut<Assets<Image>>,
    mut displays: ResMut<Assets<OsdDisplay>>,
) {
    if letters.is_some() {
        return;
    }
    let Some(result) = loading.0.lock().ok().and_then(|mut s| s.take()) else {
        return;
    };
    let p = match result {
        Ok(p) => p,
        Err(e) => {
            log_line!("metal_letters version=1 loaded=false error={e:?}");
            return;
        }
    };
    let white = images.add(crate::results_art::white());
    let [soft, sharp] = p.cubes.map(|c| images.add(c));
    let named: HashMap<_, _> = p.images.into_iter().map(|(k, v)| (k, images.add(v))).collect();
    let materials = [0, 1].map(|i| {
        let m = &p.words[i].material;
        Fe3dMaterial {
            two_sided: false,
            cull_back_faces: true,
            solid: true,
            sort_bias: 0.,
            reflection: if m.texture("TR1") == Some("reflection_sharp.dds") { sharp.clone() } else { soft.clone() },
            dirt: m.texture("TDirt1").and_then(|t| named.get(t)).cloned().unwrap_or_else(|| white.clone()),
            pattern: white.clone(),
            diffuse: white.clone(),
            values: fe3d::values(m).expect("known front-end family"),
            constants: p.lights.constants(None, None, 0.),
        }
    });
    let image = images.add(Image::new_target_texture(16, 16, TextureFormat::Rgba8UnormSrgb, None));
    let display = displays.add(OsdDisplay::new(image.clone()));
    let camera = commands
        .spawn((
            LettersCamera,
            Camera3d::default(),
            Camera { order: -17, is_active: false, clear_color: ClearColorConfig::Custom(Color::NONE), ..default() },
            RenderTarget::Image(image.clone().into()),
            Projection::Perspective(PerspectiveProjection {
                fov: FOV_DEGREES.to_radians(),
                near: 1.,
                far: 1000.,
                aspect_ratio: 16. / 9.,
                ..default()
            }),
            Transform::default(),
            Tonemapping::None,
            if cfg!(target_os = "android") { Msaa::Off } else { Msaa::Sample4 },
            RenderLayers::layer(LAYER),
        ))
        .id();
    log_line!("metal_letters version=1 loaded=true textures={}", named.len());
    commands.insert_resource(Letters {
        words: p.words,
        fonts: p.fonts,
        materials,
        focus: p.focus,
        lights: p.lights,
        pulse: fe3d::Pulse::default(),
        camera,
        image,
        display,
        size: UVec2::ZERO,
        drawn: HashMap::new(),
        rest: Rest::default(),
    });
}

/// World units per unit of the page (1/720 of the window's height) at the
/// menus' distance.
fn unit() -> f32 {
    2. * (FOV_DEGREES.to_radians() * 0.5).tan() * DISTANCE / 720.
}

/// Where a word's origin (its left end on the baseline) stands, in page units
/// from the window's centre, y up, and the scale of its glyph units.
///
/// The original moves a letter forward by its own thickness, so its face is
/// `face` units in front of the page's plane; here the face is at [`DISTANCE`].
fn stand(left: f32, baseline: f32, scale: f32, face: f32) -> Transform {
    let at = Vec3::new(left * unit(), baseline * unit(), -DISTANCE - face * scale);
    Transform::from_translation(at).with_scale(Vec3::splat(scale))
}

type Pages<'w, 's> = Query<
    'w,
    's,
    (Option<&'static Visibility>, Option<&'static Node>, Option<&'static ChildOf>),
    (Without<LettersMesh>, Without<LettersPicture>),
>;

/// The camera that sees only the letters; it needs no sun shadows.
#[derive(Component)]
pub(crate) struct LettersCamera;

/// Marks the page's node that shows the letters over the finished picture.
#[derive(Component)]
struct LettersPicture;

/// Marks the meshes, whose own transforms and visibility this module writes.
#[derive(Component)]
struct LettersMesh;

fn open(pages: &Pages, entity: Entity) -> bool {
    let mut at = Some(entity);
    while let Some((visibility, node, parent)) = at.and_then(|e| pages.get(e).ok()) {
        if node.is_some_and(|n| n.display == Display::None) {
            return false;
        }
        match visibility {
            Some(Visibility::Hidden) => return false,
            Some(Visibility::Visible) => return true,
            _ => {}
        }
        at = parent.map(ChildOf::parent);
    }
    true
}

/// Whether a text is written in metal now.
fn written(cast: &Cast, node: &ComputedNode, pages: &Pages, entity: Entity) -> bool {
    !cast.text.is_empty() && !node.is_empty() && open(pages, entity)
}

/// Where the letters of this frame go.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
enum Place {
    /// Nothing is written: the last picture must not stay on the screen.
    #[default]
    Nowhere,
    /// Into the race's scene before its final merge, as in the original.
    Scene,
    /// Over the finished picture: outside a race, and on a page with a veil
    /// over the race.
    Page,
}

fn place(
    mut place: ResMut<Place>,
    casts: Query<(Entity, &Cast, &ComputedNode)>,
    pages: Pages,
    grounds: Query<(Entity, &BackgroundColor), With<Ground>>,
    viewer: Query<(), (With<crate::ViewerCamera>, With<crate::track_grade::TrackGrade>)>,
    overlay: Option<Res<Overlay>>,
    mut pictures: Query<&mut Visibility, With<LettersPicture>>,
) {
    let next = if !casts.iter().any(|(entity, cast, node)| written(cast, node, &pages, entity)) {
        Place::Nowhere
    } else if overlay.is_some()
        && !viewer.is_empty()
        && !grounds.iter().any(|(root, ground)| ground.0.alpha() > 0. && open(&pages, root))
    {
        Place::Scene
    } else {
        Place::Page
    };
    place.set_if_neq(next);
    for mut picture in &mut pictures {
        picture.set_if_neq(if next == Place::Page { Visibility::Inherited } else { Visibility::Hidden });
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn draw(
    mut commands: Commands,
    letters: Option<ResMut<Letters>>,
    time: Res<Time<Real>>,
    mut casts: Query<(Entity, &Cast, &mut CastArea, &ComputedNode, &UiGlobalTransform)>,
    pages: Pages,
    grounds: Query<(Entity, Option<&Children>), With<Ground>>,
    pictures: Query<(), With<LettersPicture>>,
    (place, scene, air, garage): (
        Res<Place>,
        Option<Res<crate::car_reflections::SceneryEnvironment>>,
        Option<Res<crate::garage_menu::Air>>,
        Option<Res<crate::garage_world::GarageCamera>>,
    ),
    viewer: Query<(&Camera, Option<&crate::track_grade::TrackGrade>, &GlobalTransform), With<crate::ViewerCamera>>,
    ui: Query<&Camera, (With<IsDefaultUiCamera>, Without<crate::ViewerCamera>)>,
    mut cameras: Query<(&mut Camera, &mut Projection), (Without<crate::ViewerCamera>, Without<IsDefaultUiCamera>)>,
    mut placed: Query<(&mut Transform, &mut Visibility, &mut Mesh3d), With<LettersMesh>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<Fe3dMaterial>>,
    (mut images, mut displays): (ResMut<Assets<Image>>, ResMut<Assets<OsdDisplay>>),
    overlay: Option<ResMut<Overlay>>,
) {
    let Some(mut letters) = letters else {
        return;
    };
    let letters = &mut *letters;
    let graded = viewer.iter().find_map(|v| v.1);
    let in_scene = *place == Place::Scene;
    for (root, children) in &grounds {
        if !children.is_some_and(|c| c.iter().any(|c| pictures.contains(c))) {
            let picture = (
                Node { position_type: PositionType::Absolute, width: percent(100.), height: percent(100.), ..default() },
                MaterialNode(letters.display.clone()),
                LettersPicture,
                Pickable::IGNORE,
                ChildOf(root),
            );
            commands.spawn(picture);
        }
    }
    let Some(size) = ui.iter().chain(viewer.iter().map(|v| v.0)).find_map(Camera::physical_target_size).filter(|s| s.x > 0 && s.y > 0) else {
        return;
    };
    let now = time.elapsed_secs();
    letters.pulse.advance(time.delta_secs(), letters.lights.g_rate);
    // Outside a race a page stands in the garage: its zone's lights and room.
    // The lights stand in the room; the letters' own camera never turns, so
    // the room is turned around it.
    let air = air.as_ref().zip(garage.as_ref()).filter(|_| graded.is_none());
    let lights = air.and_then(|(air, garage)| air.lights.get(&garage.zone())).copied().unwrap_or(letters.lights);
    let room = air.and_then(|_| viewer.iter().next()).map(|v| Mat4::from_quat(v.2.rotation().inverse()));
    let mut constants = lights.constants(room.as_ref(), None, 0.);
    // The pulse is seen in glowing letters only (`fe3d.wgsl`, GlowAmount).
    let pulse = lights.constants(None, None, letters.pulse.value(letters.lights.g_swing)).glowdirtpattern;
    constants.letters.y = 1.;
    // Over a finished race picture they get its colour balance here. Outside
    // a race there is none.
    if let Some((balance, tint)) = graded.filter(|_| !in_scene).map(|grade| grade.overlay_balance()) {
        constants.grade = balance.extend(EXPOSURE);
        constants.grade_tint = tint.extend(0.);
    }
    // In a race the letters mirror the track's own map (`static_env_map`), as
    // the front end's reflection mode 3 does [D 0x4DCFA0]; else the stored one.
    // The pause world stands before the race's camera, turned with it
    // [D `MovePauseWorldToCamera`, 0x4DCDF0].
    let track = scene.map(|s| s.0.clone());
    let scene = track.clone().or_else(|| air.map(|(air, _)| air.mirror.clone()));
    if scene.is_some() {
        constants.letters.x = f32::from(u8::from(track.is_some()));
        constants.turn = viewer.iter().next().map_or(Quat::IDENTITY, |v| v.2.rotation()).into();
    }
    let centre = size.as_vec2() * 0.5;
    let page = 720. / size.y as f32;
    for word in letters.drawn.values_mut() {
        word.seen = false;
    }
    let (mut any, mut moved) = (false, false);
    for (entity, cast, mut area, node, at) in &mut casts {
        if !written(cast, node, &pages, entity) {
            area.set_if_neq(CastArea(None));
            continue;
        }
        any = true;
        let style = cast.style as usize;
        let word = &letters.words[style];
        // The layout's em, in glyph units, comes out `em` high on the page.
        let scale = cast.em * unit() / word.layout.height;
        let room = cast.room * unit() / scale;
        let spelled = (cast.text.clone(), cast.style, room.to_bits());
        let mut bounds = word.bounds;
        bounds[3] = bounds[0] + room;
        let shape = |meshes: &mut Assets<Mesh>| {
            let glyphs = osd_scene::text_mesh(&letters.fonts[style], &cast.text, &word.layout, &bounds);
            meshes.add(fe3d::mesh(&glyphs, &bounds, word.family))
        };
        // A heading stands on its box, as it does when it is fitted to the
        // room; an entry's capitals are in the middle of theirs.
        let half = node.size() * 0.5;
        let corner = (at.transform_point2(Vec2::ZERO) + Vec2::new(-half.x, half.y) - centre) * page;
        let raise = match cast.style {
            Style::Heading => 0.,
            Style::Entry => (node.size().y * page - CAPITALS * cast.em) * 0.5,
        };
        let (baseline, fitted) = osd_scene::text_baseline(&letters.fonts[style], &cast.text, &word.layout, &bounds);
        let mut transform = stand(corner.x, raise - corner.y, scale, osd_scene::text_face(&letters.fonts[style], &cast.text, &word.layout, &bounds));
        transform.translation.y -= baseline * scale;
        // Where the letters are, for the check of the text boxes.
        let [_, width] = osd_scene::text_span(&letters.fonts[style], &cast.text, &word.layout, &bounds);
        let on_page = |v: f32| v * scale / unit() / page;
        let foot = centre + Vec2::new(corner.x, corner.y - raise) / page;
        let written = Rect::from_corners(foot, foot + Vec2::new(on_page(width), -on_page(CAPITALS * fitted)));
        area.set_if_neq(CastArea(Some(written)));
        let drawn = letters.drawn.entry(entity).or_insert_with(|| {
            moved = true;
            let material = materials.add(letters.materials[style].clone());
            let mesh = commands
                .spawn((
                    LettersMesh,
                    Mesh3d(shape(&mut meshes)),
                    MeshMaterial3d(material.clone()),
                    transform,
                    Visibility::Visible,
                    RenderLayers::layer(LAYER),
                    bevy::camera::visibility::NoFrustumCulling,
                ))
                .id();
            Drawn { mesh, material, spelled: spelled.clone(), focus: None, seen: true }
        });
        drawn.seen = true;
        let mut colour = letters.materials[style].values.colour;
        let mut glow = letters.materials[style].values.a.x;
        if cast.style == Style::Entry {
            let focus = &letters.focus;
            let frame = focus.frame(&mut drawn.focus, cast.chosen, now);
            transform.translation += (FocusArt::xyz(&focus.header, frame) - FocusArt::xyz(&focus.header, focus.default)) * scale;
            colour = FocusArt::xyz(&focus.diffuse, frame).extend(colour.w);
            glow = focus.glow.sample(frame);
        }
        if cast.dim {
            colour = (colour.truncate() * 0.35).extend(colour.w);
        }
        let values = {
            let mut values = letters.materials[style].values;
            values.colour = colour;
            values.a.x = glow;
            values
        };
        let mut constants = constants;
        if air.is_some() {
            // In the garage the scuffs are seen: a page's letters stand there
            // three times their file's size, as the menus' do.
            constants.letters.y = 0.;
            constants.letters.z = GARAGE_LETTERS / scale;
        }
        if glow > SEEN_GLOW {
            constants.glowdirtpattern = pulse;
        }
        if materials.get(&drawn.material).is_some_and(|m| m.values != values || m.constants != constants)
            && let Some(mut material) = materials.get_mut(&drawn.material)
        {
            moved = true;
            if let Some(scene) = &scene
                && material.reflection != *scene
            {
                material.reflection = scene.clone();
            }
            material.values = values;
            material.constants = constants;
        }
        // Not there yet in the frame it is spawned.
        if let Ok((mut to, mut visibility, mut mesh)) = placed.get_mut(drawn.mesh) {
            moved |= to.set_if_neq(transform);
            moved |= visibility.set_if_neq(Visibility::Visible);
            if drawn.spelled != spelled {
                moved = true;
                mesh.0 = shape(&mut meshes);
                drawn.spelled = spelled;
            }
        }
    }
    for word in letters.drawn.values_mut().filter(|w| !w.seen) {
        word.focus = None;
        if let Ok((_, mut visibility, _)) = placed.get_mut(word.mesh) {
            moved |= visibility.set_if_neq(Visibility::Hidden);
        }
    }
    if let Some(mut overlay) = overlay {
        overlay.set_if_neq(Overlay((any && in_scene).then(|| letters.image.clone())));
    }
    if let Ok((mut camera, mut projection)) = cameras.get_mut(letters.camera) {
        moved |= letters.size != size;
        let draws = any && letters.rest.draws(now, moved);
        if camera.is_active != draws {
            camera.is_active = draws;
        }
        let aspect = size.x as f32 / size.y as f32;
        if let Projection::Perspective(p) = projection.bypass_change_detection()
            && p.aspect_ratio != aspect
        {
            p.aspect_ratio = aspect;
            projection.set_changed();
        }
    }
    if any && letters.size != size {
        letters.size = size;
        if let Some(mut image) = images.get_mut(&letters.image) {
            image.resize(Extent3d { width: size.x, height: size.y, depth_or_array_layers: 1 });
        }
        // A UI material rebuilds its bind group only when it changes (F737).
        if let Some(mut display) = displays.get_mut(&letters.display) {
            display.touch();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The original's entries start at -105.3 [D], a fifth of a 16:9 window
    /// from its left edge, and two rows are 24 units apart [D]: 131.7 pixels
    /// in its picture of 1080 lines [M]. Its letters are as deep as `depth`
    /// says; there the side of the first one is 21 pixels wide [M].
    #[test]
    fn a_word_stands_where_the_original_has_it() {
        let t = stand(-383., 0., 15.2 / 3.8, 0.27 * 7.);
        assert!((t.translation.x + 105.3).abs() < 0.3, "{}", t.translation.x);
        assert!((24. / unit() * 1.5 - 131.7).abs() < 1., "{}", 24. / unit() * 1.5);
        assert!((t.transform_point(Vec3::new(0., 0., 0.27 * 7.)).z + DISTANCE).abs() < 1e-3);
        let back = t.transform_point(Vec3::ZERO);
        let side = 383. * 1.5 * (1. - DISTANCE / -back.z);
        assert!((side - 21.).abs() < 1., "{side}");
    }

    /// Bevy panics here when two queries of the system want the same data.
    #[test]
    fn the_drawing_system_has_no_conflicting_queries() {
        IntoSystem::into_system(draw).initialize(&mut World::new());
    }

    /// The garage's menus keep the panel open for its button hints without a
    /// word in metal. The last page's heading stayed on the screen there.
    #[test]
    fn the_last_words_go_when_a_page_without_metal_follows() {
        let mut app = App::new();
        app.init_resource::<Place>().add_systems(Update, place);
        let world = app.world_mut();
        let root = world.spawn((Ground, Node::default(), BackgroundColor(Color::NONE))).id();
        let picture = world.spawn((LettersPicture, Node::default(), ChildOf(root))).id();
        let laid = ComputedNode { size: Vec2::new(300., 40.), ..default() };
        let word = world.spawn((Cast { text: "MY TEAM".into(), ..default() }, Node::default(), laid, ChildOf(root))).id();
        let shows = |app: &mut App| {
            app.update();
            (*app.world().get::<Visibility>(picture).unwrap(), *app.world().resource::<Place>())
        };
        assert_eq!(shows(&mut app), (Visibility::Inherited, Place::Page));
        app.world_mut().get_mut::<Cast>(word).unwrap().text.clear();
        assert_eq!(shows(&mut app), (Visibility::Hidden, Place::Nowhere));
        app.world_mut().get_mut::<Cast>(word).unwrap().text = "OPTIONS".into();
        assert_eq!(shows(&mut app), (Visibility::Inherited, Place::Page));
        app.world_mut().get_mut::<Node>(root).unwrap().display = Display::None;
        assert_eq!(shows(&mut app), (Visibility::Hidden, Place::Nowhere));
    }

    #[test]
    fn letters_that_stand_still_are_not_drawn_again() {
        let mut rest = Rest::default();
        let mut count = |from: u32, to: u32, moves: fn(u32) -> bool| (from..to).filter(|&i| rest.draws(i as f32 / 60., moves(i))).count();
        // A page opens at 10 s and stands still.
        assert!((60..=62).contains(&count(600, 660, |i| i == 600)));
        assert!((4..=6).contains(&count(660, 960, |_| false)), "once a second");
        count(960, 1260, |_| false);
        assert!((1..=3).contains(&count(1260, 1860, |_| false)), "every five");
        assert_eq!(count(1860, 1920, |_| true), 60, "the glow of a chosen entry");
        assert_eq!(count(1920, 1921, |_| false), 1);
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT purchased source"]
    fn the_shipped_letters_load_and_the_chosen_entry_turns_gold() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let p = prepare(&root).unwrap();
        assert_eq!(p.words.each_ref().map(|w| w.layout.font.as_str()), ["microgramma2", "microgramma1"]);
        assert_eq!(p.words.each_ref().map(|w| w.layout.height), [7., 3.8]);
        assert_eq!(p.words.each_ref().map(|w| w.layout.depth), [10., 7.]);
        for (font, text) in [(&p.fonts[0], "PC SETTINGS: 0-9"), (&p.fonts[1], "RETIRE FROM RACE?")] {
            assert!(font.covers(text), "{text}");
        }
        let held = |event: &osd::Event| event.at(p.focus.default, 5.).0;
        // Only a chosen entry glows and pulses.
        let glow = |event: &osd::Event| p.focus.glow.sample(held(event));
        let heading = fe3d::values(&p.words[0].material).unwrap().a.x;
        assert!(heading < SEEN_GLOW && glow(&p.focus.deactivate) < SEEN_GLOW && glow(&p.focus.activate) > 0.01);
        let gold = FocusArt::xyz(&p.focus.diffuse, held(&p.focus.activate));
        let steel = FocusArt::xyz(&p.focus.diffuse, held(&p.focus.deactivate));
        assert!(gold.x > 1.5 * gold.z && gold.x > steel.x, "{gold} {steel}");
        assert!((steel.x - steel.z).abs() < 0.02, "{steel}");
    }
}
