//! Track collision as an editable mesh: export, build, add a test bump, compare.
use grid_formats::{
    ai, binxml,
    collision,
    collision_build::{self, Mesh},
    grid, jpk, pssg,
};
use grid_world::{candidate_grid::Grid, grid_population, packed_query, packed_world, rectangle_cull::Cache};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

const USAGE: &str = "usage:
  grid-track-mesh export TRACK.jpk local/OUT.obj
  grid-track-mesh build IN.obj local/OUT.jpk [BOUNDS_FROM.jpk]
  grid-track-mesh bump ROUTE_DIR local/OUT.obj METRES_AHEAD_OF_POLE HEIGHT
  grid-track-mesh compare A.jpk B.jpk";

struct Chunk {
    bounds: [f32; 6],
    positions: Vec<[f32; 3]>,
    triangles: Vec<[u16; 3]>,
    materials: Vec<[u8; 4]>,
    nodes: Vec<u16>,
    leaves: BTreeMap<usize, Vec<u16>>,
}

/// An archive placed and queried as the game's loader does it.
struct World {
    grid: Grid,
    chunks: Vec<Chunk>,
}

#[derive(Clone, Copy)]
struct Hit {
    at: [f32; 3],
    normal: [f32; 3],
    material: [u8; 4],
}

impl World {
    fn read(path: &Path) -> Result<Self> {
        let bytes = fs::read(path)?;
        let mut paths = Vec::new();
        let mut chunks = Vec::new();
        for (i, entry) in jpk::inspect(&bytes)?.entries.iter().enumerate() {
            let place = grid_population::Path::from_name(std::str::from_utf8(entry.name)?);
            paths.push((i as u32 + 1, place.map_err(|e| e.0)?));
            let c = collision::read_vcqtc(&bytes[entry.stored_data.clone()])?;
            chunks.push(Chunk {
                bounds: c.bounds,
                triangles: c.triangles.iter().map(|t| t.indices).collect(),
                materials: c.triangles.iter().map(|t| c.materials[t.material as usize]).collect(),
                positions: c.positions,
                nodes: c.nodes,
                leaves: c.references,
            });
        }
        let b = chunks.first().ok_or("empty archive")?.bounds;
        let grid = grid_population::build([b[0], b[2], b[3], b[5]], &paths).map_err(|e| e.0)?;
        Ok(Self { grid, chunks })
    }

    fn ray(&self, from: [f32; 3], to: [f32; 3]) -> Result<Option<Hit>> {
        let shape = |i: usize| {
            let c = &self.chunks[i];
            packed_world::Shape {
                id: i as u32 + 1,
                mesh: packed_query::Mesh {
                    bounds: c.bounds,
                    vertices: &c.positions,
                    triangles: &c.triangles,
                    nodes: &c.nodes,
                    leaves: &c.leaves,
                },
                materials: &c.materials,
            }
        };
        let [start, end] = [from, to].map(|p| [p[0], p[1], p[2], 1.]);
        let found =
            packed_world::query_sequential(&self.grid, self.chunks.len(), shape, start, end, &mut Cache::default())
                .map_err(|e| e.0)?;
        Ok(found.hit.map(|h| Hit {
            at: std::array::from_fn(|i| from[i] + (to[i] - from[i]) * h.contact.fraction),
            normal: std::array::from_fn(|i| h.contact.normal[i]),
            material: h.contact.material,
        }))
    }

    /// Each triangle once: chunks repeat the ones on their borders.
    fn mesh(&self) -> Mesh {
        let mut mesh = Mesh::default();
        let mut index = HashMap::new();
        let mut seen = HashSet::new();
        for c in &self.chunks {
            for (t, key) in c.triangles.iter().zip(&c.materials) {
                let mut corners = t.map(|v| {
                    let p = c.positions[v as usize];
                    *index.entry(p.map(f32::to_bits)).or_insert_with(|| {
                        mesh.positions.push(p);
                        mesh.positions.len() as u32 - 1
                    })
                });
                let first = (0..3).min_by_key(|&i| corners[i]).unwrap_or(0);
                corners.rotate_left(first);
                if seen.insert((corners, *key)) {
                    mesh.triangles.push((corners, *key));
                }
            }
        }
        mesh
    }
}

/// New files under local/ only.
fn output(path: &str) -> Result<PathBuf> {
    let path = Path::new(path);
    let parent = path.parent().ok_or("output parent absent")?.canonicalize()?;
    if !parent.starts_with(Path::new("local").canonicalize()?) {
        return Err("output must remain under local/".into());
    }
    let path = parent.join(path.file_name().ok_or("output name absent")?);
    if path.exists() {
        return Err("output exists already".into());
    }
    Ok(path)
}

