//! Prints the events of a front-end glyph's animations with their frames and
//! the light cues they send (docs/PAUSE_MENU.md section 3): `grid-fe-events
//! PACKAGE.pssg ROOT [ROOT ...]`, or `Anim!NN` for one animation;
//! `grid-fe-events --chars FONT.pssg ...` lists the characters of fonts.
use grid_formats::{osd, pssg};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args[1] == "--chars" {
        for path in &args[2..] {
            let bytes = std::fs::read(path).unwrap();
            match osd::read_font(&pssg::read_tree(&bytes).unwrap()) {
                Ok(font) => {
                    let mut chars: Vec<char> = font.glyphs.iter().filter_map(|g| char::from_u32(g.code)).collect();
                    chars.sort_unstable();
                    println!("{path}: {} {}", chars.len(), chars.iter().collect::<String>());
                }
                Err(e) => println!("{path}: {e}"),
            }
        }
        return;
    }
    if args[1] == "--measure" {
        let bytes = std::fs::read(&args[2]).unwrap();
        let font = osd::read_font(&pssg::read_tree(&bytes).unwrap()).unwrap();
        println!("ascender {} descender {}", font.ascender, font.descender);
        for text in &args[3..] {
            let find = |c: char| font.glyphs.iter().find(|g| g.code == u32::from(c));
            let chars: Vec<char> = text.chars().collect();
            let (mut width, mut kerned) = (0., 0.);
            let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
            for (i, c) in chars.iter().enumerate() {
                let Some(g) = find(*c) else {
                    println!("  no {c:?}");
                    continue;
                };
                width += g.advance;
                kerned += chars.get(i + 1).and_then(|n| g.kerning.iter().find(|k| k.0 == u32::from(*n))).map_or(0., |k| k.1);
                for p in &g.mesh.positions {
                    for k in 0..3 {
                        lo[k] = lo[k].min(p[k] + if k == 1 { g.bearing_y } else { 0. });
                        hi[k] = hi[k].max(p[k] + if k == 1 { g.bearing_y } else { 0. });
                    }
                }
            }
            println!("{text}: letters {} advance {width} kerning {kerned} y {}..{} z {}..{} space {:?}", chars.len(), lo[1], hi[1], lo[2], hi[2], find(' ').map(|g| g.advance));
        }
        return;
    }
    let bytes = std::fs::read(&args[1]).unwrap();
    let tree = pssg::read_tree(&bytes).unwrap();
    let scene = osd::read_scene(&tree).unwrap();
    for root in &args[2..] {
        let animations: Vec<&osd::Animation> = if root.contains('!') {
            scene.animations.iter().filter(|a| a.id == *root).collect()
        } else {
            let Some(node) = scene.node(root) else {
                println!("{root}: no such node");
                continue;
            };
            scene.root_animations(&tree, node).unwrap()
        };
        for a in animations {
            println!("{root}: {} default={} channels={}", a.id, a.default_frame, a.channels.len());
            for c in a.channels.iter().take(12) {
                let keys: Vec<_> = c.components.iter().map(|k| k.0.iter().map(|k| (k.time, k.value)).collect::<Vec<_>>()).collect();
                println!("  channel {} {:?} {:?}", c.target, c.semantic, keys);
            }
            for e in &a.external {
                println!("  external {e:?}");
            }
            for e in &a.events {
                println!("  event {e:?}");
            }
        }
    }
}
