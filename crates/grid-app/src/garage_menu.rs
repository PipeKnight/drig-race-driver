//! The PC Main and GRID World glyphs, mounted in the authored garage.

use bevy::{asset::RenderAssetUsages, prelude::*, render::render_resource::TextureFormat};
use grid_formats::{binxml, game_fs, osd, osd_glyph, pssg, texture};
use std::{collections::HashMap, error::Error, path::Path};

use crate::{
    fe3d,
    garage_world::{GarageCamera, GarageCameraUpdate},
    osd_scene,
    pause_menu::Labels,
};

const MENUS: [(u8, &str); 2] = [(1, "g_main"), (2, "career_menu")];
const PERSISTENT: &str = "frontend/fePersistentDatabase.pssg";
const BUNDLE: &str = "frontend/b_persistent.pssg";

type MenuResult<T> = Result<T, Box<dyn Error>>;

struct Button {
    item: String,
    link: String,
}

struct Definition {
    glyph: String,
    buttons: Vec<Button>,
    labels: HashMap<(String, String), String>,
}

fn definition(states: &binxml::Document<'_>, id: &str) -> MenuResult<Definition> {
    fn attr<'a>(element: &binxml::Element<'a>, name: &str) -> Option<&'a str> {
        element
            .attributes
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| *value)
    }

    let (screen, element) = states
        .elements
        .iter()
        .enumerate()
        .find(|(_, e)| {
            attr(e, "id") == Some(id)
                && attr(e, "platform")
                    .is_none_or(|platforms| platforms.split(',').any(|p| p.trim() == "PC"))
        })
        .ok_or_else(|| format!("no PC screen {id}"))?;
    let glyph = attr(element, "glyph")
        .ok_or("garage screen without glyph")?
        .to_owned();
    let mut buttons = HashMap::new();
    let mut labels = HashMap::new();
    let mut order = None;
    for (index, item) in states
        .elements
        .iter()
        .enumerate()
        .filter(|(_, e)| e.parent == Some(screen))
    {
        if item.name == "itemflow" {
            order = item.value;
        }
        let Some(name) = attr(item, "id").filter(|_| item.name == "Item") else {
            continue;
        };
        for binding in states.elements.iter().filter(|e| e.parent == Some(index)) {
            match binding.name {
                "IBSelectableSimple" => {
                    if let Some(link) = attr(binding, "link") {
                        buttons.insert(name, link);
                    }
                }
                "IBTextStatic" => {
                    if let Some(label) = attr(binding, "string") {
                        labels.insert(
                            (
                                name.to_owned(),
                                attr(binding, "text_glyph").unwrap_or(name).to_owned(),
                            ),
                            label.to_owned(),
                        );
                    }
                }
                _ => {}
            }
        }
    }
    let buttons: Vec<_> = order
        .ok_or("garage menu has no itemflow")?
        .split_whitespace()
        .filter_map(|item| {
            buttons.get(item).map(|&link| Button {
                item: item.to_owned(),
                link: link.to_owned(),
            })
        })
        .collect();
    if buttons.is_empty() {
        return Err(format!("garage menu {id} has no selectable items").into());
    }
    Ok(Definition {
        glyph,
        labels,
        buttons,
    })
}