fn export(track: &str, out: &str) -> Result<()> {
    let out = output(out)?;
    let mesh = World::read(Path::new(track))?.mesh();
    fs::write(out, collision_build::write_obj(&mesh))?;
    println!("exported vertices={} triangles={}", mesh.positions.len(), mesh.triangles.len());
    Ok(())
}

fn build(obj: &str, out: &str, bounds_from: Option<&String>) -> Result<()> {
    let out = output(out)?;
    let mesh = collision_build::read_obj(&fs::read_to_string(obj)?)?;
    let bounds = match bounds_from {
        Some(path) => World::read(Path::new(path))?.chunks[0].bounds,
        None => collision_build::padded_bounds(&mesh),
    };
    let built = collision_build::build(&mesh, bounds)?;
    let bytes = collision_build::archive(&built.chunks, [0; 2])?;
    fs::write(&out, &bytes)?;
    World::read(&out)?;
    let most = |f: &dyn Fn(&collision::Source) -> usize| built.chunks.iter().map(|(_, s)| f(s)).max().unwrap_or(0);
    println!(
        "built triangles={} dropped={} chunks={} largest_chunk={} most_vertices={} bytes={}",
        mesh.triangles.len(),
        built.dropped,
        built.chunks.len(),
        most(&|s| s.triangles.len()),
        most(&|s| s.vertices.len()),
        bytes.len()
    );
    Ok(())
}

/// The route's mesh with a smooth bump over the whole track width: 12 m up,
/// 10 m flat, 12 m down. It follows the road below and lies on top of it.
fn bump(route: &str, out: &str, ahead: &str, height: &str) -> Result<()> {
    let out = output(out)?;
    let (ahead, height): (f32, f32) = (ahead.parse()?, height.parse()?);
    if !(0. ..=2.).contains(&height) || !ahead.is_finite() {
        return Err("the height must be 0 to 2 metres".into());
    }
    let route = Path::new(route);
    let world = World::read(&route.join("track.jpk"))?;
    let grids = fs::read(route.join("grids.pssg"))?;
    let slot = grid::read_slot(&pssg::read_tree(&grids)?, b"slot_00", 0)?;
    let lines = fs::read(route.join("ai_track.xml"))?;
    let gates = ai::track(&binxml::read(&lines)?)?.gates;
    let target = [slot.center[0] + slot.forward[0] * ahead, slot.center[2] + slot.forward[2] * ahead];
    let middle = |g: &ai::Gate| {
        let across = (g.left_track_limit + g.right_track_limit) / 2.;
        [g.position[0] + g.normal[0] * across, g.position[2] + g.normal[2] * across]
    };
    let distance = |g: &ai::Gate| (middle(g)[0] - target[0]).hypot(middle(g)[1] - target[1]);
    let gate = gates.iter().min_by(|a, b| distance(a).total_cmp(&distance(b))).ok_or("no AI gates")?;
    let n = [gate.normal[0], gate.normal[2]];
    let mut f = [-n[1], n[0]];
    if f[0] * slot.forward[0] + f[1] * slot.forward[2] < 0. {
        f = f.map(|v| -v);
    }
    let (low, high) = (
        gate.left_track_limit.min(gate.right_track_limit),
        gate.left_track_limit.max(gate.right_track_limit),
    );
    let columns = (high - low).ceil() as usize;
    let ease = |t: f32| t * t * (3. - 2. * t);
    let mut mesh = world.mesh();
    let first = mesh.positions.len() as u32;
    for row in 0..=34 {
        let along = row as f32 - 17.;
        let rise = ease(((17. - along.abs()) / 12.).min(1.));
        for column in 0..=columns {
            let across = low + (high - low) * column as f32 / columns as f32;
            let side = ease((across - low).min(high - across).clamp(0., 1.));
            let x = gate.position[0] + n[0] * across + f[0] * along;
            let z = gate.position[2] + n[1] * across + f[1] * along;
            let y = gate.position[1];
            let road = world.ray([x, y + 5., z], [x, y - 10., z])?.ok_or("no road below the bump")?;
            // The rim lies just below the road, so that no edge stands out.
            mesh.positions.push([x, road.at[1] + height * rise * side - 0.03 * (1. - rise * side), z]);
        }
    }
    let width = columns as u32 + 1;
    for row in 0..34 {
        for column in 0..columns as u32 {
            let a = first + row * width + column;
            for corners in [[a, a + 1, a + width], [a + 1, a + width + 1, a + width]] {
                let p = corners.map(|c| mesh.positions[c as usize]);
                // The Y of (b - a) x (c - a) must point up.
                let up = (p[1][2] - p[0][2]) * (p[2][0] - p[0][0]) - (p[1][0] - p[0][0]) * (p[2][2] - p[0][2]);
                let [a, b, c] = corners;
                mesh.triangles.push((if up > 0. { [a, b, c] } else { [a, c, b] }, *b"STDR"));
            }
        }
    }
    fs::write(out, collision_build::write_obj(&mesh))?;
    let centre = middle(gate);
    println!(
        "bump height={height} width={:.1} centre={:.1},{:.1} from_pole={:.1}",
        high - low,
        centre[0],
        centre[1],
        (centre[0] - slot.center[0]).hypot(centre[1] - slot.center[2])
    );
    Ok(())
}

