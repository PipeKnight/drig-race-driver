//! Private offline render of the player's damage and suspension sounds
//! (`damage_audio`, docs/AUDIO_RESEARCH.md §27) for listening checks. An
//! authored 16 s script, one vehicle tick (16 ms) at a time, through the
//! collision mixer, heard from the Lacetti's mounted bumper view (Normal mode,
//! Bonnet audio camera):
//! 0–4 s engine damage loop (temperature level 0.6, revs 0.3 → 1.0);
//! 4–8 s braking from 30 m/s with every brake damaged (0.6);
//! 8–12 s steering swept ±0.6 with rear wheel 3 damaged (0.5);
//! 12–16 s suspension travel bumps (alternately 8 and 20 cm) at 20 m/s with the
//! suspension damaged (0.8).
//! `off.wav` plays the same script with every damage level 0 (only the
//! suspension bumps sound), `on.wav` with the damage. Mono: the left channel
//! with centred pan.
//!
//! `damage_view` lines: each damage sound alone in the chase, bonnet and
//! cockpit audio cameras (docs/AUDIO_RESEARCH.md §59): its mix group and level,
//! the distance and its level, the camera filter's gain at 5 kHz, and what is
//! heard, in all and above 2.5 kHz. `in_car_db` is the level above 2.5 kHz
//! with the InCar filter, which every one of them had before §59.
use grid_tools::{
    audio_mix::{self, Camera, CameraFilter, FilterGroup, Lowpass, Table},
    car::Car,
    collision_audio::{Bank, DISPLACEMENT, LOOP_SLOTS, Listener, Mixer, PANEL_COLL, WHEEL_OFF, WORLD_COLL},
    damage_audio::{self, Damage, Input, Place},
    extra_damage_audio as extra,
    engine_audio::RATE,
    engine_audio_continuous::{BLOCK, Bank as EngineBank},
    speaker_pan::front,
};
use std::{fs, io::Write, path::Path};

fn wave(path: &Path, pcm: &[i16]) -> Result<(), Box<dyn std::error::Error>> {
    let bytes = (pcm.len() * 2) as u32;
    let mut out = fs::OpenOptions::new().write(true).create_new(true).open(path)?;
    out.write_all(b"RIFF")?;
    out.write_all(&(bytes + 36).to_le_bytes())?;
    out.write_all(b"WAVEfmt ")?;
    out.write_all(&16u32.to_le_bytes())?;
    out.write_all(&1u16.to_le_bytes())?;
    out.write_all(&1u16.to_le_bytes())?;
    out.write_all(&RATE.to_le_bytes())?;
    out.write_all(&(RATE * 2).to_le_bytes())?;
    out.write_all(&2u16.to_le_bytes())?;
    out.write_all(&16u16.to_le_bytes())?;
    out.write_all(b"data")?;
    out.write_all(&bytes.to_le_bytes())?;
    for word in pcm {
        out.write_all(&word.to_le_bytes())?;
    }
    Ok(())
}

/// Ticks of the script (16 s).
const TICKS: usize = 1000;
/// Wheel anchors in the car frame [authored: Lacetti-like track and base].
const WHEELS: [[f32; 3]; 4] = [[-0.75, 0.3, 1.3], [0.75, 0.3, 1.3], [-0.75, 0.3, -1.3], [0.75, 0.3, -1.3]];

