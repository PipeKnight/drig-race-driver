//! The original's front-end fonts for UI text (row 424; owner decision Q69 of
//! 23 December 2026: the settings pages, the pause and Options lists).
//!
//! The game keeps its fonts as glyph meshes (`frontend/fonts/*.pssg`,
//! `modelMetrics`), which the garage and the loading screen draw as geometry.
//! The settings pages are laid out by Bevy's UI, so the glyphs' outlines are
//! turned into a TrueType font in memory when the app starts. Nothing of the
//! font is shipped or written to disk: without the player's installation, or
//! for a character the font lacks, the text keeps the default font
//! (ui_font.rs).
//!
//! - Titles: `microgramma1`, the wide face of the screen titles; labels,
//!   values and prompts: `swiss_black0`, the condensed face of the option
//!   rows, both in capitals as on the original's Race Options screen [O].
//! - An outline is the border of a glyph's front faces: triangle edges
//!   shared by two of them cancel. Curves stay as fine as the mesh has them.
use bevy::prelude::*;
use grid_formats::{osd, pssg};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// Units per em of the built font.
const EM: f32 = 2048.;
/// Advance of a space should a font lack it (em, AUTHORED).
const SPACE: f32 = 0.3;

/// A face and the characters it has.
#[derive(Clone, Debug, Default)]
pub struct Face {
    pub font: Handle<Font>,
    chars: BTreeSet<char>,
    /// Each character's advance and what a following one changes it by (em).
    advances: BTreeMap<char, (f32, BTreeMap<char, f32>)>,
}

impl Face {
    /// The length of a line in em; a character the face lacks counts half.
    pub fn width(&self, text: &str) -> f32 {
        let next = text.chars().skip(1).map(Some).chain([None]);
        text.chars()
            .zip(next)
            .map(|(c, next)| self.advances.get(&c).map_or(0.5, |(advance, kerning)| advance + next.and_then(|n| kerning.get(&n)).unwrap_or(&0.)))
            .sum()
    }

    pub fn covers(&self, text: &str) -> bool {
        text.chars().all(|c| c == '\n' || self.chars.contains(&c))
    }
}

#[derive(Resource, Clone, Debug, Default)]
pub struct FrontFonts {
    pub title: Face,
    pub text: Face,
}

fn load(root: &Path, name: &str) -> Result<osd::Font, String> {
    let read = |ext: &str| grid_formats::game_fs::read(root.join(format!("frontend/fonts/{name}.{ext}")));
    let bytes = read("PSSG").or_else(|_| read("pssg")).map_err(|e| e.to_string())?;
    let tree = pssg::read_tree(&bytes).map_err(|e| e.to_string())?;
    osd::read_font(&tree).map_err(|e| e.to_string())
}

/// Text that names no font (the race's key help, notes) gets the condensed
/// face too, in place of ui_font.rs's.
fn plain(fonts: &mut Assets<Font>, text: &osd::Font) {
    if let Err(error) = fonts.insert(AssetId::default(), Font::from_bytes(truetype(text, "DRIG plain"))) {
        warn!("plain text keeps the engine's font: {error}");
    }
}

/// Only [`plain`], for a screen without menu pages: the loading screen, an app
/// of its own that has to be up at once.
pub fn install_plain(app: &mut App, root: &Path) {
    match load(root, "swiss_black0") {
        Ok(text) => {
            if let Some(mut fonts) = app.world_mut().get_resource_mut::<Assets<Font>>() {
                plain(&mut fonts, &text);
            }
        }
        Err(error) => warn!("plain text keeps the engine's font: {error}"),
    }
}

/// Loads the faces from the installation at `root`; without them the menus
/// keep the default font. With them come the metal letters.
pub fn install(app: &mut App, root: &Path) {
    crate::metal_letters::install(app, root);
    install_faces(app, root);
}