#[derive(Default, Debug)]
struct Tally {
    rays: usize,
    both_hit: usize,
    only_a: usize,
    only_b: usize,
    moved: usize,
    normal: usize,
    surface: usize,
    furthest: f32,
    /// X and Z of the rays that differ.
    area: Option<[f32; 4]>,
}

impl Tally {
    fn add(&mut self, from: [f32; 3], to: [f32; 3], a: Option<Hit>, b: Option<Hit>) {
        self.rays += 1;
        let same = match (a, b) {
            (None, None) => true,
            (Some(_), None) => {
                self.only_a += 1;
                false
            }
            (None, Some(_)) => {
                self.only_b += 1;
                false
            }
            (Some(a), Some(b)) => {
                self.both_hit += 1;
                let distance = (0..3).map(|i| (a.at[i] - b.at[i]).powi(2)).sum::<f32>().sqrt();
                self.furthest = self.furthest.max(distance);
                let turned = (0..3).any(|i| (a.normal[i] - b.normal[i]).abs() > 0.02);
                self.moved += usize::from(distance > 0.002);
                self.normal += usize::from(turned);
                self.surface += usize::from(a.material != b.material);
                distance <= 0.002
            }
        };
        if !same {
            let (x, z) = ((from[0] + to[0]) / 2., (from[2] + to[2]) / 2.);
            let old = self.area.unwrap_or([x, z, x, z]);
            self.area = Some([old[0].min(x), old[1].min(z), old[2].max(x), old[3].max(z)]);
        }
    }

    fn join(mut self, o: Self) -> Self {
        self.rays += o.rays;
        self.both_hit += o.both_hit;
        self.only_a += o.only_a;
        self.only_b += o.only_b;
        self.moved += o.moved;
        self.normal += o.normal;
        self.surface += o.surface;
        self.furthest = self.furthest.max(o.furthest);
        self.area = match (self.area, o.area) {
            (Some(a), Some(b)) => Some([a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]),
            (a, b) => a.or(b),
        };
        self
    }
}

/// Casts the same rays at both: down through every triangle's middle, and
/// level and slanted ones beside it, as walls are met.
fn compare(a: &str, b: &str) -> Result<()> {
    let (a, b) = (World::read(Path::new(a))?, World::read(Path::new(b))?);
    let mesh = a.mesh();
    let middles: Vec<[f32; 3]> = mesh
        .triangles
        .iter()
        .map(|(t, _)| {
            let p = t.map(|c| mesh.positions[c as usize]);
            std::array::from_fn(|k| (p[0][k] + p[1][k] + p[2][k]) / 3.)
        })
        .collect();
    let kinds = ["down", "level", "slanted"];
    for (kind, name) in kinds.iter().enumerate() {
        let part = middles.len().div_ceil(6);
        let tally = std::thread::scope(|scope| -> Result<Tally> {
            let work: Vec<_> = middles
                .chunks(part)
                .map(|part| {
                    let (a, b) = (&a, &b);
                    scope.spawn(move || -> Result<Tally> {
                        let mut tally = Tally::default();
                        for (i, m) in part.iter().enumerate() {
                            let turn = i as f32 * 2.399;
                            let (x, z) = (turn.cos() * 1.5, turn.sin() * 1.5);
                            let (from, to) = match kind {
                                0 => ([m[0], m[1] + 1.5, m[2]], [m[0], m[1] - 1.5, m[2]]),
                                1 => ([m[0] - x, m[1], m[2] - z], [m[0] + x, m[1], m[2] + z]),
                                _ => ([m[0] - x, m[1] + 1., m[2] - z], [m[0] + x, m[1] - 1., m[2] + z]),
                            };
                            tally.add(from, to, a.ray(from, to)?, b.ray(from, to)?);
                        }
                        Ok(tally)
                    })
                })
                .collect();
            let mut all = Tally::default();
            for thread in work {
                all = all.join(thread.join().map_err(|_| "comparison thread failed")??);
            }
            Ok(all)
        })?;
        println!("{name}: {tally:?}");
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match words[..] {
        ["export", track, out] => export(track, out),
        ["build", obj, out] | ["build", obj, out, _] => build(obj, out, args.get(3)),
        ["bump", route, out, ahead, height] => bump(route, out, ahead, height),
        ["compare", a, b] => compare(a, b),
        _ => Err(USAGE.into()),
    };
    if let Err(error) = result {
        eprintln!("grid-track-mesh: {error}");
        std::process::exit(1);
    }
}
