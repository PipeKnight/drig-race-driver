//! Port side of the isolated formation check (tools/probe_grid_formation.c,
//! docs/START_FORMATION.md): writes each route's standing-start slots with a
//! car's front and half width, and the port's mode-one centre after
//! `source_vehicle::Formation` draws the lateral offset. One formation per
//! group, like the original's grid manager per race.
use grid_formats::{binxml, car_collision, grid, pssg};
use grid_tools::{car::Car, route, route::Route, source_vehicle::Formation};
use grid_world::spawn;
use std::{fs, io::Write, path::Path};

fn read(root: &Path, relative: &str) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    Ok(fs::read(root.join(relative))?)
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [root, out] = args.as_slice() else {
        return Err("usage: grid-formation GAME_ROOT local/OUT_DIR".into());
    };
    let (root, out) = (Path::new(root), Path::new(out));
    fs::create_dir_all(out)?;
    let mut inputs = fs::File::create(out.join("inputs.tsv"))?;
    let mut port = fs::File::create(out.join("port.tsv"))?;
    let car = |stem: &str| -> Result<(f32, f32), Box<dyn std::error::Error>> {
        let bytes = read(root, &Car::new(stem)?.file(".ned"))?;
        let ned = binxml::read(&bytes)?;
        let bounds = car_collision::read(&ned)?.bounds;
        Ok((bounds.max[2], bounds.max[0]))
    };
    // Groups: each route's standing grid with one car, then a mixed field
    // whose narrow and wide cars alternate on one route (draws skipped).
    let groups: [(&str, &str, &[&str]); 7] = [
        ("milan-lac", route::MILAN, &["lac"]),
        ("milan-fmj", route::MILAN, &["fmj"]),
        ("donington-lac", route::DONINGTON, &["lac"]),
        ("shibuya-lac", route::SHIBUYA, &["lac"]),
        ("detroit8-lac", route::DETROIT_STADIUM, &["lac"]),
        ("detroit8-fmj", route::DETROIT_STADIUM, &["fmj"]),
        ("shibuya-mixed", route::SHIBUYA, &["lac", "stk", "fmj"]),
    ];
    let (mut cases, mut drawn) = (0, 0);
    for (group, path, stems) in groups {
        let route = Route::new(path)?;
        let tree_bytes = read(root, &route.file("grids.pssg"))?;
        let tree = pssg::read_tree(&tree_bytes)?;
        let mut formation = Formation::default();
        for slot in 0.. {
            let name = format!("slot_{slot:02}");
            let Ok(marker) = grid::read_slot(&tree, name.as_bytes(), route.subroute()) else {
                break;
            };
            let (front, half) = car(stems[slot % stems.len()])?;
            let lateral = formation.lateral(&marker, half)?;
            drawn += usize::from(lateral != 0.);
            let centre = spawn::reference_front_aligned_center(marker.corners, front, lateral)?;
            let corners = marker.corners.iter().flatten().map(|v| format!("{v:.9e}"));
            let corners: Vec<_> = corners.collect();
            writeln!(inputs, "{group}/{name}\t{}\t{front:.9e}\t{half:.9e}", corners.join("\t"))?;
            writeln!(port, "P\t{group}/{name}\t{:08x}\t{:08x}", centre[0].to_bits(), centre[2].to_bits())?;
            cases += 1;
        }
    }
    println!("formation_cases={cases} drawn={drawn} out={}", out.display());
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("grid-formation: {error}");
        std::process::exit(1);
    }
}