/// `garage_fill_target_zones`: the authored name wins; a mapped magnet can
/// be cloned from zone 1 under the destination's own `magnets` transform.
fn mount(
    scene: &osd::Scene<'_>,
    room: usize,
    zone: u8,
    glyph: &str,
    common: &str,
) -> MenuResult<Mat4> {
    let group = common
        .split("<screen_placement ")
        .skip(1)
        .find_map(|block| {
            let (tag, body) = block.split_once('>')?;
            tag.contains("id=\"garage\"")
                .then_some(body.split_once("</screen_placement>")?.0)
        })
        .ok_or("no garage screen placement group")?;
    let needle = format!("name=\"{glyph}\"");
    let mapped = group
        .split("<screen ")
        .skip(1)
        .filter_map(|part| part.split_once("/>").map(|(tag, _)| tag))
        .find(|tag| tag.contains(&needle))
        .and_then(|tag| {
            tag.split_once("placement=\"")?
                .1
                .split_once('"')
                .map(|(value, _)| value)
        })
        .unwrap_or(glyph);
    let list = |zone| {
        let target = scene.node_in(room, &format!("target=zone_{zone:02}"))?;
        scene.node_in(target, "null=magnets")
    };
    let destination = list(zone).ok_or_else(|| format!("garage zone {zone} has no magnets"))?;
    let magnet = |group, name| scene.node_in(group, &format!("magnet={name}"));
    let template = magnet(destination, glyph)
        .or_else(|| magnet(destination, mapped))
        .or_else(|| list(1).and_then(|group| magnet(group, mapped)))
        .ok_or_else(|| format!("no magnet for {glyph} in garage zone {zone}"))?;
    Ok(
        Mat4::from_scale(Vec3::splat(crate::garage_world::TRACK_SCALE))
            * Mat4::from_cols_array(&scene.world(destination))
            * Mat4::from_cols_array(&scene.nodes[template].local),
    )
}

struct Text {
    mesh: Mesh,
    shape: Mat4,
    material: usize,
    button: Option<usize>,
    focus_parent: Option<Mat4>,
}

/// Shared focus events of the authored `main_menu_button` gadget.
struct FocusArt {
    default: f32,
    activate: osd::Event,
    deactivate: osd::Event,
    header: [osd::Curve; 3],
    diffuse: [osd::Curve; 3],
    glow: osd::Curve,
}

impl FocusArt {
    fn read(animation: &osd::Animation) -> MenuResult<Self> {
        let channel = |name| animation.channels.iter().find(|channel| channel.target == name)
            .map(|channel| channel.components.as_slice())
            .ok_or_else(|| format!("no garage focus channel {name}"));
        let xyz = |name| {
            let [x, y, z, ..] = channel(name)? else { return Err(format!("invalid garage focus channel {name}")); };
            Ok([x.clone(), y.clone(), z.clone()])
        };
        Ok(Self {
            default: animation.default_frame,
            activate: animation.event("activate").ok_or("no garage activate event")?.clone(),
            deactivate: animation.event("deactivate").ok_or("no garage deactivate event")?.clone(),
            header: xyz("text=header")?,
            diffuse: xyz("matinst=main_menu_text#DiffuseColour")?,
            glow: channel("matinst=main_menu_text#GlowAmount")?.first()
                .ok_or("no garage focus glow curve")?.clone(),
        })
    }

    fn xyz(curves: &[osd::Curve; 3], frame: f32) -> Vec3 {
        Vec3::from_array(curves.each_ref().map(|curve| curve.sample(frame)))
    }

    fn frame(&self, cue: &mut Option<FocusCue>, selected: bool, now: f32) -> f32 {
        let frame = cue.map_or(self.default, |cue| {
            let event = if cue.selected { &self.activate } else { &self.deactivate };
            event.at(cue.from, now - cue.started).0
        });
        if selected != cue.is_some_and(|cue| cue.selected) {
            *cue = Some(FocusCue { selected, from: frame, started: now });
        }
        frame
    }
}

#[derive(Clone, Copy)]
struct FocusCue {
    selected: bool,
    from: f32,
    started: f32,
}

struct Screen {
    zone: u8,
    mount: Mat4,
    slide: osd::Channel,
    enter: osd::Event,
    exit: osd::Event,
    default_frame: f32,
    lights: fe3d::Lights,
    buttons: Vec<Button>,
    selection: usize,
    texts: Vec<Text>,
}

struct Prepared {
    screens: Vec<Screen>,
    materials: Vec<osd::Material>,
    images: HashMap<String, Image>,
    reflection: Image,
    focus: FocusArt,
}