/// The authored input of tick `k`, with or without damage.
fn script(k: usize, damaged: bool) -> Input {
    let t = k as f32 * 0.016;
    let d = |v: f32| if damaged { v } else { 0. };
    let mut input = Input { grounded: [true; 4], ..Input::default() };
    match k {
        0..250 => {
            input.engine = d(0.6);
            input.revs = 0.3 + 0.7 * (t / 4.);
            input.speed = 10.;
        }
        250..500 => {
            input.brake = 0.8;
            input.brake_damage = [d(0.6); 4];
            input.speed = (30. - 25. * (t - 4.) / 4.).max(0.);
        }
        500..750 => {
            input.steering = 0.6 * (std::f32::consts::TAU * 0.5 * (t - 8.)).sin();
            input.wheel_damage[3] = d(0.5);
            input.speed = 15.;
        }
        _ => {
            input.speed = 20.;
            input.suspension_damage = [d(0.8); 4];
            // A bump every 0.5 s, alternately small and hard: up over two
            // ticks (4 or 10 cm a tick, above SuspensionUp's soft minVel 2 a
            // frame), back over four.
            let phase = (k - 750) % 31;
            let step = if ((k - 750) / 31).is_multiple_of(2) { 0.04 } else { 0.1 };
            let h = match phase {
                0 => step,
                1 => 2. * step,
                2..6 => 2. * step * (1. - 0.25 * (phase - 1) as f32),
                _ => 0.,
            };
            input.travel = [h, h, h * 0.5, h * 0.5];
        }
    }
    input
}

/// One sound alone: name, mix group, place, looped, and (variety, dB, pitch).
struct Alone {
    name: &'static str,
    group: usize,
    at: [f32; 3],
    looped: bool,
    voice: (String, f32, f32),
}

/// RMS in dBFS, and the RMS above 2.5 kHz (two one-pole high-passes).
fn levels(pcm: &[f32]) -> [f32; 2] {
    let a = (-std::f32::consts::TAU * 2500. / RATE as f32).exp();
    let (mut low, mut all, mut high) = ([0f32; 2], 0f64, 0f64);
    for &v in pcm {
        low[0] = (1. - a) * v + a * low[0];
        let h = v - low[0];
        low[1] = (1. - a) * h + a * low[1];
        let h = h - low[1];
        all += f64::from(v * v);
        high += f64::from(h * h);
    }
    [all, high].map(|s| (10. * (s / pcm.len() as f64).max(1e-12).log10()) as f32)
}

