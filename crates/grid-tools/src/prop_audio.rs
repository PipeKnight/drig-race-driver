//! Sounds of the track props (docs/AUDIO_RESEARCH.md §53): what a car hits,
//! breaks or uproots plays the CollisionInfo that `audioProps.bin` gives the
//! prop's template. The physics (`dynamic_props`) reports the events; nothing
//! here feeds it.
use crate::{
    collision_audio::{Listener, Play, attr, read},
    dynamic_props::PropWorld,
    entity_geometry::Props,
};
use grid_formats::binxml;
use grid_world::contact_groups::Body;
use std::{collections::HashMap, path::Path};

/// 0x4563F0: a post touch sounds only above 25 mph (m/s).
const POST_SPEED: f32 = 11.176;

/// One prop's row of `audioProps.bin` with its preset resolved.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PropSound {
    pub hit: Option<String>,
    pub child: Option<String>,
    pub broken: Option<String>,
    pub uproot: Option<String>,
    /// The ImpactVariety that replaces `child` (the car parts' rows).
    pub impacts: Option<String>,
}

/// `audioProps.bin`: each prop template's sounds, by name in lower case.
#[derive(Clone, Debug, Default)]
pub struct Table {
    rows: HashMap<String, PropSound>,
}

impl Table {
    pub fn load(root: &Path) -> Result<Self, String> {
        Self::parse(&read(&root.join("audio/audioProps.bin"))?)
    }

    /// The first row of a name wins, the case ignored (0x4362A0); a row with
    /// an unknown preset has no sounds.
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        let doc = binxml::read(bytes).map_err(|e| format!("audioProps: {e:?}"))?;
        Ok(Self::of(&doc))
    }

    fn of(doc: &binxml::Document) -> Self {
        let own = |e: &binxml::Element, name: &str| attr(e, name).map(str::to_owned);
        let mut presets: HashMap<&str, PropSound> = HashMap::new();
        for e in doc.elements.iter().filter(|e| e.name == "Preset") {
            if let Some(name) = attr(e, "name") {
                presets.entry(name).or_insert_with(|| PropSound {
                    hit: own(e, "impactCollisionInfo"),
                    child: own(e, "childImpactCollisionInfo"),
                    broken: own(e, "breakCollisionInfo"),
                    uproot: own(e, "uprootCollisionInfo"),
                    impacts: None,
                });
            }
        }
        let mut rows = HashMap::new();
        for e in doc.elements.iter().filter(|e| e.name == "Prop") {
            let Some(name) = attr(e, "filename") else { continue };
            rows.entry(name.to_ascii_lowercase()).or_insert_with(|| PropSound {
                impacts: own(e, "impactVariety"),
                ..attr(e, "preset").and_then(|p| presets.get(p).cloned()).unwrap_or_default()
            });
        }
        Self { rows }
    }

    /// The sounds of a prop template (0x42D4F0). The original copies the file
    /// name into a 32-byte buffer, which keeps 31 characters, and then drops
    /// the last four (`.max`). The table holds long names cut the same way,
    /// so `armco_square_grey_main_section.max` is `armco_square_grey_main_sect`.
    pub fn get(&self, template: &str) -> Option<&PropSound> {
        let kept = template.len().min(31).saturating_sub(4);
        self.material(template.get(..kept)?)
    }

    /// The sounds of a material's `AUDIO` name, whole (0x4362A0).
    pub fn material(&self, name: &str) -> Option<&PropSound> {
        self.rows.get(&name.to_ascii_lowercase())
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
    pub fn rows(&self) -> impl Iterator<Item = (&str, &PropSound)> {
        self.rows.iter().map(|(n, s)| (n.as_str(), s))
    }
}

fn three(body: &Body, offset: usize) -> [f32; 3] {
    std::array::from_fn(|k| f32::from_bits(body[offset / 4 + k]))
}