fn prepare(path: &Path, room_name: &str, labels: &Labels) -> MenuResult<Prepared> {
    let read = |file: &str| game_fs::read(path.join(file));
    let source_bytes = read(crate::garage_world::DATABASE)?;
    let source_tree = pssg::read_tree(&source_bytes)?;
    let source = osd::read_scene(&source_tree)?;
    let persistent_bytes = read(PERSISTENT)?;
    let persistent_tree = pssg::read_tree(&persistent_bytes)?;
    let persistent = osd::read_scene(&persistent_tree)?;
    let button = persistent.node("main_menu_button_root").ok_or("no menu button gadget")?;
    let animations = persistent.root_animations(&persistent_tree, button)?;
    let focus = FocusArt::read(animations.into_iter().find(|animation| animation.event("activate").is_some())
        .ok_or("no garage button focus animation")?)?;
    let scenes = [&source, &persistent];
    let room = source
        .node(&format!("{room_name}_root"))
        .ok_or("garage room root absent")?;
    let state_bytes = read("system/states.bin")?;
    let states = binxml::read(&state_bytes)?;
    let common = game_fs::read_to_string(path.join("frontend/persistentdatacommon.xml"))?;
    let params = game_fs::read_to_string(path.join("frontend/fe_paramcontrol.xml"))?;
    let mut fonts = HashMap::new();
    let mut screens = Vec::new();
    let mut materials = Vec::new();
    let mut material_indices = HashMap::new();
    for (zone, id) in MENUS {
        let definition = definition(&states, id)?;
        let glyph_root = source
            .node(&format!("{}_root", definition.glyph))
            .ok_or_else(|| format!("no {} root", definition.glyph))?;
        let world_mount = mount(&source, room, zone, &definition.glyph, &common)?;
        let animations = source.root_animations(&source_tree, glyph_root)?;
        let [animation] = animations.as_slice() else {
            return Err(format!("{id} expected one animation").into());
        };
        let slide = animation
            .channels
            .iter()
            .find(|c| c.semantic == osd::Semantic::Translation && c.components.len() == 3)
            .ok_or_else(|| format!("{id} has no slide channel"))?;
        let enter = animation
            .event("enter")
            .ok_or_else(|| format!("{id} has no enter event"))?
            .clone();
        let exit = animation
            .event("exit")
            .ok_or_else(|| format!("{id} has no exit event"))?
            .clone();
        let placed = osd_glyph::expand_with(
            &scenes,
            0,
            glyph_root,
            &Mat4::IDENTITY.to_cols_array(),
            &|s, i| {
                let n = &scenes[s].nodes[i];
                let mut local = n.local;
                if s == 0 && crate::results_art::targets(slide, n) {
                    // The GPU receives the animation separately from the other local axes.
                    local[12..15].fill(0.);
                }
                local
            },
        );
        let mut texts = Vec::new();
        for p in &placed {
            let scene = scenes[p.scene];
            let node = &scene.nodes[p.node];
            let (Some(layout), Some(render)) = (&node.text, &node.render) else {
                continue;
            };
            let Some(name) = node.name().strip_prefix("text=") else {
                continue;
            };
            let button = p
                .parent
                .and_then(|parent| {
                    scenes[placed[parent].scene].nodes[placed[parent].node]
                        .name()
                        .rsplit_once('=')
                })
                .and_then(|(_, item)| {
                    definition
                        .buttons
                        .iter()
                        .position(|button| button.item == item)
                });
            let item = button.map_or(name, |index| &definition.buttons[index].item);
            let Some(label) = definition.labels.get(&(item.to_owned(), name.to_owned())) else {
                continue;
            };
            let material = &scene.materials[render.material];
            let family = fe3d::family(&material.effect)
                .ok_or_else(|| format!("unknown garage material {}", material.effect))?;
            let material_index = *material_indices
                .entry((p.scene, render.material))
                .or_insert_with(|| {
                    materials.push(material.clone());
                    materials.len() - 1
                });
            if !fonts.contains_key(&layout.font) {
                let font_path = ["PSSG", "pssg"]
                    .iter()
                    .map(|ext| path.join(format!("frontend/fonts/{}.{ext}", layout.font)))
                    .find(|p| game_fs::is_file(p))
                    .ok_or_else(|| format!("missing font {}", layout.font))?;
                let bytes = game_fs::read(font_path)?;
                let tree = pssg::read_tree(&bytes)?;
                fonts.insert(layout.font.clone(), osd_scene::font(osd::read_font(&tree)?));
            }
            let text = osd_scene::text_mesh(
                &fonts[&layout.font],
                labels.get(label),
                layout,
                &node.bounds,
            );
            texts.push(Text {
                mesh: fe3d::mesh(&text, &node.bounds, family),
                shape: Mat4::from_cols_array(&p.world),
                material: material_index,
                button,
                focus_parent: p.parent.filter(|_| button.is_some() && name == "header")
                    .map(|parent| Mat4::from_cols_array(&placed[parent].world)),
            });
        }
        if texts.len() < definition.buttons.len() + 1 {
            return Err(format!("{id} did not bind each button and its title").into());
        }
        let lights = fe3d::Lights::read(&params, room_name, Some(&format!("zone_{zone:02}")))
            .ok_or("no garage lighting group")?;
        screens.push(Screen {
            zone,
            mount: world_mount,
            slide: slide.clone(),
            enter,
            exit,
            default_frame: animation.default_frame,
            lights,
            buttons: definition.buttons,
            selection: 0,
            texts,
        });
    }
    let bundle_bytes = read(BUNDLE)?;
    let bundle = pssg::read_tree(&bundle_bytes)?;
    let texture_names: Vec<_> = materials
        .iter()
        .flat_map(|m| ["TDirt1", "TPattern", "TDiffuseMap"].map(|slot| m.texture(slot)))
        .flatten()
        .map(str::as_bytes)
        .collect();
    let mut images = HashMap::new();
    for tex in texture::read_named(&bundle, &texture_names)? {
        let (dds, _) = tex.validated_dds();
        let sampler = osd_scene::sampler(texture::wrap(&bundle, tex.id)?);
        let image =
            crate::texture_upload::image_linear_ui(&dds, sampler, RenderAssetUsages::RENDER_WORLD)?;
        images.insert(String::from_utf8_lossy(tex.id).into_owned(), image);
    }
    let cube_bytes = read(&format!("frontend/b_{room_name}.pssg"))?;
    let cube_tree = pssg::read_tree(&cube_bytes)?;
    let cubes = osd::read_cubemaps(&cube_tree)?;
    let cube = cubes
        .iter()
        .find(|cube| cube.id == "ref_garage_soft.dds")
        .ok_or("no garage reflection cube")?;
    let mut reflection = osd_scene::cube(cube);
    reflection.texture_descriptor.format = TextureFormat::Rgba8Unorm;
    Ok(Prepared {
        screens,
        materials,
        images,
        reflection,
        focus,
    })
}