/// The faces alone.
pub(crate) fn install_faces(app: &mut App, root: &Path) {
    let (title, text) = match (load(root, "microgramma1"), load(root, "swiss_black0")) {
        (Ok(title), Ok(text)) => (title, text),
        (Err(error), _) | (_, Err(error)) => {
            warn!("front-end fonts unavailable, menus use the default font: {error}");
            return;
        }
    };
    let Some(mut fonts) = app.world_mut().get_resource_mut::<Assets<Font>>() else {
        return;
    };
    plain(&mut fonts, &text);
    let mut face = |font: &osd::Font, name: &str| Face {
        font: fonts.add(Font::from_bytes(truetype(font, name))),
        chars: chars(font),
        advances: advances(font),
    };
    let faces = FrontFonts { title: face(&title, "DRIG title"), text: face(&text, "DRIG text") };
    app.insert_resource(faces);
}

fn advances(font: &osd::Font) -> BTreeMap<char, (f32, BTreeMap<char, f32>)> {
    let kerning = |g: &osd::Glyph| g.kerning.iter().filter_map(|&(c, by)| Some((char::from_u32(c)?, by))).collect();
    font.glyphs.iter().filter_map(|g| Some((char::from_u32(g.code)?, (g.advance, kerning(g))))).collect()
}

fn chars(font: &osd::Font) -> BTreeSet<char> {
    let own: BTreeSet<char> = font.glyphs.iter().filter_map(|g| char::from_u32(g.code)).chain([' ']).collect();
    let borrowed: Vec<char> = stand_ins(&own).into_iter().map(|(other, _)| other).collect();
    own.into_iter().chain(borrowed).collect()
}

/// Signs the faces lack and what is drawn for them (AUTHORED).
const STAND_INS: [(char, char); 8] =
    [('\u{a0}', ' '), ('×', 'X'), ('·', '-'), ('•', '-'), ('→', '>'), ('←', '<'), ('−', '-'), ('—', '-')];

/// The characters a face lacks, each with the one drawn for it: capitals for
/// small letters, as the game writes its menus, and [`STAND_INS`].
fn stand_ins(own: &BTreeSet<char>) -> Vec<(char, char)> {
    own.iter()
        .flat_map(|&big| big.to_lowercase().map(move |small| (small, big)))
        .chain(STAND_INS)
        .filter(|(other, drawn)| other != drawn && !own.contains(other) && own.contains(drawn))
        .collect()
}

type Point = (i16, i16);

/// The closed border loops of a glyph's front faces, in font units from the
/// pen on the baseline.
fn outline(glyph: &osd::Glyph) -> Vec<Vec<Point>> {
    let mesh = &glyph.mesh;
    let unit = |v: f32| (v * EM).round().clamp(-32000., 32000.) as i16;
    let point = |i: u16| -> Option<Point> {
        let p = mesh.positions.get(usize::from(i))?;
        Some((unit(p[0] + glyph.bearing_x), unit(p[1] + glyph.bearing_y)))
    };
    let faces_front = |i: u16| mesh.normals.get(usize::from(i)).is_none_or(|n| n[2] > 0.05);
    let mut edges: BTreeMap<(Point, Point), u32> = BTreeMap::new();
    for t in mesh.indices.as_chunks::<3>().0 {
        let &[a, b, c] = t;
        if !t.iter().all(|i| faces_front(*i)) {
            continue;
        }
        let (Some(a), Some(mut b), Some(mut c)) = (point(a), point(b), point(c)) else {
            continue;
        };
        let wide = |p: Point| (i64::from(p.0), i64::from(p.1));
        let (pa, pb, pc) = (wide(a), wide(b), wide(c));
        let area = (pb.0 - pa.0) * (pc.1 - pa.1) - (pc.0 - pa.0) * (pb.1 - pa.1);
        if area == 0 {
            continue;
        }
        if area > 0 {
            // TrueType's outer contours run clockwise.
            std::mem::swap(&mut b, &mut c);
        }
        for (from, to) in [(a, b), (b, c), (c, a)] {
            match edges.get_mut(&(to, from)) {
                Some(1) => {
                    edges.remove(&(to, from));
                }
                Some(n) => *n -= 1,
                None => *edges.entry((from, to)).or_default() += 1,
            }
        }
    }
    let mut next: BTreeMap<Point, Vec<Point>> = BTreeMap::new();
    for ((from, to), n) in edges {
        next.entry(from).or_default().extend(std::iter::repeat_n(to, n as usize));
    }
    let mut loops = Vec::new();
    while let Some((&start, _)) = next.iter().find(|(_, to)| !to.is_empty()) {
        let mut path = vec![start];
        let mut at = start;
        while let Some(to) = next.get_mut(&at).and_then(Vec::pop) {
            if to == start {
                break;
            }
            path.push(to);
            at = to;
        }
        next.retain(|_, to| !to.is_empty());
        let path = straighten(&path);
        if path.len() >= 3 {
            loops.push(path);
        }
    }
    loops
}

