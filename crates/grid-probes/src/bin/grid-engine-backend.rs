//! Private: one drive's engine voices as our mixer plays them, and the same voices as commands for
//! the original's OpenAL library (`tools/play_engine_commands.c`, docs/AUDIO_RESEARCH.md §61).
//! `commands.txt`: `B layer rate file`, then per 16 ms block `T ms`, `S slot layer sample` (play from
//! a sample) and `V slot pitch gain`.
use grid_tools::{
    audio_mix::{self, Camera, Table},
    car::Car,
    engine_audio::{Control, RATE},
    engine_audio_continuous::{BLOCK, Bank, Mixer},
    source_vehicle::{Controls, Runtime},
};
use std::{fmt::Write as _, fs, path::Path};

/// Pairs of the same drive: name, camera.
const VIEWS: [(&str, Camera); 2] = [("chase", Camera::Chase), ("cockpit", Camera::Internal)];

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let (root, out, stem, track) = match args.as_slice() {
        [root, out, stem] => (root, out, stem, None),
        [root, out, stem, track] => (root, out, stem, Some(track)),
        _ => return Err("usage: grid-engine-backend GAME_ROOT local/NEW_DIRECTORY CAR [CONTROLS.tsv]".into()),
    };
    let (root, out) = (Path::new(root), Path::new(out));
    fs::create_dir_all(out)?;
    let model = Car::new(stem)?;
    let bank = Bank::load(root, &model)?;
    let table = Table::load(root)?;
    // `tick rpm throttle gear`, the RPM over its maximum: a drive read from a recording.
    let given = track.map(std::fs::read_to_string).transpose()?;
    let mut controls = Vec::new();
    for line in given.iter().flat_map(|t| t.lines().skip(1)) {
        let f: Vec<f32> = line.split('\t').map(str::parse).collect::<Result<_, _>>()?;
        controls.push(Control { normalized_rpm: f[1], throttle: f[2], audible: true, generation: 0, gear: f[3] as u32 });
    }
    // The drive: 1 s at idle, 9 s of full throttle, 3 s off, 3 s of throttle again.
    let mut car = Runtime::load(root, &grid_tools::route::Route::new(grid_tools::route::DONINGTON)?, &model, "slot_00", 200679)?;
    let mut trace = String::from("tick\trpm\tthrottle\tgear\tspeed\n");
    for tick in 0..if given.is_some() { 0 } else { 1000 } {
        let throttle = if (62..625).contains(&tick) || tick >= 812 { 1. } else { 0. };
        car.tick(Controls { throttle, ..Default::default() })?;
        let words = &car.state.car.owner.vehicle;
        let control = Control::vehicle(words, throttle, true, 0);
        let speed = car.velocity().iter().map(|v| v * v).sum::<f32>().sqrt();
        writeln!(trace, "{tick}\t{}\t{throttle}\t{}\t{speed}", control.normalized_rpm, control.gear)?;
        controls.push(control);
    }
    fs::write(out.join("telemetry.tsv"), trace)?;
    let mode = audio_mix::ModeMix::default();
    for (view, camera) in VIEWS {
        let mut text = String::new();
        for layer in 0..6 {
            let (rate, pcm) = bank.recording(layer);
            let name = format!("layer{layer}.pcm");
            fs::write(out.join(&name), pcm.iter().flat_map(|v| ((v * 32768.) as i16).to_le_bytes()).collect::<Vec<_>>())?;
            writeln!(text, "B {layer} {rate} {name}")?;
        }
        for glide in [false, true] {
            let mut mixer = Mixer::new(bank.clone());
            mixer.glide = glide;
            mixer.bus_db = [audio_mix::ENGINE, audio_mix::EXHAUST].map(|g| mode.group_db(&table, camera, g, 0.));
            let (mut pcm, mut last) = (Vec::new(), [grid_tools::engine_audio_continuous::Voice::default(); 12]);
            for (k, &control) in controls.iter().enumerate() {
                for i in 0..BLOCK {
                    pcm.extend(mixer.sample(control).to_le_bytes());
                    if i > 0 || glide {
                        continue;
                    }
                    writeln!(text, "T {}", k * 16)?;
                    for (slot, last) in last.iter_mut().enumerate() {
                        let v = mixer.voice(slot);
                        let expected = last.position + last.step * (BLOCK - 1) as f64 + v.step;
                        if v.active && (!last.active || (v.position - expected).abs() > 4.) {
                            writeln!(text, "S {slot} {} {}", slot % 6, (v.position - v.step).max(0.) as u64)?;
                        }
                        if v.active && (v.gain, v.step) != (last.gain, last.step) {
                            let rate = f64::from(bank.recording(slot % 6).0);
                            writeln!(text, "V {slot} {:.6} {:.6}", v.step * f64::from(RATE) / rate, v.gain)?;
                        }
                        *last = v;
                    }
                }
            }
            assert!(mixer.failure.is_none(), "{:?}", mixer.failure);
            fs::write(out.join(format!("{view}-{}.f32", if glide { "glide" } else { "step" })), &pcm)?;
        }
        fs::write(out.join(format!("{view}.txt")), text)?;
    }
    println!("engine_backend car={stem} ticks={} rate={RATE}", controls.len());
    Ok(())
}
fn main() {
    let result = std::thread::Builder::new().stack_size(16 << 20).spawn(|| run().map_err(|e| e.to_string())).unwrap().join().unwrap();
    if let Err(e) = result {
        eprintln!("grid-engine-backend: {e}");
        std::process::exit(1);
    }
}
