//! Decode installed track.jpk files, write them back and compare contents and bytes.
use grid_formats::{collision, jpk};
use std::{
    fs,
    path::{Path, PathBuf},
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const DONINGTON: &str = "tracks/europe/donington/route_0/track.jpk";

fn find(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            find(&entry.path(), out)?;
        } else if entry.file_name().eq_ignore_ascii_case("track.jpk") {
            out.push(entry.path());
        }
    }
    Ok(())
}

/// The rewritten archive and its chunk count. Only decoded values reach the
/// writers; no section of the original chunk is copied.
fn rewrite(original: &[u8]) -> Result<(Vec<u8>, usize)> {
    let archive = jpk::inspect(original)?;
    let mut sources = Vec::new();
    let mut payloads = Vec::new();
    for entry in &archive.entries {
        if !entry.name.ends_with(b".vcqtc")
            || entry.uncompressed_size as usize != entry.stored_data.len()
        {
            return Err("unsupported collision container entry".into());
        }
        let source = collision::read_vcqtc(&original[entry.stored_data.clone()])?.source()?;
        payloads.push(collision::write_vcqtc(&source)?);
        sources.push(source);
    }
    let files: Vec<_> = archive
        .entries
        .iter()
        .zip(&payloads)
        .map(|(e, data)| jpk::File {
            name: e.name,
            data,
            time: [e.unknown[0], e.unknown[1]],
        })
        .collect();
    let [_, _, _, high, low] = archive.unknown_header;
    let bytes = jpk::write(archive.alignment, [high, low], &files)?;
    let again = jpk::inspect(&bytes)?;
    if again.entries.len() != sources.len() {
        return Err("rewritten entry count differs".into());
    }
    for ((new, old), source) in again.entries.iter().zip(&archive.entries).zip(&sources) {
        let decoded = collision::read_vcqtc(&bytes[new.stored_data.clone()])?.source()?;
        if new.name != old.name || decoded != *source {
            return Err(format!("contents differ: {}", String::from_utf8_lossy(old.name)).into());
        }
    }
    Ok((bytes, sources.len()))
}

fn run() -> Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let all = args.get(2).is_some_and(|a| a == "--all");
    if args.len() != 2 + all as usize {
        return Err("usage: grid-track-roundtrip GAME_ROOT local/NEW_DIR [--all]".into());
    }
    let root = Path::new(&args[0]);
    let out = Path::new(&args[1]);
    let parent = out.parent().ok_or("output parent absent")?.canonicalize()?;
    if !parent.starts_with(Path::new("local").canonicalize()?) {
        return Err("output must remain under local/".into());
    }
    let out = parent.join(out.file_name().ok_or("output name absent")?);
    // Fails when it exists, so an earlier result is never overwritten.
    fs::create_dir(&out)?;

    let original = fs::read(root.join(DONINGTON))?;
    let (bytes, chunks) = rewrite(&original)?;
    fs::write(out.join("track.jpk"), &bytes)?;
    println!(
        "donington route_0: chunks={chunks} bytes={} contents=equal identical={}",
        bytes.len(),
        bytes == original
    );
    let mut failed = (bytes != original) as usize;
    if all {
        let mut paths = Vec::new();
        find(&root.join("tracks"), &mut paths)?;
        paths.sort();
        let (mut identical, mut chunks) = (0, 0);
        let mut report = String::from("path\tchunks\tresult\n");
        for path in &paths {
            let name = path.strip_prefix(root)?.display();
            let original = fs::read(path)?;
            let (count, result) = match rewrite(&original) {
                Ok((bytes, n)) if bytes == original => (n, "identical".to_string()),
                Ok((_, n)) => (n, "contents equal, bytes differ".to_string()),
                Err(e) => (0, e.to_string()),
            };
            chunks += count;
            if result == "identical" {
                identical += 1;
            } else {
                failed += 1;
                println!("{name}: {result}");
            }
            report += &format!("{name}\t{count}\t{result}\n");
        }
        fs::write(out.join("all.tsv"), report)?;
        println!(
            "all: files={} chunks={chunks} identical={identical}",
            paths.len()
        );
    }
    if failed != 0 {
        return Err(format!("{failed} round trip(s) not identical").into());
    }
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("grid-track-roundtrip: {error}");
        std::process::exit(1);
    }
}
