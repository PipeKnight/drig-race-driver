//! Private, read-only route reader survey. For one route, runs each reader the
//! headless race and the app use on its own file and prints `ok` or the error,
//! so a failing load names its file. `nodes` prints every PSSG node of one
//! element with its attributes, to inspect an unsupported variant.
//!
//! grid-route-readers stages GAME_ROOT ROUTE
//! grid-route-readers nodes FILE ELEMENT [LIMIT]
//! grid-route-readers streams FILE
//! grid-route-readers run GAME_ROOT ROUTE [SUBROUTE]
//! grid-route-readers lang LANGUAGE.lng PATTERN
//! grid-route-readers surfaces TRACK.JPK
//! grid-route-readers survey DIR
//!
//! `survey` runs every reader that applies to each file under DIR (two levels
//! deep) by its extension, for another EGO game's folder (DiRT 1, Dirt 3), and
//! ends with per-stage pass counts plus the texel formats and vertex streams
//! seen, so a folder's import gaps read in one run.
use grid_formats::{collision, entities, jpk, mesh, ornaments, pssg, scene, start_lights};
use grid_tools::route::Route;
use std::{error::Error, path::Path};

type Res<T> = Result<T, Box<dyn Error>>;

fn read(path: &Path) -> Res<Vec<u8>> {
    let bytes = std::fs::read(path)?;
    if bytes.len() > 256 << 20 {
        return Err("resource exceeds 256 MiB".into());
    }
    Ok(bytes)
}

fn report(stage: &str, file: &str, result: Res<String>) {
    match result {
        Ok(detail) => println!("{stage}\t{file}\tok\t{detail}"),
        Err(e) => println!("{stage}\t{file}\tERROR\t{e}"),
    }
}

fn collision_archive(bytes: &[u8]) -> Res<String> {
    let archive = jpk::inspect(bytes)?;
    let mut most = [0usize; 3];
    for (i, entry) in archive.entries.iter().enumerate() {
        let name = String::from_utf8_lossy(entry.name);
        let chunk = collision::read_vcqtc(&bytes[entry.stored_data.clone()])
            .map_err(|e| format!("entry {i} {name}: {e}"))?;
        most[0] = most[0].max(chunk.triangles.len());
        most[1] = most[1].max(chunk.positions.len());
        most[2] = most[2].max(chunk.materials.len());
    }
    grid_tools::track::Track::read(bytes)?;
    Ok(format!(
        "entries={} max_triangles={} max_vertices={} max_materials={}",
        archive.entries.len(),
        most[0],
        most[1],
        most[2]
    ))
}

fn meshes(bytes: &[u8], static_only: bool, draws: &str) -> Res<String> {
    let tree = pssg::read_tree(bytes)?;
    let sources = if static_only {
        mesh::read_static_meshes(&tree)?
    } else {
        mesh::read_meshes(&tree)?
    };
    let count = match draws {
        "object" => scene::read_object_draws(&tree, &sources)?.len(),
        _ => scene::read_static_draws(&tree, &sources)?.len(),
    };
    Ok(format!("sources={} draws={count}", sources.len()))
}