/// Drops points on a straight line between their neighbours.
fn straighten(path: &[Point]) -> Vec<Point> {
    let n = path.len();
    (0..n)
        .filter(|&i| {
            let [a, b, c] = [path[(i + n - 1) % n], path[i], path[(i + 1) % n]].map(|p| (i64::from(p.0), i64::from(p.1)));
            (b.0 - a.0) * (c.1 - b.1) != (c.0 - b.0) * (b.1 - a.1)
        })
        .map(|i| path[i])
        .collect()
}

/// Big-endian table writer.
#[derive(Default)]
struct Table(Vec<u8>);

impl Table {
    fn u16s(mut self, values: &[u16]) -> Self {
        for v in values {
            self.0.extend(v.to_be_bytes());
        }
        self
    }
    fn i16s(mut self, values: &[i16]) -> Self {
        for v in values {
            self.0.extend(v.to_be_bytes());
        }
        self
    }
    fn u32s(mut self, values: &[u32]) -> Self {
        for v in values {
            self.0.extend(v.to_be_bytes());
        }
        self
    }
}

/// The font program of a face without hints: SCANCTRL 511, SCANTYPE 4. Bevy
/// asks for hinted UI text; for a font without any program an automatic hinter
/// then bends the letters to whole rows of pixels, each by its own guess, and
/// on outlines without curve points it puts an `e` a row lower than an `o`.
/// With a program of its own the face is drawn as the glyphs are.
const UNHINTED: [u8; 7] = [0xB8, 0x01, 0xFF, 0x85, 0xB0, 0x04, 0x8D];