/// The `damage_view` lines: 2 s of each sound in each audio camera.
fn views(bank: &std::sync::Arc<Bank>, table: &Table, engine: &EngineBank, ears: [(Camera, [f32; 3]); 3], in_car_treble: f32) {
    let info = |name: &str, x: f32| bank.infos.get(name).map(|c| (c.variety.clone(), c.at(x)));
    let alone = |name, group, at, looped, variety: String, db, pitch| Alone { name, group, at, looped, voice: (variety, db, pitch) };
    // A part of this material at 40 m/s, once its loop has swelled.
    let loudest = |material| {
        let mut input = extra::Input::default();
        input.touching.slide(material, 40., true, false);
        let mut car = extra::Extra::default();
        let l = (0..60).filter_map(|_| car.frame(bank, &input, true, 0.016).loops.pop()).last()?;
        Some((l.variety, l.volume_db, l.pitch))
    };
    let sounds = [
        // 0.5·(1 − 0.2)² of the loop at full revs: its loudest at level 1.
        Some(alone("engine_loop", audio_mix::ENGINE, engine.emitters[0], true, damage_audio::ENGINE_LOOP.into(), -3.9, 1.)),
        info(damage_audio::STEAM, 1.).map(|(v, (db, p))| alone("steam", audio_mix::GEARBOX, engine.gearbox, true, v, db, p)),
        info(damage_audio::GEAR, 1.).map(|(v, (db, p))| alone("gear_clunk", audio_mix::GEARBOX, engine.gearbox, false, v, db, p)),
        Some(alone("engine_blow", audio_mix::ENGINE, engine.emitters[0], false, damage_audio::ENGINE_BLOW.into(), 0., 1.)),
        Some(alone("tyre_burst", audio_mix::WHEELS, WHEELS[1], false, WHEEL_OFF.into(), 0., 1.)),
        info("BumperDangling", f32::MAX).map(|(v, (db, p))| alone("bumper_rattle", PANEL_COLL, [0., 0.4, -2.2], false, v, db, p)),
        // The extra damage sounds (§60) at their loudest.
        Some(alone("extra_burst", audio_mix::WHEELS, WHEELS[1], false, extra::burst(bank).0.into(), extra::burst(bank).1, 1.)),
        loudest(extra::Material::Body).map(|(v, db, p)| alone("extra_drag_body", PANEL_COLL, [0., 0.2, -2.1], true, v, db, p)),
        loudest(extra::Material::Steel).map(|(v, db, p)| alone("extra_drag_steel", PANEL_COLL, [0., 0.2, -2.1], true, v, db, p)),
        loudest(extra::Material::Pipe).map(|(v, db, p)| alone("extra_drag_pipe", PANEL_COLL, [0., 0.2, -2.1], true, v, db, p)),
        Some(alone("bumper_impact_removed", WORLD_COLL, [0., 0.1, -2.2], false, "CBumperHard".into(), 0., 1.)),
    ]
    .into_iter()
    .flatten();
    for sound in sounds {
        for (camera, ear) in ears {
            let Some(v) = bank.varieties.get(&sound.voice.0) else { continue };
            let mode = audio_mix::ModeMix::default();
            let distance = (0..3).map(|k| (sound.at[k] - ear[k]).powi(2)).sum::<f32>().sqrt();
            let (group_db, distance_db) =
                (mode.group_db(table, camera, sound.group, 0.), audio_mix::distance_db(distance, v.min_distance, v.max_distance));
            let mut filter = CameraFilter::default();
            for _ in 0..40 {
                filter.update(camera == Camera::Internal, in_car_treble, 1., Some(0.));
            }
            let own = FilterGroup::of(sound.group);
            let heard = [own, FilterGroup::InCar].map(|filter_group| {
                let mut mixer = Mixer::new(bank.clone(), RATE);
                let gain = audio_mix::backend_gain(sound.voice.1, group_db, distance_db);
                if sound.looped {
                    mixer.looped(LOOP_SLOTS, &sound.voice.0, sound.voice.2, gain, front([1.; 2]));
                } else {
                    mixer.start(&sound.voice.0, sound.voice.2, gain, front([1.; 2]));
                }
                let mut low = Lowpass::default();
                low.set(filter.gain_hf(filter_group), RATE as f32);
                // A loop glides to its first level.
                let skip = if sound.looped { RATE as usize / 4 } else { 0 };
                let pcm: Vec<f32> = (0..2 * RATE as usize).map(|_| low.process(mixer.sample()[0])).skip(skip).collect();
                levels(&pcm)
            });
            println!(
                "damage_view sound={} camera={camera:?} filter={own:?} group_db={group_db:.1} distance={distance:.2} distance_db={} gain_hf={:.2} heard_db={:.1} above_2500_db={:.1} in_car_db={:.1}",
                sound.name,
                distance_db.map_or("silent".into(), |d| format!("{d:.1}")),
                filter.gain_hf(own),
                heard[0][0],
                heard[0][1],
                heard[1][1],
            );
        }
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() != 2 {
        return Err("usage: grid-damage-audio GAME_ROOT local/NEW_DIRECTORY".into());
    }
    let root = Path::new(&args[0]);
    let out = Path::new(&args[1]);
    let local = Path::new("local").canonicalize()?;
    if out.exists() || !out.parent().ok_or("output parent")?.canonicalize()?.starts_with(&local) {
        return Err("new private output required".into());
    }
    let car = Car::default();
    let engine = EngineBank::load(root, &car)?;
    let bank = Bank::load(root)?;
    let table = Table::load(root)?;
    let views = fs::read(root.join(format!("cars/{}/cameras.xml", car.stem())))?;
    let views = grid_formats::vehicle_views::read(&views)?;
    let mounted: Vec<_> = views
        .views
        .iter()
        .filter(|v| v.kind == grid_formats::vehicle_views::Kind::Mounted)
        .filter_map(|v| Some((v.ident.as_str(), v.vector("offset")?)))
        .collect();
    let (view, ear) = *mounted
        .iter()
        .find(|(name, _)| name.to_lowercase().contains("bumper"))
        .or(mounted.first())
        .ok_or("no mounted view")?;
    let mode = audio_mix::ModeMix::default();
    let group_db = |g: usize| mode.group_db(&table, Camera::Bonnet, g, 0.);
    let distance = |a: [f32; 3], b: [f32; 3]| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
    println!(
        "damage_render car={} view={view} ear={ear:?} bay={:?} cockpit={:?} engine_db={:.1} other_mech_db={:.1} displacement_db={:.1}",
        car.stem(),
        engine.emitters[0],
        engine.cockpit,
        group_db(audio_mix::ENGINE),
        group_db(audio_mix::OTHER_MECH),
        group_db(DISPLACEMENT)
    );
    let head = |v: &&grid_formats::vehicle_views::View| v.kind == grid_formats::vehicle_views::Kind::Head;
    let head = views.views.iter().find(head).and_then(|v| v.vector("position").or_else(|| v.vector("offset"))).ok_or("no cockpit view")?;
    let bonnet = mounted.iter().find(|(n, _)| n.to_lowercase().contains("bonnet")).map_or(ear, |(_, e)| *e);
    // The close chase camera at rest behind the Lacetti (AUDIO_RESEARCH §11).
    let chase = [0., 1.7227, -4.7393];
    let treble = grid_tools::reverb::Presets::load(root)?.get(grid_tools::reverb::IN_CAR).map_or(0., |p| p.treble_db);
    println!("damage_ears chase={chase:?} bonnet={bonnet:?} cockpit={head:?} in_car_treble_db={treble}");
    self::views(&bank, &table, &engine, [(Camera::Chase, chase), (Camera::Bonnet, bonnet), (Camera::Internal, head)], treble);
    fs::create_dir(out)?;
    for (name, damaged) in [("off", false), ("on", true)] {
        let mut mixer = Mixer::new(bank.clone(), RATE);
        let mut listener = Listener::new(bank.clone());
        let mut damage = Damage::default();
        let (mut loops, mut shots) = (0, 0);
        let mut pcm = Vec::with_capacity(TICKS * BLOCK);
        let mut peak = 0f32;
        for k in 0..TICKS {
            listener.tick(0.016);
            let frame = damage.frame(&bank, &mut listener, &script(k, damaged), 0.016);
            let place = |p: Place| match p {
                Place::EngineBay => engine.emitters[0],
                Place::Cockpit => engine.cockpit,
                Place::Gearbox => engine.gearbox,
                Place::Wheel(i) => WHEELS[i.min(3)],
                Place::Front => [0., 0.2, 2.1],
                Place::Rear => [0., 0.2, -2.1],
            };
            // Engine and Other Mech from the camera, Displacement from the car (grid-app).
            let from = |g: usize| if g == DISPLACEMENT { [0.; 3] } else { ear };
            let gain = |variety: &str, volume_db: f32, group: usize, at: [f32; 3]| {
                bank.varieties.get(variety).map_or(0., |v| {
                    audio_mix::backend_gain(
                        volume_db,
                        group_db(group),
                        audio_mix::distance_db(distance(at, from(group)), v.min_distance, v.max_distance),
                    )
                })
            };
            for slot in frame.stops {
                mixer.stop(LOOP_SLOTS + slot);
            }
            for l in frame.loops {
                let g = gain(&l.variety, l.volume_db, l.group, place(l.place));
                mixer.looped(LOOP_SLOTS + l.slot, &l.variety, l.pitch, g, front([1.; 2]));
                loops += 1;
            }
            for s in frame.shots {
                let g = gain(&s.variety, s.volume_db, s.group, place(s.place));
                shots += usize::from(mixer.start(&s.variety, s.pitch, g, front([1.; 2])));
            }
            for _ in 0..BLOCK {
                let v = mixer.sample()[0];
                peak = peak.max(v.abs());
                pcm.push((v.clamp(-1., 1.) * 32767.).round() as i16);
            }
        }
        wave(&out.join(format!("{name}.wav")), &pcm)?;
        println!(
            "damage_render variant={name} loop_ticks={loops} shots={shots} peak={peak:.4} seconds={:.1}",
            pcm.len() as f32 / RATE as f32
        );
    }
    Ok(())
}

fn main() {
    let result = std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(|| run().map_err(|e| e.to_string()))
        .unwrap()
        .join()
        .unwrap();
    if let Err(e) = result {
        eprintln!("grid-damage-audio: {e}");
        std::process::exit(1);
    }
}