fn stages(root: &Path, route: &Route) -> Res<()> {
    let file = |name: &str| route.file(name);
    let track = |name: &str| route.track_file(name);
    let run = |stage: &str, path: String, f: &dyn Fn(&[u8]) -> Res<String>| {
        let result = read(&root.join(&path)).and_then(|b| f(&b));
        report(stage, &path, result);
    };
    run("collision", file("track.jpk"), &collision_archive);
    run("boundary", file("boundarylines.cqtc"), &|b| {
        grid_tools::cqtc_geometry::Geometry::read(b)?;
        Ok(String::new())
    });
    run("grid", file("grids.pssg"), &|b| {
        let tree = pssg::read_tree(b)?;
        grid_formats::grid::read(&tree, b"slot_00")?;
        Ok("slot_00".into())
    });
    run("progress", file("progress_track.xml"), &|_| {
        let p = grid_tools::lap_progress::load_route(root, route)?;
        Ok(format!("gates={}", p.progress.gates.len()))
    });
    run("ai", file("ai_track.xml"), &|_| {
        grid_tools::ai_driver::AiData::load(root, route.path(), "touring", "lac")?;
        Ok("touring/lac".into())
    });
    run("start_lights", track("start_lights.xml"), &|b| {
        let s = start_lights::read(&grid_formats::binxml::read(b)?)?;
        Ok(format!("{s:?}").chars().take(80).collect())
    });
    run("entities", file("objects.ens"), &|b| {
        let placements = pssg::read_tree(b)?;
        let types_bytes = read(&root.join(track("objecttypes.pssg")))?;
        let types = pssg::read_tree(&types_bytes)?;
        Ok(format!(
            "placements={}",
            entities::read(&placements, &types)?.len()
        ))
    });
    run("ornaments", file("ornaments.bin"), &|b| {
        Ok(format!(
            "prototypes={}",
            ornaments::read(b)?.prototypes.len()
        ))
    });
    run("objects_static", track("objects.pssg"), &|b| {
        meshes(b, true, "object")
    });
    run("props", file("objects.ens"), &|_| {
        let p = grid_tools::entity_geometry::Props::read_route(root, route)?;
        Ok(format!("boxes={}", p.boxes.len()))
    });
    run("tracksplit", track("tracksplit.pssg"), &|b| {
        meshes(b, false, "static")
    });
    run("land", track("land.pssg"), &|b| meshes(b, false, "static"));
    run("trees", track("trees.pssg"), &|b| meshes(b, true, "static"));
    run("sky", track("sky.pssg"), &|b| meshes(b, false, "static"));
    Ok(())
}

fn nodes(path: &Path, element: &str, limit: usize) -> Res<()> {
    let bytes = read(path)?;
    let tree = pssg::read_tree(&bytes)?;
    let schema = &tree.framing.schema;
    let attribute_name = |id: u32| {
        schema
            .iter()
            .flat_map(|e| &e.attributes)
            .find(|a| a.id == id)
            .map(|a| String::from_utf8_lossy(a.name).into_owned())
            .unwrap_or_else(|| format!("#{id}"))
    };
    let mut shown = 0;
    for (i, node) in tree.nodes.iter().enumerate() {
        if tree.name(i) != element.as_bytes() {
            continue;
        }
        if shown == limit {
            println!("...");
            break;
        }
        shown += 1;
        let parent = node
            .parent
            .map(|p| String::from_utf8_lossy(tree.name(p)).into_owned())
            .unwrap_or_default();
        let attributes: Vec<String> = node
            .attributes
            .iter()
            .map(|a| {
                let v = a.value;
                let text =
                    if v.len() > 4 && v[4..].iter().all(|c| c.is_ascii_graphic() || *c == b' ') {
                        String::from_utf8_lossy(&v[4..]).into_owned()
                    } else if v.len() == 4 {
                        let w = u32::from_be_bytes(v.try_into().unwrap());
                        format!("0x{w:08x}/{}", f32::from_bits(w))
                    } else {
                        v.iter().map(|b| format!("{b:02x}")).collect()
                    };
                format!("{}={text}", attribute_name(a.id))
            })
            .collect();
        let children: Vec<String> = node
            .children
            .iter()
            .map(|&c| String::from_utf8_lossy(tree.name(c)).into_owned())
            .collect();
        println!(
            "0x{:x}\tparent={parent}\t{}\tchildren=[{}]\tdata={}",
            node.offset,
            attributes.join(" "),
            children.join(","),
            node.data.map_or(0, <[u8]>::len)
        );
    }
    println!("shown={shown}");
    Ok(())
}