/// The last step's prop sounds, each with the car whose hit it is (0 for a
/// break or an uproot), all on World Coll:
/// - a hit (0x448600 -> 0x43BE90): the impact info at x = 10·impact/mass,
///   with the cooldown, for an intact prop and the pieces of a broken one
///   that stay fixed; a swept-aside post at x = 10·|v|. A loose piece makes
///   no hit sound (448600 wants its fixed flag);
/// - a break (0x43DDD0): the break info at x = |v·n| of the body that broke
///   it, at the entity's place, without the cooldown;
/// - an uproot (0x43DF60): the uproot info at x = 1, without the cooldown.
pub fn step(
    table: &Table,
    listener: &mut Listener,
    world: &PropWorld,
    props: Option<&Props>,
    bodies: &[Body],
    out: &mut Vec<(usize, Play)>,
) {
    let mut plays = Vec::new();
    let mut play = |car: usize, info: Option<&String>, x: f32, at: [f32; 3], cooldown: bool| {
        if let Some(info) = info.filter(|_| x.is_finite()) {
            listener.world(info, x, at, cooldown, &mut plays);
            out.extend(plays.drain(..).map(|p| (car, p)));
        }
    };
    let entity = |breakable: usize| world.catalog.breakables.get(breakable);
    for hit in &world.hits {
        let template = props.and_then(|p| p.boxes.get(hit.prop)).map(|b| b.template.as_str());
        let mass = bodies.get(hit.car).map_or(0., |b| f32::from_bits(b[0x3f0 / 4]));
        if let Some(sound) = template.and_then(|t| table.get(t))
            && mass > 0.
        {
            play(hit.car, sound.hit.as_ref(), 10. * hit.impact / mass, hit.point, true);
        }
    }
    for &(car, breakable, pole) in &world.post_hits {
        if let (Some(sound), Some(car_body), Some(pole)) =
            (entity(breakable).and_then(|b| table.get(&b.template)), bodies.get(car), bodies.get(pole))
        {
            let speed = three(car_body, 0x220).iter().map(|v| v * v).sum::<f32>().sqrt();
            if speed > POST_SPEED {
                play(car, sound.hit.as_ref(), 10. * speed, three(pole, 0x1c0), true);
            }
        }
    }
    for b in world.new_breaks() {
        if let Some(entity) = entity(b.breakable)
            && let Some(sound) = table.get(&entity.template)
        {
            let at = std::array::from_fn(|k| entity.placement[12 + k]);
            play(0, sound.broken.as_ref(), b.speed, at, false);
        }
    }
    for &(breakable, body) in &world.uproots {
        if let (Some(sound), Some(body)) = (entity(breakable).and_then(|b| table.get(&b.template)), bodies.get(body)) {
            play(0, sound.uproot.as_ref(), 1., three(body, 0x1c0), false);
        }
    }
}

/// The physical material's audio name of a part a car lost (9D9F80 gives the
/// box a material by part id, `car_materials.xml` its `AUDIO` name). Mirrors
/// and calipers have the plain `CAR_`, which has no row.
pub fn part_material(panel: Option<&str>, caliper: bool) -> Option<&'static str> {
    let Some(panel) = panel else {
        return (!caliper).then_some("CAR_TYRE");
    };
    [
        ("bonnet", "CAR_BONNET"),
        ("boot", "CAR_BOOT"),
        ("canopy_f", "CAR_BONNET"),
        ("canopy_b", "CAR_BOOT"),
        ("bumper", "CAR_BUMPER"),
        ("door", "CAR_DOOR"),
        ("exhaust", "CAR_EXHAUST"),
        ("wing_mirror", "CAR_"),
        ("wiper", "CAR_"),
        ("wing", "CAR_WING"),
    ]
    .iter()
    .find(|(prefix, _)| panel.starts_with(prefix))
    .map(|&(_, material)| material)
}

/// One loose body of [`landings`] with its row.
fn land(sound: Option<&PropSound>, listener: &mut Listener, body: Option<&Body>, out: &mut Vec<Play>) {
    let Some(sound) = sound else { return };
    let Some(body) = body.filter(|b| b[0x40c / 4] & 0xff != 0) else {
        return;
    };
    let mass = f32::from_bits(body[0x3f0 / 4]);
    let x = three(body, 0x240).iter().map(|v| v * v).sum::<f32>().sqrt() / mass;
    if !x.is_finite() || x <= 0. {
        return;
    }
    let at = three(body, 0x1c0);
    if let Some(variety) = &sound.impacts {
        listener.world_impact(variety, x, at, out);
    } else if let Some(info) = &sound.child {
        listener.world(info, x, at, true, out);
    }
}