#[derive(Component)]
struct Label {
    zone: u8,
    shape: Mat4,
    button: Option<usize>,
    focus_parent: Option<Mat4>,
    focus: Option<FocusCue>,
}

#[derive(Resource)]
pub(crate) struct Menu {
    screens: Vec<Screen>,
    active: Option<u8>,
    entered: f32,
    outgoing: Option<u8>,
    focus: FocusArt,
    pub(crate) visible: bool,
}

impl Menu {
    pub(crate) fn selected_link(&self, zone: u8) -> Option<&str> {
        let screen = self.screens.iter().find(|screen| screen.zone == zone)?;
        screen.buttons.get(screen.selection).map(|button| button.link.as_str())
    }

    /// Selects the button of `zone` that links to `link`; false if none does.
    pub(crate) fn select_link(&mut self, zone: u8, link: &str) -> bool {
        let Some(screen) = self.screens.iter_mut().find(|screen| screen.zone == zone) else { return false };
        let Some(at) = screen.buttons.iter().position(|button| button.link == link) else { return false };
        screen.selection = at;
        true
    }

    pub(crate) fn step(&mut self, zone: u8, up: bool, down: bool) -> bool {
        let Some(screen) = self.screens.iter_mut().find(|screen| screen.zone == zone) else { return false };
        let previous = screen.selection;
        let count = screen.buttons.len();
        screen.selection = (previous + count + usize::from(down) - usize::from(up)) % count;
        screen.selection != previous
    }
}