/// Collision area per surface key of one `track.jpk`, largest first. A chunk
/// with a positive material count (the later EGO variant of docs/DIRT3_STUDY.md,
/// always 16 slots) is read from a private copy with the count negated, the
/// header difference observed, and the triangles' top flag bits masked; the
/// shared reader stays GRID-only.
fn surfaces(path: &Path) -> Res<()> {
    let bytes = read(path)?;
    let archive = jpk::inspect(&bytes)?;
    let (mut areas, mut variant, mut failed) = (std::collections::BTreeMap::<String, f64>::new(), 0, 0);
    let mut top_bits = std::collections::BTreeMap::<u8, usize>::new();
    for entry in &archive.entries {
        let mut data = bytes[entry.stored_data.clone()].to_vec();
        if data.len() >= 36 && i32::from_le_bytes(data[32..36].try_into()?) > 0 {
            let n = i32::from_le_bytes(data[32..36].try_into()?);
            data[32..36].copy_from_slice(&(-n).to_le_bytes());
            variant += 1;
            // The variant also sets the top two bits of each triangle's first
            // byte (always `11` so far); the rest decodes as GRID's.
            let word = |p: usize| u32::from_le_bytes(data[p..p + 4].try_into().unwrap()) as usize;
            let (start, end) = (word(44), word(48));
            if start <= end && end <= data.len() {
                for tri in data[start..end].as_chunks_mut::<4>().0 {
                    *top_bits.entry(tri[0] >> 6).or_insert(0usize) += 1;
                    tri[0] &= 0x3f;
                }
            }
        }
        let chunk = match collision::read_vcqtc(&data) {
            Ok(chunk) => chunk,
            Err(e) => {
                failed += 1;
                println!("chunk\t{}\tERROR\t{e}", String::from_utf8_lossy(entry.name));
                continue;
            }
        };
        for t in &chunk.triangles {
            let [a, b, c] = t.indices.map(|i| chunk.positions[i as usize].map(f64::from));
            let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
            let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
            let area = 0.5 * (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            let key = String::from_utf8_lossy(&chunk.materials[t.material as usize]).into_owned();
            *areas.entry(key).or_default() += area;
        }
    }
    let total: f64 = areas.values().sum();
    let mut sorted: Vec<_> = areas.into_iter().collect();
    sorted.sort_by(|a, b| b.1.total_cmp(&a.1));
    let shares: Vec<String> = sorted
        .iter()
        .map(|(k, a)| format!("{k}={:.1}%", 100.0 * a / total.max(1e-9)))
        .collect();
    println!(
        "surfaces\t{}\tchunks={} positive_count_variant={variant} triangle_top_bits={top_bits:?} failed={failed} area_m2={total:.0}\t{}",
        path.display(),
        archive.entries.len(),
        shares.join(" ")
    );
    if failed > 0 { Err(format!("{failed} chunks failed").into()) } else { Ok(()) }
}

fn run() -> Res<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["stages", root, route] => stages(Path::new(root), &Route::new(route)?),
        ["streams", file] => streams(Path::new(file)),
        ["surfaces", file] => surfaces(Path::new(file)),
        ["lang", file, pattern] => {
            let language = grid_formats::language::read(&read(Path::new(file))?)?;
            let mut ids: Vec<&str> = language.ids().filter(|id| id.contains(pattern)).collect();
            ids.sort();
            for id in ids {
                println!("{id}\t{}", language.get(id).unwrap_or_default());
            }
            Ok(())
        }
        ["run", root, route] => run_check(Path::new(root), &Route::new(route)?),
        ["run", root, route, subroute] => {
            run_check(Path::new(root), &Route::new(route)?.with_subroute(subroute.parse()?)?)
        }
        ["survey", dir] => survey(Path::new(dir)),
        ["nodes", file, element] => nodes(Path::new(file), element, 20),
        ["nodes", file, element, limit] => nodes(Path::new(file), element, limit.parse()?),
        _ => Err(
            "usage: grid-route-readers stages GAME_ROOT ROUTE | nodes FILE ELEMENT [LIMIT] | survey DIR".into(),
        ),
    }
}

fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("grid-route-readers: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}

/// Every render stream's kind and format by data block, with the count of
/// nonfinite half2 pairs (first few raw words) and the source that uses it.
fn streams(path: &Path) -> Res<()> {
    let bytes = read(path)?;
    let tree = pssg::read_tree(&bytes)?;
    let mut blocks = std::collections::BTreeMap::new();
    for i in 0..tree.nodes.len() {
        if tree.name(i) == b"DATABLOCK" {
            blocks.insert(tree.string(i, b"id")?, i);
        }
    }
    let mut kinds = std::collections::BTreeMap::<String, usize>::new();
    for source in 0..tree.nodes.len() {
        if tree.name(source) != b"RENDERDATASOURCE" {
            continue;
        }
        let id = String::from_utf8_lossy(tree.string(source, b"id")?).into_owned();
        for &stream in &tree.nodes[source].children {
            if tree.name(stream) != b"RENDERSTREAM" {
                continue;
            }
            let reference = tree.string(stream, b"dataBlock")?;
            let block = blocks[&reference[1..]];
            let descriptors: Vec<_> = tree.nodes[block]
                .children
                .iter()
                .copied()
                .filter(|&i| tree.name(i) == b"DATABLOCKSTREAM")
                .collect();
            let descriptor = descriptors[tree.integer(stream, b"subStream")? as usize];
            let kind =
                String::from_utf8_lossy(tree.string(descriptor, b"renderType")?).into_owned();
            let format =
                String::from_utf8_lossy(tree.string(descriptor, b"dataType")?).into_owned();
            *kinds.entry(format!("{kind}/{format}")).or_default() += 1;
            let data_node = tree.nodes[block]
                .children
                .iter()
                .copied()
                .find(|&i| tree.name(i) == b"DATABLOCKDATA")
                .ok_or("no data")?;
            let data = tree.nodes[data_node].data.ok_or("no raw data")?;
            let count = tree.integer(block, b"elementCount")? as usize;
            let offset = tree.integer(descriptor, b"offset")? as usize;
            let stride = tree.integer(descriptor, b"stride")? as usize;
            if format == "half2" {
                let mut bad = Vec::new();
                for i in 0..count {
                    let p = i * stride + offset;
                    let w = [
                        u16::from_be_bytes([data[p], data[p + 1]]),
                        u16::from_be_bytes([data[p + 2], data[p + 3]]),
                    ];
                    if w.iter().any(|h| h & 0x7c00 == 0x7c00) {
                        bad.push((i, w));
                    }
                }
                if !bad.is_empty() {
                    let sample: Vec<String> = bad
                        .iter()
                        .take(4)
                        .map(|(i, w)| format!("{i}:{:04x},{:04x}", w[0], w[1]))
                        .collect();
                    println!(
                        "nonfinite_half2\tsource={id}\tstream={kind}\tblock=0x{:x}\tdata=0x{:x}\tbad={}/{count}\t{}",
                        tree.nodes[block].offset,
                        tree.nodes[data_node].offset,
                        bad.len(),
                        sample.join(" ")
                    );
                }
            }
            if !matches!(
                (kind.as_str(), format.as_str()),
                (
                    "Vertex" | "Normal" | "Tangent" | "Binormal" | "SkinnableVertex",
                    "float3"
                ) | ("ST", "float2" | "half2")
                    | ("SkinIndices", "float")
                    | ("Color", _)
                    | ("Tangent" | "Binormal", _)
            ) {
                println!(
                    "unsupported\tsource={id}\tstream={kind}/{format}\tdescriptor=0x{:x}\toffset={offset}\tstride={stride}\tcount={count}",
                    tree.nodes[descriptor].offset
                );
            }
        }
    }
    for (k, n) in kinds {
        println!("kind\t{k}\t{n}");
    }
    Ok(())
}

/// A route's run: its start gate frame, the signed distance of each grid
/// slot from it (negative behind) and the run length.
fn run_check(root: &Path, route: &Route) -> Res<()> {
    let prepared = grid_tools::lap_progress::load_route(root, route)?;
    let p = &prepared.progress;
    let (center, normal) = prepared.course.gate_frame(0).ok_or("no gate")?;
    println!(
        "kind={:?} open={} gates={} run={:.2} start=({:.1},{:.1},{:.1}) normal=({:.3},{:.3}) splits={:?}",
        p.kind,
        prepared.course.is_open(),
        p.gates.len(),
        p.total_distance,
        center[0],
        center[1],
        center[2],
        normal[0],
        normal[1],
        p.routes[0].splits.iter().map(|s| (s.kind, s.gate)).collect::<Vec<_>>()
    );
    let bytes = read(&root.join(route.file("grids.pssg")))?;
    let tree = pssg::read_tree(&bytes)?;
    for slot in 0..12 {
        let name = format!("slot_{slot:02}");
        let Ok(m) = grid_formats::grid::read_slot(&tree, name.as_bytes(), route.subroute()) else {
            break;
        };
        let c = m.center.map(f64::from);
        let ahead = (c[0] - center[0]) * normal[0] + (c[2] - center[2]) * normal[1];
        println!("{name} centre=({:.1},{:.1},{:.1}) ahead_of_start={ahead:.2}", c[0], c[1], c[2]);
    }
    let line = grid_tools::ai_driver::Line::load_route(root, route)?;
    println!("ai_line open={} length={:.2}", line.is_open(), line.length);
    Ok(())
}

fn files_under(dir: &Path, depth: usize, out: &mut Vec<std::path::PathBuf>) -> Res<()> {
    let mut entries: Vec<_> = std::fs::read_dir(dir)?.collect::<Result<_, _>>()?;
    entries.sort_by_key(|e| e.path());
    for entry in entries {
        let path = entry.path();
        if path.is_dir() {
            if depth > 0 {
                files_under(&path, depth - 1, out)?;
            }
        } else if out.len() < 2000 {
            out.push(path);
        }
    }
    Ok(())
}

fn short(e: impl std::fmt::Display) -> String {
    let text = e.to_string();
    text.chars().take(90).collect()
}

/// Every reader that applies to one file, as (stage, result) pairs, with the
/// texel formats and vertex streams of a PSSG added to the histograms.
fn survey_file(
    path: &Path,
    formats: &mut std::collections::BTreeMap<String, usize>,
    streams: &mut std::collections::BTreeMap<String, usize>,
) -> Vec<(&'static str, Res<String>)> {
    use grid_formats::{binxml, cqtc, material, texture, tree_placements, tuning};
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let bytes = match read(path) {
        Ok(bytes) => bytes,
        Err(e) => return vec![("read", Err(e))],
    };
    let mut out: Vec<(&'static str, Res<String>)> = Vec::new();
    match ext.as_str() {
        "pssg" => {
            let tree = match pssg::read_tree(&bytes) {
                Ok(tree) => tree,
                Err(e) => return vec![("tree", Err(e.into()))],
            };
            out.push(("tree", Ok(format!("nodes={}", tree.nodes.len()))));
            for i in 0..tree.nodes.len() {
                if let Ok(f) = tree.string(i, b"texelFormat") {
                    *formats.entry(String::from_utf8_lossy(f).into_owned()).or_default() += 1;
                }
                if let (Ok(k), Ok(t)) = (tree.string(i, b"renderType"), tree.string(i, b"dataType")) {
                    let key = format!("{}:{}", String::from_utf8_lossy(k), String::from_utf8_lossy(t));
                    *streams.entry(key).or_default() += 1;
                }
            }
            out.push(("textures", texture::read_textures(&tree).map(|t| format!("n={}", t.len())).map_err(Into::into)));
            out.push(("bindings", material::read_texture_bindings(&tree).map(|b| format!("n={}", b.len())).map_err(Into::into)));
            out.push(("static", static_stage(&tree)));
            out.push(("object", object_stage(&tree)));
            out.push(("skinned", skinned_stage(&tree)));
        }
        "cqtc" => {
            out.push(("cqtc", cqtc::read(&bytes).map(|_| String::new()).map_err(Into::into)));
            out.push(("boundary", grid_tools::cqtc_geometry::Geometry::read(&bytes).map(|_| String::new()).map_err(|e| short(e).into())));
        }
        "jpk" => out.push(("collision", collision_archive(&bytes))),
        "bin" => {
            out.push(("ornaments", ornaments::read(&bytes).map(|_| String::new()).map_err(Into::into)));
            out.push(("trees_bin", tree_placements::read(&bytes).map(|_| String::new()).map_err(Into::into)));
        }
        "csv" => out.push(("tuning", tuning::read(&bytes).map(|t| {
            let widest = t.rows.iter().map(|r| r.fields.len()).max().unwrap_or(0);
            format!("rows={} fields={widest}", t.rows.len())
        }).map_err(Into::into))),
        "xml" | "ned" | "ait" | "avt" | "ens" => out.push(("bxml", match binxml::read(&bytes) {
            Ok(_) => Ok(String::from("binary")),
            Err(e) if bytes.trim_ascii_start().starts_with(b"<") || bytes.starts_with(&[0xEF, 0xBB, 0xBF]) => {
                let text = String::from_utf8_lossy(&bytes[..bytes.len().min(200)]).into_owned();
                let tag = text.split('<').filter(|t| !t.starts_with('?') && !t.starts_with('!')).nth(1).unwrap_or("");
                let name = tag.split(|c: char| c == '>' || c.is_ascii_whitespace()).next().unwrap_or("");
                Err(format!("text XML <{name}> ({})", short(e)).into())
            }
            Err(e) => Err(e.into()),
        })),
        _ => {}
    }
    out
}

fn static_stage(tree: &pssg::Tree<'_>) -> Res<String> {
    let m = mesh::read_static_meshes(tree)?;
    let d = scene::read_static_draws(tree, &m)?;
    Ok(format!("meshes={} draws={}", m.len(), d.len()))
}

fn object_stage(tree: &pssg::Tree<'_>) -> Res<String> {
    let m = mesh::read_object_meshes(tree)?;
    let d = scene::read_object_draws(tree, &m)?;
    Ok(format!("meshes={} draws={}", m.len(), d.len()))
}

fn skinned_stage(tree: &pssg::Tree<'_>) -> Res<String> {
    let m = mesh::read_meshes(tree)?;
    let d = scene::read_draws(tree, &m, b"LOD0_")?;
    Ok(format!("meshes={} draws={}", m.len(), d.len()))
}

fn survey(dir: &Path) -> Res<()> {
    let mut files = Vec::new();
    files_under(dir, 2, &mut files)?;
    let (mut formats, mut streams) = (Default::default(), Default::default());
    let mut totals: std::collections::BTreeMap<&str, [usize; 2]> = Default::default();
    for path in &files {
        let results = survey_file(path, &mut formats, &mut streams);
        if results.is_empty() {
            continue;
        }
        let name = path.strip_prefix(dir).unwrap_or(path).display().to_string();
        let mut line = String::new();
        for (stage, result) in results {
            let total = totals.entry(stage).or_default();
            match result {
                Ok(detail) => {
                    total[0] += 1;
                    line += &format!(" {stage}=ok{}", if detail.is_empty() { String::new() } else { format!("({detail})") });
                }
                Err(e) => {
                    total[1] += 1;
                    line += &format!(" {stage}=ERR[{}]", short(e));
                }
            }
        }
        println!("file\t{name}\t{line}");
    }
    for (stage, [ok, err]) in totals {
        println!("stage\t{stage}\tok={ok}\terr={err}");
    }
    for (format, n) in formats {
        println!("texel\t{format}\t{n}");
    }
    for (stream, n) in streams {
        println!("stream\t{stream}\t{n}");
    }
    Ok(())
}
