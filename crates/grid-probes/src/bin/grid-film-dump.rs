//! Decodes a Bink film for a comparison with another decoder.
//!
//! Usage: grid-film-dump FILE.bik [TRACK OUT.yuv OUT.f32]
//! Prints size, length, tracks, a checksum over all pictures (planes Y, U, V without padding) and the time
//! per picture; with outputs, writes the pictures as raw yuv420p and the track as interleaved 32-bit floats.
use grid_formats::bink::{Audio, Film, Packet};
use std::{error::Error, fs::File, io::{BufReader, BufWriter, Write}, time::Instant};

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let path = args.first().ok_or("usage: grid-film-dump FILE.bik [TRACK OUT.yuv OUT.f32]")?;
    let mut film = Film::open(BufReader::new(File::open(path)?))?;
    let track: usize = args.get(1).map_or(Ok(0), |t| t.parse())?;
    let mut out = args.get(2).map(|p| File::create(p).map(BufWriter::new)).transpose()?;
    let mut audio = film.tracks.get(track).map(Audio::new).transpose()?;
    let (mut video, mut packet, mut sound) = (film.video(), Packet::default(), Vec::new());
    let (mut hash, mut sum, mut longest) = (0xcbf2_9ce4_8422_2325u64, 0., 0f64);
    for n in 0..film.frames() {
        film.read(n, &mut packet)?;
        if let (Some(audio), Some(data)) = (&mut audio, packet.sound(track)) {
            audio.decode(data, &mut sound).map_err(|e| format!("picture {n}: {e}"))?;
        }
        let from = Instant::now();
        let planes = video.decode(packet.picture()).map_err(|e| format!("picture {n}: {e}"))?;
        let ms = from.elapsed().as_secs_f64() * 1e3;
        (sum, longest) = (sum + ms, longest.max(ms));
        for (i, plane) in planes.iter().enumerate() {
            let half = usize::from(i > 0);
            for line in plane.data.chunks_exact(plane.stride).take(film.height.div_ceil(1 + half)) {
                let line = &line[..film.width.div_ceil(1 + half)];
                line.iter().for_each(|&b| hash = (hash ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
                if let Some(out) = &mut out {
                    out.write_all(line)?;
                }
            }
        }
    }
    if let Some(p) = args.get(3) {
        std::fs::write(p, sound.iter().flat_map(|s| s.to_le_bytes()).collect::<Vec<_>>())?;
    }
    println!(
        "{}x{} pictures {} rate {:?} tracks {:?} samples {} hash {hash:016x} ms {:.2} longest {longest:.2}",
        film.width, film.height, film.frames(), film.rate, film.tracks, sound.len(), sum / film.frames() as f64
    );
    Ok(())
}