/// 0x44E100: every loose body that took an impulse in the last step, at
/// x = |impulse|/mass and its own place, with the cooldown. A prop's piece
/// plays the child info of its template; a car's part plays the row of its
/// material, by impact range where the row has an ImpactVariety (0x4493A0).
/// Each play comes with the car that lost the part (0 for a prop).
pub fn landings(
    table: &Table,
    listener: &mut Listener,
    world: &PropWorld,
    bodies: &[Body],
    out: &mut Vec<(usize, Play)>,
) {
    let mut plays = Vec::new();
    for piece in &world.pieces {
        if let Some(entity) = world.catalog.breakables.get(piece.breakable) {
            land(table.get(&entity.template), listener, bodies.get(piece.body), &mut plays);
        }
    }
    out.extend(plays.drain(..).map(|p| (0, p)));
    for part in &world.wheels {
        if let Some(material) = part_material(part.panel, part.caliper) {
            land(table.material(material), listener, bodies.get(part.body), &mut plays);
            out.extend(plays.drain(..).map(|p| (part.car, p)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        collision_audio::{Bank, Curve, WORLD_COLL},
        dynamic_props::{BreakEvent, Catalog, PropHit, breakable},
        entity_geometry::PropBox,
    };
    use std::sync::Arc;

    fn element<'a>(name: &'a str, attributes: &[(&'a str, &'a str)]) -> binxml::Element<'a> {
        binxml::Element { name, value: None, attributes: attributes.to_vec(), children: 0..0, parent: None }
    }

    fn table() -> Table {
        Table::of(&binxml::Document {
            strings: Vec::new(),
            elements: vec![
                element(
                    "Preset",
                    &[
                        ("name", "cone"),
                        ("impactCollisionInfo", "hit"),
                        ("childImpactCollisionInfo", "child"),
                        ("breakCollisionInfo", "break"),
                        ("uprootCollisionInfo", "uproot"),
                    ],
                ),
                element("Prop", &[("filename", "Cone_A"), ("preset", "cone")]),
                element("Prop", &[("filename", "cone_a"), ("preset", "other")]),
                element("Prop", &[("filename", "lost"), ("preset", "other")]),
                element("Prop", &[("filename", "CAR_DOOR"), ("preset", "cone"), ("impactVariety", "CDoorImpact")]),
            ],
            string_padding: &[],
        })
    }

    #[test]
    fn the_first_row_of_a_name_wins_and_the_extension_is_dropped() {
        let table = table();
        assert_eq!(table.len(), 3);
        assert_eq!(table.get("cone_a.max").unwrap().hit.as_deref(), Some("hit"));
        assert_eq!(table.material("CONE_A").unwrap().uproot.as_deref(), Some("uproot"));
        assert_eq!(table.get("lost.max"), Some(&PropSound::default()));
        assert_eq!(table.get("cone_b.max"), None);
        assert_eq!(table.material("car_door").unwrap().impacts.as_deref(), Some("CDoorImpact"));
        assert_eq!(table.get(""), None);
    }

    /// 0x42D4F0 cuts a file name to 31 characters before it drops four.
    #[test]
    fn a_long_template_name_finds_its_cut_row() {
        let name = "armco_square_grey_main_section";
        let mut table = table();
        table.rows.insert(name[..27].into(), PropSound { hit: Some("imp_armco".into()), ..Default::default() });
        table.rows.insert(name.into(), PropSound::default());
        assert_eq!(table.get(&format!("{name}.max")).unwrap().hit.as_deref(), Some("imp_armco"));
        assert_eq!(table.material(name), Some(&PropSound::default()));
    }

    #[test]
    fn hits_breaks_and_uproots_play_their_infos_on_world_coll() {
        let info = |name: &str, min_vel: f32| {
            (name.to_owned(), Curve {
                variety: name.to_uppercase(),
                min_vel,
                max_vel: 11.,
                min_vol: -10.,
                max_vol: 0.,
                min_pitch: 1.,
                max_pitch: 1.,
            })
        };
        let bank = Arc::new(Bank {
            sounds: Vec::new(),
            varieties: HashMap::new(),
            infos: HashMap::from([info("hit", 1.), info("break", 1.), info("uproot", 0.5)]),
            impacts: HashMap::new(),
            car_scrape: HashMap::new(),
        });
        let mut listener = Listener::new(bank.clone());
        let mut world = PropWorld::new(Catalog { breakables: vec![breakable("cone_a.max")], ..Default::default() });
        let mut body = [0u32; 0x424 / 4];
        body[0x3f0 / 4] = 1000f32.to_bits();
        body[0x1c0 / 4] = 7f32.to_bits();
        body[0x220 / 4] = 30f32.to_bits();
        let props = |template: &str| {
            let corners = (0..8).map(|k| [k & 1, k >> 1 & 1, k >> 2].map(|v| v as f32)).collect();
            Props::new(vec![PropBox::new(template.into(), corners, 0.).unwrap()])
        };
        let hit = |prop| PropHit { car: 0, prop, point: [4., 5., 6.], impact: 600. };
        // x = 10·600/1000 = 6: half way up the curve. A second hit cools; box
        // 1 is not in the list.
        world.hits = vec![hit(1), hit(0), hit(0)];
        // Breaks and uproots have no cooldown; a passed-on break is silent.
        let event = |speed| BreakEvent { breakable: 0, template: "cone_a.max".into(), tick: 1, force: 80., speed };
        world.events = vec![event(11.), event(11.), event(0.)];
        world.uproots = vec![(0, 0)];
        let mut out = Vec::new();
        step(&table(), &mut listener, &world, Some(&props("cone_a.max")), &[body], &mut out);
        let got: Vec<_> = out.iter().map(|(_, p)| (p.variety.as_str(), p.volume_db, p.position, p.group)).collect();
        assert_eq!(got[0], ("HIT", -5., [4., 5., 6.], WORLD_COLL));
        assert_eq!(got[1..3], [("BREAK", 0., [1., 2., 3.], WORLD_COLL); 2]);
        assert_eq!((got[3].0, got[3].2), ("UPROOT", [7., 0., 0.]));
        assert_eq!(got.len(), 4);
        // A template without a row makes no sound.
        let mut plain = PropWorld::new(Catalog::default());
        plain.hits = vec![hit(0)];
        out.clear();
        step(&table(), &mut Listener::new(bank.clone()), &plain, Some(&props("tree.max")), &[body], &mut out);
        assert!(out.is_empty());
        // A post swept aside: x = 10·|v|, silent at 25 mph and below.
        let mut listener = Listener::new(bank);
        let mut post = PropWorld::new(Catalog { breakables: vec![breakable("cone_a.max")], ..Default::default() });
        post.post_hits = vec![(0, 0, 0)];
        out.clear();
        step(&table(), &mut listener, &post, None, &[body], &mut out);
        assert_eq!(out.len(), 1);
        body[0x220 / 4] = 11f32.to_bits();
        out.clear();
        listener.tick(1.);
        step(&table(), &mut listener, &post, None, &[body], &mut out);
        assert!(out.is_empty());
    }

    #[test]
    fn loose_bodies_sound_by_their_impulse_and_their_material() {
        let info = |name: &str, min_vel: f32, max_vel: f32| {
            let curve = Curve {
                variety: name.to_uppercase(),
                min_vel,
                max_vel,
                min_vol: -10.,
                max_vol: 0.,
                min_pitch: 1.,
                max_pitch: 1.,
            };
            (name.to_owned(), curve)
        };
        let bank = Arc::new(Bank {
            sounds: Vec::new(),
            varieties: HashMap::new(),
            infos: HashMap::from([info("child", 1., 11.), info("soft", 1., 3.), info("med", 3., 6.), info("hard", 6., 9.)]),
            impacts: HashMap::from([("CDoorImpact".to_owned(), ["soft", "med", "hard"].map(str::to_owned))]),
            car_scrape: HashMap::new(),
        });
        let mut world = PropWorld::new(Catalog { breakables: vec![breakable("cone_a.max")], ..Default::default() });
        world.pieces.push(crate::dynamic_props::Piece { breakable: 0, spec: 0, body: 0, token: 9 });
        let body = |impulse: f32, active: u32| {
            let mut b = [0u32; 0x424 / 4];
            b[0x3f0 / 4] = 4f32.to_bits();
            b[0x240 / 4 + 1] = impulse.to_bits();
            b[0x1c0 / 4] = 7f32.to_bits();
            b[0x40c / 4] = active;
            b
        };
        let table = table();
        // 24 kg·m/s on 4 kg: 6 m/s, half way up the child curve, at the body.
        let pieces = |body: Body| {
            let mut out = Vec::new();
            landings(&table, &mut Listener::new(bank.clone()), &world, &[body], &mut out);
            out
        };
        let out = pieces(body(24., 1));
        assert_eq!(out.len(), 1);
        assert_eq!((out[0].1.variety.as_str(), out[0].1.volume_db, out[0].1.position, out[0].1.group), ("CHILD", -5., [7., 0., 0.], WORLD_COLL));
        // Not in this step (a neighbour flag byte is no impulse), or a rest.
        assert!(pieces(body(24., 0x100)).is_empty());
        assert!(pieces(body(2., 1)).is_empty());
        // A door by range; past the hard range it stays hard.
        for (speed, want) in [(0.5, None), (2., Some("SOFT")), (5., Some("MED")), (7., Some("HARD")), (40., Some("HARD"))] {
            let mut out = Vec::new();
            land(table.material("CAR_DOOR"), &mut Listener::new(bank.clone()), Some(&body(4. * speed, 1)), &mut out);
            assert_eq!(out.first().map(|p| p.variety.as_str()), want, "{speed}");
        }
        // Every part that comes off has a material; mirrors and calipers are
        // the plain one.
        for part in crate::loose_parts::PARTS {
            let material = part_material(Some(part), false).unwrap();
            assert_eq!(material == "CAR_", part.starts_with("wing_mirror") || part.starts_with("wiper"), "{part}");
        }
        assert_eq!(part_material(Some("door_fl"), false), Some("CAR_DOOR"));
        assert_eq!(part_material(None, false), Some("CAR_TYRE"));
        assert_eq!(part_material(None, true), None);
    }

    /// Every sound the shipped table names, and how many of the routes' prop
    /// boxes have a row.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn shipped_props_have_sounds() {
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let root = Path::new(&root);
        let table = Table::load(root).unwrap();
        let clock = std::time::Instant::now();
        let bank = Bank::load(root).unwrap();
        eprintln!("bank loaded in {:?}", clock.elapsed());
        assert!(table.len() > 700, "{}", table.len());
        let mut silent = std::collections::BTreeSet::new();
        for (name, row) in table.rows() {
            for info in [&row.hit, &row.child, &row.broken, &row.uproot].into_iter().flatten() {
                let curve = bank.infos.get(info).unwrap_or_else(|| panic!("{name}: no info {info}"));
                if bank.varieties.get(&curve.variety).is_none_or(|v| v.samples.is_empty()) {
                    silent.insert(info.as_str());
                }
            }
            assert!(row.impacts.as_ref().is_none_or(|v| bank.impacts.contains_key(v)), "{name}");
        }
        for part in crate::loose_parts::PARTS {
            let material = part_material(Some(part), false).unwrap();
            assert_eq!(table.material(material).is_some_and(|r| r.impacts.is_some()), material != "CAR_", "{part}");
        }
        assert!(table.material("CAR_TYRE").is_some_and(|r| r.child.is_some() && r.impacts.is_none()));
        eprintln!("infos without samples: {silent:?}");
        assert!(silent.len() <= 1, "{silent:?}");
        for route in ["donington/route_0", "jarama/route_0", "milan/route_0"] {
            let route = crate::route::Route::new(&format!("tracks/europe/{route}")).unwrap();
            let Ok(props) = Props::read_route(root, &route) else {
                eprintln!("{route:?}: no props");
                continue;
            };
            let missing: std::collections::BTreeSet<_> =
                props.boxes.iter().map(|b| b.template.as_str()).filter(|t| table.get(t).is_none()).collect();
            let with = props.boxes.iter().filter(|b| table.get(&b.template).is_some()).count();
            eprintln!("{}: {with} of {} boxes, no row: {missing:?}", route.track_name(), props.boxes.len());
            assert!(missing.is_empty());
        }
    }
}