pub(crate) fn install(app: &mut App, root: &Path, room: &str, diagnostic: bool) -> MenuResult<()> {
    let Prepared {
        mut screens,
        materials,
        images,
        reflection,
        focus,
    } = prepare(root, room, &Labels::load(root))?;
    fe3d::plugin(app);
    let world = app.world_mut();
    let reflection = world.resource_mut::<Assets<Image>>().add(reflection);
    let textures: HashMap<_, _> = images
        .into_iter()
        .map(|(name, image)| (name, world.resource_mut::<Assets<Image>>().add(image)))
        .collect();
    for screen in &mut screens {
        for text in screen.texts.drain(..) {
            let material = &materials[text.material];
            let texture = |param| {
                material
                    .texture(param)
                    .and_then(|id| textures.get(id))
                    .cloned()
                    .unwrap_or_default()
            };
            let mesh = world.resource_mut::<Assets<Mesh>>().add(text.mesh);
            let handle =
                world
                    .resource_mut::<Assets<fe3d::Fe3dMaterial>>()
                    .add(fe3d::Fe3dMaterial {
                        backdrop: false,
                        reflection: reflection.clone(),
                        dirt: texture("TDirt1"),
                        pattern: texture("TPattern"),
                        diffuse: texture("TDiffuseMap"),
                        values: fe3d::values(material).expect("known front-end family"),
                        constants: screen.lights.constants(None, None, 0.),
                    });
            world.spawn((
                Label {
                    zone: screen.zone,
                    shape: text.shape,
                    button: text.button,
                    focus_parent: text.focus_parent,
                    focus: None,
                },
                Mesh3d(mesh),
                MeshMaterial3d(handle),
                Transform::default(),
                Visibility::Hidden,
            ));
        }
    }
    app.insert_resource(Menu {
        screens,
        active: None,
        entered: 0.,
        outgoing: None,
        focus,
        visible: true,
    })
    .add_systems(Update, draw.after(GarageCameraUpdate));
    if diagnostic {
        app.add_systems(Update, navigate.before(GarageCameraUpdate));
    }
    Ok(())
}

fn navigate(
    keys: Res<ButtonInput<KeyCode>>,
    mut menu: ResMut<Menu>,
    mut camera: ResMut<GarageCamera>,
) {
    let zone = camera.zone();
    if keys.just_pressed(KeyCode::Enter) && menu.selected_link(zone) == Some("career")
    {
        camera.enter_zone(2, false);
    } else if keys.just_pressed(KeyCode::Escape) && zone == 2 {
        camera.enter_zone(1, false);
    } else {
        menu.step(zone, keys.just_pressed(KeyCode::ArrowUp), keys.just_pressed(KeyCode::ArrowDown));
    }
}