/// A minimal TrueType font (OpenType 1.9: head, hhea, maxp, hmtx, cmap, loca,
/// glyf, kern, name, post, prep) of `font`'s glyphs.
pub fn truetype(font: &osd::Font, family: &str) -> Vec<u8> {
    let unit = |v: f32| (v * EM).round().clamp(-32000., 32000.) as i16;
    // Sorted by character, after .notdef.
    let mut glyphs: BTreeMap<u32, (u16, Vec<Vec<Point>>)> = font
        .glyphs
        .iter()
        .map(|g| (g.code, (unit(g.advance).max(0) as u16, outline(g))))
        .collect();
    glyphs.entry(32).or_insert((unit(SPACE) as u16, Vec::new()));
    let mut index: BTreeMap<u32, u16> = glyphs.keys().zip(1u16..).map(|(c, i)| (*c, i)).collect();
    for (other, drawn) in stand_ins(&glyphs.keys().filter_map(|c| char::from_u32(*c)).collect()) {
        index.insert(u32::from(other), index[&u32::from(drawn)]);
    }
    let count = glyphs.len() as u16 + 1;

    let (mut glyf, mut loca, mut hmtx) = (Vec::new(), vec![0u32, 0], Table::default().u16s(&[unit(SPACE) as u16, 0]));
    let (mut most_points, mut most_contours) = (0u16, 0u16);
    let mut all = [i16::MAX, i16::MAX, i16::MIN, i16::MIN];
    for (advance, loops) in glyphs.values() {
        let points: Vec<Point> = loops.iter().flatten().copied().collect();
        let bounds = points.iter().fold([i16::MAX, i16::MAX, i16::MIN, i16::MIN], |b, p| {
            [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)]
        });
        hmtx = hmtx.u16s(&[*advance]).i16s(&[if points.is_empty() { 0 } else { bounds[0] }]);
        if !points.is_empty() {
            all = [all[0].min(bounds[0]), all[1].min(bounds[1]), all[2].max(bounds[2]), all[3].max(bounds[3])];
            most_points = most_points.max(points.len() as u16);
            most_contours = most_contours.max(loops.len() as u16);
            let mut end = 0u16;
            let ends: Vec<u16> = loops
                .iter()
                .map(|l| {
                    end += l.len() as u16;
                    end - 1
                })
                .collect();
            let mut t = Table::default().i16s(&[loops.len() as i16]).i16s(&bounds).u16s(&ends).u16s(&[0]);
            // Every point is on the curve, with 16-bit steps.
            t.0.extend(std::iter::repeat_n(1u8, points.len()));
            for axis in [|p: &Point| p.0, |p: &Point| p.1] {
                let mut last = 0i16;
                for p in &points {
                    t = t.i16s(&[axis(p).wrapping_sub(last)]);
                    last = axis(p);
                }
            }
            glyf.extend(t.0);
            glyf.resize(glyf.len().next_multiple_of(4), 0);
        }
        loca.push(glyf.len() as u32);
    }
    if all[0] > all[2] {
        all = [0; 4];
    }

    let head = Table::default()
        .u32s(&[0x0001_0000, 0x0001_0000, 0, 0x5F0F_3CF5])
        .u16s(&[0, EM as u16])
        .u32s(&[0; 4])
        .i16s(&all)
        // macStyle, lowestRecPPEM, direction, long loca, glyf format.
        .u16s(&[0, 8, 2, 1, 0]);
    let widest = glyphs.values().map(|g| g.0).max().unwrap_or(0);
    let hhea = Table::default()
        .u32s(&[0x0001_0000])
        .i16s(&[unit(font.ascender), unit(font.descender), 0])
        .u16s(&[widest])
        .i16s(&[all[0], 0, all[2], 1, 0, 0, 0, 0, 0, 0, 0])
        .u16s(&[count]);
    let maxp = Table::default()
        .u32s(&[0x0001_0000])
        .u16s(&[count, most_points, most_contours, 0, 0, 2, 0, 0, 0, 0])
        // The stack of [`UNHINTED`].
        .u16s(&[1, 0, 0, 0]);
    // Format 12: one group per run of characters.
    let mut groups: Vec<[u32; 3]> = Vec::new();
    for (&c, &i) in &index {
        match groups.last_mut() {
            Some(g) if g[1] + 1 == c && g[2] + (c - g[0]) == u32::from(i) => g[1] = c,
            _ => groups.push([c, c, u32::from(i)]),
        }
    }
    let cmap = Table::default()
        .u16s(&[0, 1, 3, 10])
        .u32s(&[12])
        .u16s(&[12, 0])
        .u32s(&[16 + 12 * groups.len() as u32, 0, groups.len() as u32])
        .u32s(&groups.concat());
    let mut pairs: Vec<(u16, u16, i16)> = font
        .glyphs
        .iter()
        .flat_map(|g| g.kerning.iter().map(move |k| (g.code, k)))
        .filter_map(|(c, (n, o))| Some((*index.get(&c)?, *index.get(n)?, unit(*o))))
        .collect();
    pairs.sort_unstable();
    pairs.dedup_by_key(|p| (p.0, p.1));
    pairs.truncate(10_000);
    let n = pairs.len() as u16;
    let log = if n == 0 { 0 } else { n.ilog2() as u16 };
    let search = if n == 0 { 0 } else { 6 << log };
    let mut kern =
        Table::default().u16s(&[0, 1, 0, 14 + 6 * n, 1, n, search, log, (6 * n).saturating_sub(search)]);
    for (left, right, offset) in pairs {
        kern = kern.u16s(&[left, right]).i16s(&[offset]);
    }
    let family: Vec<u8> = family.encode_utf16().flat_map(u16::to_be_bytes).collect();
    // The family and the full name, both the same text.
    let mut name = Table::default().u16s(&[0, 2, 6 + 2 * 12]);
    for id in [1, 4] {
        name = name.u16s(&[3, 1, 0x409, id, family.len() as u16, 0]);
    }
    name.0.extend(family);
    let post = Table::default().u32s(&[0x0003_0000, 0, 0, 0, 0, 0, 0, 0]);

    let tables = [
        (b"cmap", cmap.0),
        (b"glyf", glyf),
        (b"head", head.0),
        (b"hhea", hhea.0),
        (b"hmtx", hmtx.0),
        (b"kern", kern.0),
        (b"loca", Table::default().u32s(&loca).0),
        (b"maxp", maxp.0),
        (b"name", name.0),
        (b"post", post.0),
        (b"prep", UNHINTED.to_vec()),
    ];
    let mut out = Table::default().u32s(&[0x0001_0000]).u16s(&[tables.len() as u16, 128, 3, 32]).0;
    let mut at = 12 + 16 * tables.len();
    for (tag, data) in &tables {
        out.extend(*tag);
        let sum = data.chunks(4).fold(0u32, |sum, c| {
            let mut word = [0; 4];
            word[..c.len()].copy_from_slice(c);
            sum.wrapping_add(u32::from_be_bytes(word))
        });
        out.extend(Table::default().u32s(&[sum, at as u32, data.len() as u32]).0);
        at += data.len().next_multiple_of(4);
    }
    for (_, data) in &tables {
        out.extend(data);
        out.resize(out.len().next_multiple_of(4), 0);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A square ring of 8 front triangles over the same 8 back ones, so that
    /// a wrong choice of faces or a kept inner edge shows.
    fn ring(code: u32) -> osd::Glyph {
        let square = |lo: f32, hi: f32, z: f32| [[lo, lo, z], [hi, lo, z], [hi, hi, z], [lo, hi, z]];
        let mut mesh = osd::Mesh::default();
        for (z, n) in [(0.1, 1.), (-0.1, -1.)] {
            let base = mesh.positions.len() as u16;
            mesh.positions.extend(square(0., 0.8, z).into_iter().chain(square(0.2, 0.6, z)));
            mesh.normals.extend([[0., 0., n]; 8]);
            for i in 0..4u16 {
                let j = (i + 1) % 4;
                for t in [i, j, j + 4, i, j + 4, i + 4] {
                    mesh.indices.push(base + t);
                }
            }
        }
        osd::Glyph {
            code,
            mesh,
            bounds: [0., 0., -0.1, 0.8, 0.8, 0.1],
            advance: 1.,
            bearing_x: 0.1,
            bearing_y: 0.,
            kerning: vec![(66, -0.1)],
        }
    }

    #[test]
    fn a_ring_has_an_outer_and_an_inner_border() {
        let mut loops = outline(&ring(65));
        loops.sort_by_key(|l| l.iter().min().copied());
        assert_eq!(loops.iter().map(Vec::len).collect::<Vec<_>>(), [4, 4]);
        let area = |l: &[Point]| -> i64 {
            (0..l.len())
                .map(|i| {
                    let (a, b) = (l[i], l[(i + 1) % l.len()]);
                    i64::from(a.0) * i64::from(b.1) - i64::from(b.0) * i64::from(a.1)
                })
                .sum()
        };
        assert!(area(&loops[0]) < 0 && area(&loops[1]) > 0, "outer clockwise, hole the other way");
        assert_eq!(loops[0].iter().min(), Some(&(205, 0)), "the bearing is in");
    }

    /// The built font lays text out in Bevy's own text stack: the advances
    /// and the kerning reach it.
    #[test]
    fn the_font_registers_and_has_its_metrics() {
        let mut b = ring(66);
        b.kerning.clear();
        let font = osd::Font { ascender: 0.9, descender: -0.2, glyphs: vec![ring(65), b] };
        let bytes = truetype(&font, "Ring");
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            bevy::asset::AssetPlugin::default(),
            bevy::image::ImagePlugin::default(),
            bevy::text::TextPlugin,
        ));
        let handle = app.world_mut().resource_mut::<Assets<Font>>().add(Font::from_bytes(bytes));
        app.update();
        let mut context = app.world_mut().resource_mut::<bevy::text::FontCx>();
        assert!(context.collection.family_id("Ring").is_some(), "registered under its name");
        drop(handle);
        assert!(Face { chars: chars(&font), ..default() }.covers("A b"));
        assert!(!Face { chars: chars(&font), ..default() }.covers("Ä"));
    }

    /// What is drawn for `text` with Bevy's hinting as UI text has it and
    /// without: each glyph's place against the pen, size and coverage.
    fn drawn(bytes: Vec<u8>, text: &str, size: f32) -> [Vec<(Vec2, Vec2, Vec<u8>)>; 2] {
        use bevy::text::{FontHinting, TextLayoutInfo};
        let (mut app, _) = crate::text_layers::tests::laid_out(UVec2::new(1280, 720));
        let font = app.world_mut().resource_mut::<Assets<Font>>().add(Font::from_bytes(bytes));
        let style = TextFont { font: font.into(), font_size: FontSize::Px(size), ..default() };
        let texts = [None, Some(FontHinting::Disabled)].map(|hinting| {
            let mut entity = app.world_mut().spawn((Text::new(text), style.clone()));
            if let Some(hinting) = hinting {
                entity.insert(hinting);
            }
            entity.id()
        });
        for _ in 0..3 {
            app.update();
        }
        let hinting = texts.map(|e| *app.world().get::<FontHinting>(e).unwrap());
        assert_eq!(hinting, [FontHinting::Enabled, FontHinting::Disabled], "Bevy still asks for hints");
        let images = app.world().resource::<Assets<Image>>();
        texts.map(|e| {
            let glyphs = &app.world().get::<TextLayoutInfo>(e).unwrap().glyphs;
            glyphs
                .iter()
                .map(|g| {
                    let (image, rect) = (images.get(g.atlas_info.texture).unwrap(), g.atlas_info.rect.as_urect());
                    let alpha = |x, y| image.pixel_bytes(UVec3::new(x, y, 0)).unwrap()[3];
                    let rows = rect.min.y..rect.max.y;
                    let pixels = rows.flat_map(|y| (rect.min.x..rect.max.x).map(move |x| (x, y)));
                    (g.atlas_info.offset, rect.size().as_vec2(), pixels.map(|(x, y)| alpha(x, y)).collect())
                })
                .collect()
        })
    }

    #[test]
    fn no_hinter_bends_the_letters() {
        let font = osd::Font { ascender: 0.9, descender: -0.2, glyphs: "HOxo".chars().map(|c| ring(c.into())).collect() };
        for size in [16., 20., 23.5] {
            let [hinted, plain] = drawn(truetype(&font, "Ring"), "HOxo", size);
            assert_eq!(hinted.len(), 4);
            assert!(hinted == plain, "{size} px");
        }
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT purchased source"]
    fn no_hinter_bends_the_shipped_letters() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        for name in ["microgramma1", "swiss_black0"] {
            let bytes = truetype(&load(&root, name).unwrap(), name);
            for size in [15., 20., 30., 40.] {
                let [hinted, plain] = drawn(bytes.clone(), "Replay Director 0358", size);
                assert!(hinted.len() > 15 && hinted == plain, "{name} {size} px");
            }
        }
    }

    /// The faces of the player's copy convert, and which characters of the
    /// pages they lack (those texts keep the default font).
    #[test]
    #[ignore = "requires GRID_GAME_ROOT purchased source"]
    fn the_shipped_faces_convert() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        for name in ["microgramma1", "swiss_black1"] {
            let bytes = grid_formats::game_fs::read(root.join(format!("frontend/fonts/{name}.PSSG"))).unwrap();
            let font = osd::read_font(&pssg::read_tree(&bytes).unwrap()).unwrap();
            let chars = chars(&font);
            let ttf = truetype(&font, name);
            // The mark of a setting that waits (menu_panel.rs `Applies`).
            assert!(chars.contains(&'*'), "{name}");
            println!("{name}: {} glyphs, {} bytes, {}", chars.len(), ttf.len(), chars.iter().collect::<String>());
            for c in 'A'..='Z' {
                let glyph = font.glyphs.iter().find(|g| g.code == u32::from(c)).unwrap();
                let loops = outline(glyph).len();
                let expected = match c {
                    'A' | 'D' | 'O' | 'P' | 'Q' | 'R' => 2,
                    'B' => 3,
                    _ => 1,
                };
                assert_eq!(loops, expected, "{name} {c}");
            }
            if let Some(out) = std::env::var_os("GRID_FONT_DUMP") {
                std::fs::write(std::path::Path::new(&out).join(format!("{name}.ttf")), ttf).unwrap();
            }
        }
    }
}