fn draw(
    time: Res<Time>,
    camera: Res<GarageCamera>,
    mut menu: ResMut<Menu>,
    mut labels: Query<(
        &mut Label,
        &mut Transform,
        &mut Visibility,
        &MeshMaterial3d<fe3d::Fe3dMaterial>,
    )>,
    mut materials: ResMut<Assets<fe3d::Fe3dMaterial>>,
) {
    let now = time.elapsed_secs();
    let zone = camera.zone();
    let active_zone = menu.visible.then_some(zone);
    if active_zone != menu.active {
        menu.outgoing = menu.active;
        menu.active = active_zone;
        menu.entered = now;
    }
    let elapsed = now - menu.entered;
    let active: Vec<_> = menu
        .screens
        .iter()
        .filter_map(|screen| {
            let frame = if Some(screen.zone) == active_zone {
                screen.enter.at(screen.default_frame, elapsed).0
            } else if menu.outgoing == Some(screen.zone) {
                let held = screen
                    .enter
                    .at(
                        screen.default_frame,
                        screen.enter.seconds(screen.default_frame),
                    )
                    .0;
                if elapsed >= screen.exit.seconds(held) {
                    return None;
                }
                screen.exit.at(held, elapsed).0
            } else {
                return None;
            };
            let samples = &screen.slide.components;
            let slide = Vec3::new(
                samples[0].sample(frame),
                samples[1].sample(frame),
                samples[2].sample(frame),
            );
            Some((screen, screen.mount * Mat4::from_translation(slide)))
        })
        .collect();
    for (mut label, mut transform, mut shown, material) in &mut labels {
        let Some(&(screen, world)) = active.iter().find(|(screen, _)| screen.zone == label.zone)
        else {
            *shown = Visibility::Hidden;
            label.focus = None;
            continue;
        };
        *shown = Visibility::Visible;
        let mut shape = label.shape;
        let frame = label.focus_parent.map(|parent| {
            let selected = active_zone == Some(label.zone) && label.button == Some(screen.selection);
            let frame = menu.focus.frame(&mut label.focus, selected, now);
            let offset = FocusArt::xyz(&menu.focus.header, frame)
                - FocusArt::xyz(&menu.focus.header, menu.focus.default);
            shape = Mat4::from_translation(parent.transform_vector3(offset)) * shape;
            frame
        });
        *transform = Transform::from_matrix(world * shape);
        if let Some(mut material) = materials.get_mut(&material.0) {
            if let Some(frame) = frame {
                material.values.colour = FocusArt::xyz(&menu.focus.diffuse, frame).extend(material.values.colour.w);
                material.values.a.x = menu.focus.glow.sample(frame);
            }
            material.constants = screen.lights.constants(None, None, 0.);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires GRID_GAME_ROOT purchased source"]
    fn garage_menus_bind_authored_slots_and_localized_button_glyphs() {
        let install = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let labels = Labels::load(&install);
        for room in 1..=3 {
            let prepared = prepare(&install, &format!("garage_{room:02}"), &labels).unwrap();
            let [main, career] = prepared.screens.as_slice() else {
                panic!("two screens")
            };
            assert_eq!(
                main.buttons
                    .iter()
                    .map(|b| b.link.as_str())
                    .collect::<Vec<_>>(),
                [
                    "career",
                    "free_race",
                    "network",
                    "options",
                    "extras",
                    "exit"
                ]
            );
            assert_eq!(
                career
                    .buttons
                    .iter()
                    .map(|b| b.link.as_str())
                    .collect::<Vec<_>>(),
                [
                    "event_mode",
                    "driver_offers",
                    "team_management",
                    "view_vehicles"
                ]
            );
            for screen in [main, career] {
                assert!(screen.mount.is_finite());
                assert!((screen.mount.x_axis.length() - 0.03).abs() < 0.0001);
                assert!(screen.texts.iter().any(|text| text.button.is_none()));
                for button in 0..screen.buttons.len() {
                    assert!(
                        screen.texts.iter().any(|text| text.button == Some(button)),
                        "room {room}, zone {}, button {button}",
                        screen.zone
                    );
                }
                assert_eq!(screen.enter.seconds(screen.default_frame), 0.4);
                assert_eq!(screen.exit.seconds(1.), 0.4);
            }
            assert!(main.mount.w_axis.distance(career.mount.w_axis) > 0.5);
            let mut menu = Menu {
                screens: prepared.screens, focus: prepared.focus,
                active: None, entered: 0., outgoing: None, visible: true,
            };
            assert!(menu.step(1, true, false));
            assert_eq!(menu.selected_link(1), Some("exit"));
            assert!(menu.step(2, false, true));
            assert_eq!(menu.selected_link(2), Some("driver_offers"));
            let mut cue = None;
            assert!((menu.focus.frame(&mut cue, true, 0.) - 2. / 3.).abs() < 1e-5);
            let partial = menu.focus.frame(&mut cue, true, 0.1);
            assert!(partial > 2. / 3. && partial < 1.);
            assert_eq!(menu.focus.frame(&mut cue, false, 0.1), partial);
            assert!((menu.focus.frame(&mut cue, false, 0.32) - 2. / 3.).abs() < 1e-5);
            menu.focus.frame(&mut cue, true, 0.5);
            let active = menu.focus.frame(&mut cue, true, 0.72);
            assert!((active - 1.).abs() < 1e-5);
            assert!((FocusArt::xyz(&menu.focus.header, active).z - 1.3577555).abs() < 1e-5);
            assert!((menu.focus.glow.sample(active) - 0.05).abs() < 1e-5);
            assert!(menu.step(1, false, true));
            assert_eq!(menu.selected_link(1), Some("career"));
            assert_eq!(menu.selected_link(2), Some("driver_offers"));
        }
    }
}
