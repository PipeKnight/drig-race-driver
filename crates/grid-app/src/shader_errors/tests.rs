//! Compiles every shader of the game without a graphics card: Bevy's own `ShaderCache` puts the
//! imports together and naga checks the result, as in the game (docs/TOOLCHAIN.md "Shader checks").
//!
//! The shaders are found in the source, not in a list: every `"name.wgsl"` that a Rust file of this
//! crate gives to a shader text, and Bevy's shaders with the changes the game makes to them at the
//! start. A WGSL file or a WGSL text in Rust that reaches no compiled shader fails the test.
//!
//! The defines are those of real pipelines (`variants.tsv`, see `shader_errors.rs`). A shader or a
//! define that is not recorded yet is tried with the recorded ones around it, so a new shader is
//! compiled from its first day.
use super::*;
use bevy::asset::{AssetId, io::embedded::EmbeddedAssetRegistry, uuid::Uuid};
use bevy::prelude::{App, Handle, Shader};
use bevy::shader::{ShaderCache, ShaderCacheSource, ShaderImport, Source, ValidateShader};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

/// `library <TAB> shader <TAB> defines`; read when the test runs, as the sources are.
const RECORDED: &str = "src/shader_errors/variants.tsv";
/// Recorded shaders whose defines a shader without a record is tried with: a colour pass and the
/// passes before it.
const PATTERNS: [&str; 3] = ["bevy_pbr/render/pbr.wgsl", "bevy_pbr/render/pbr_prepass.wgsl", "bevy_pbr/prepass/prepass.wgsl"];
/// Rust files whose WGSL is not a shader of the game, with the reason.
const NOT_COMPILED: [(&str, &str); 2] = [
    ("lighting_helpers.wgsl", "a part of source_projector.rs, which only the feature `source-projector` builds"),
    ("opaque_conservative_motion/replay_audit.rs", "an audit that adds a tail to two shaders it takes by their hash, and reports its own errors"),
];

type Shaders = BTreeMap<String, Shader>;

/// Bevy's own shaders that only a renderer brings in; the game does not change them.
const WITH_RENDERER: [&str; 2] = ["bevy_pbr/light_probe/copy.wgsl", "bevy_pbr/light_probe/environment_filter.wgsl"];
/// The shaders as the game has them by day, by night and by night on a phone (without the
/// original's night formula, row 903).
const LIBRARIES: [&str; 3] = ["day", "night", "phone-night"];
struct Game {
    libraries: [Shaders; 3],
    /// The names among them that come from this crate's source.
    ours: BTreeSet<String>,
    sources: Sources,
}

impl Game {
    fn day(&self) -> &Shaders {
        &self.libraries[0]
    }
}

static GAME: LazyLock<Game> = LazyLock::new(game);

fn short(path: &str) -> &str {
    path.strip_prefix("embedded://").unwrap_or(path)
}

/// The recorded variants; those of a night also with the shaders of a phone's night.
fn recorded() -> Vec<Job> {
    let mut jobs = recorded_lines();
    jobs.retain(|j| !WITH_RENDERER.contains(&short(&j.path)));
    let phone: Vec<Job> = jobs.iter().filter(|j| j.library == 1).map(|j| Job { library: 2, ..j.clone() }).collect();
    jobs.extend(phone);
    jobs
}

fn recorded_lines() -> Vec<Job> {
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(RECORDED))
        .unwrap()
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|line| {
            let mut fields = line.split('\t');
            let (library, path) = (fields.next().unwrap(), fields.next().expect(line));
            let library = LIBRARIES.iter().position(|l| *l == library).expect(line);
            Job { library, path: path.into(), defs: fields.next().unwrap_or("").split_whitespace().map(parse_define).collect() }
        })
        .collect()
}

fn parse_define(text: &str) -> ShaderDefVal {
    match text.split_once('=') {
        None => text.into(),
        Some((name, "false")) => ShaderDefVal::Bool(name.into(), false),
        Some((name, value)) => match value.strip_suffix('u') {
            Some(value) => ShaderDefVal::UInt(name.into(), value.parse().expect(text)),
            None => ShaderDefVal::Int(name.into(), value.trim_end_matches('i').parse().expect(text)),
        },
    }
}

fn name(def: &ShaderDefVal) -> &str {
    match def {
        ShaderDefVal::Bool(name, _) | ShaderDefVal::Int(name, _) | ShaderDefVal::UInt(name, _) => name,
    }
}

// The game's shaders.

fn game() -> Game {
    let mut sources = Sources::read(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"));
    let mut app = App::new();
    app.add_plugins(crate::with_profile(crate::app_plugins::without_device().disable::<bevy::log::LogPlugin>(), false));
    // Shaders whose text the game puts together at the start.
    crate::night_shadows::choose(crate::shadow_layout::Quality::Ultra, true);
    crate::night_shadows::add_shaders(&mut app);
    crate::night_lights::install_vehicle_receiver(&mut app).unwrap();
    crate::object_materials::animated_atlas::install(&mut app, None).unwrap();
    crate::object_materials::laser::install(&mut app, None).unwrap();
    // Brings Bevy's module for interface shaders.
    crate::touch_art::install(&mut app);
    app.init_resource::<crate::graphics::Settings>();
    crate::window_response::register_material(&mut app, crate::window_response::Mode::BaseMipZero).unwrap();
    // Our versions of Bevy's shaders, under Bevy's names.
    assert!(app.world().contains_resource::<EmbeddedAssetRegistry>());
    crate::smaa_display::embed(&app);
    crate::sky_motion_projected::embed(&app);
    while app.plugins_state() == bevy::app::PluginsState::Adding {
        bevy::tasks::tick_global_task_pools_on_main_thread();
    }
    app.finish();
    app.cleanup();

    // The rest of Bevy's shaders load when their pass starts, which it does not without a renderer.
    let server = app.world().resource::<bevy::asset::AssetServer>().clone();
    let wanted: BTreeSet<String> = recorded().into_iter().map(|job| short(&job.path).to_owned()).filter(|p| p.contains('/')).collect();
    let handles: Vec<Handle<Shader>> = wanted.iter().map(|path| server.load(format!("embedded://{path}"))).collect();
    // Every shader is there once no new one has come for a while: a module of a part that the game
    // leaves out stays away, and who imports it fails in the compile.
    let (started, mut last) = (Instant::now(), (0, Instant::now()));
    loop {
        app.update();
        let count = app.world().resource::<Assets<Shader>>().len();
        if count != last.0 || !handles.iter().all(|h| server.load_state(h).is_loaded() || server.load_state(h).is_failed()) {
            last = (count, Instant::now());
        }
        if last.1.elapsed() > Duration::from_secs(2) || started.elapsed() > Duration::from_secs(60) {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }

    let world = app.world_mut();
    let snapshot = |world: &World| -> Shaders {
        world.resource::<Assets<Shader>>().iter().map(|(_, s)| (short(&s.path).to_owned(), s.clone())).collect()
    };
    // The game's changes of Bevy's modules; each has to find its place.
    use bevy::ecs::system::RunSystemOnce;
    let differ = |a: &Shaders, b: &Shaders| b.iter().any(|(path, s)| a.get(path).is_none_or(|a| text(a) != text(s)));
    let mut change = |world: &mut World, what: &str, change: fn(&mut World)| {
        let before = snapshot(world);
        change(world);
        if !differ(&before, &snapshot(world)) {
            sources.faults.push(format!("{what} did not change its Bevy shader"));
        }
    };
    change(world, "clearcoat_prepass", |w| w.run_system_once(crate::clearcoat_prepass::patch_loaded_library).unwrap());
    change(world, "shadow_layout", crate::shadow_layout::patch_for_test);
    change(world, "object_materials", |w| w.run_system_once(crate::object_materials::patch_csm_coverage).unwrap());
    change(world, "crowd_preview", |w| w.run_system_once(crate::crowd_preview::install_distance_prepass).unwrap());
    // The night changes come first in the game, then the lamps'.
    let plain: Vec<(AssetId<Shader>, Shader)> = world.resource::<Assets<Shader>>().iter().map(|(id, s)| (id, s.clone())).collect();
    let lights: [Option<fn(&mut World)>; 3] = [
        None,
        Some(|w| crate::night_lights::patch_for_test(w, true)),
        Some(|w| crate::night_lights::patch_for_test(w, false)),
    ];
    let mut libraries = [0, 1, 2].map(|i| {
        for (id, shader) in &plain {
            world.resource_mut::<Assets<Shader>>().insert(*id, shader.clone()).unwrap();
        }
        if let Some(lights) = lights[i] {
            change(world, &format!("the lights ({})", LIBRARIES[i]), lights);
        }
        change(world, "lamp_signals", crate::lamp_signals::patch_for_test);
        snapshot(world)
    });

    let ours: BTreeSet<String> = sources.shaders.keys().cloned().chain(libraries[0].keys().filter(|p| !p.contains('/')).cloned()).collect();
    for (path, (_, source)) in &sources.shaders {
        if let Some(source) = source {
            for shaders in &mut libraries {
                shaders.entry(path.clone()).or_insert_with(|| Shader::from_wgsl(source.clone(), path.clone()));
            }
        }
    }
    Game { libraries, ours, sources }
}

fn text(shader: &Shader) -> &str {
    match &shader.source {
        Source::Wgsl(text) => text,
        _ => "",
    }
}

// The compile.

#[derive(Clone, Debug)]
struct Job {
    /// Index in [`LIBRARIES`].
    library: usize,
    path: String,
    defs: Vec<ShaderDefVal>,
}

type Cache = ShaderCache<(), ()>;

/// What the renderer does with a finished module, without a device.
fn load_module(_: &(), source: ShaderCacheSource, _: &ValidateShader) -> Result<(), ShaderCacheError> {
    let module = match source {
        ShaderCacheSource::Naga(module) => module,
        ShaderCacheSource::Wgsl(text) => {
            naga::front::wgsl::parse_str(&text).map_err(|e| ShaderCacheError::CreateShaderModule(e.emit_to_string(&text)))?
        }
        ShaderCacheSource::SpirV(_) => panic!("the game has no SPIR-V shader"),
    };
    naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all()).validate(&module).map_err(|e| {
        let mut text = e.to_string();
        let mut inner = std::error::Error::source(e.as_inner());
        text.insert_str(0, "validation: ");
        while let Some(error) = inner {
            text.push_str(&format!("\n  {error}"));
            inner = error.source();
        }
        ShaderCacheError::CreateShaderModule(format!("{text}\n  {:?}", e.as_inner()))
    })?;
    Ok(())
}

fn id(index: usize) -> AssetId<Shader> {
    AssetId::Uuid { uuid: Uuid::from_u128(index as u128 + 1) }
}

fn cache(shaders: &Shaders) -> Cache {
    let mut cache = ShaderCache::new((), wgpu::Features::all(), wgpu::DownlevelFlags::all(), load_module);
    for (index, shader) in shaders.values().enumerate() {
        let mut shader = shader.clone();
        // The renderer gives every shader the device's count; every graphics card and phone of the
        // game has more than the six that Bevy asks about.
        shader.shader_defs.push(ShaderDefVal::UInt("AVAILABLE_STORAGE_BUFFER_BINDINGS".into(), 16));
        cache.set_shader(id(index), shader);
    }
    cache
}

fn compile_one(cache: &mut Cache, shaders: &Shaders, job: &Job) -> Result<(), String> {
    let path = short(&job.path);
    let Some(index) = shaders.keys().position(|p| p == path) else {
        return Err("there is no such shader any more: record the variants again (docs/TOOLCHAIN.md, Shader checks)".into());
    };
    cache.get(0, id(index), &job.defs).map(|_| ()).map_err(|error| match error {
        ShaderCacheError::ProcessShaderError(error) => error.emit_to_string(&cache.composer),
        ShaderCacheError::ShaderImportNotYetAvailable => {
            let there: HashSet<&ShaderImport> = shaders.values().map(|s| &s.import_path).collect();
            let missing: BTreeSet<String> = shaders.values().flat_map(|s| s.imports.iter().filter(|i| !there.contains(i)).map(|i| format!("{} imports {i:?}", s.path))).collect();
            format!("an import is missing; not there: {missing:?}")
        }
        other => other.to_string(),
    })
}

type Outcome = Result<(), String>;

/// `work`'s results in their order, on several threads; each has composers of its own and gives
/// `work` the function that compiles a job.
fn on_threads(game: &Game, count: usize, work: impl Fn(usize, &mut dyn FnMut(&Job) -> Outcome) -> Outcome + Sync) -> Vec<Outcome> {
    let next = AtomicUsize::new(0);
    let results = Mutex::new(vec![Err(String::new()); count]);
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).clamp(1, 8);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            let run = || {
                let mut caches = [None, None, None];
                let mut compile = |job: &Job| {
                    let shaders = &game.libraries[job.library];
                    compile_one(caches[job.library].get_or_insert_with(|| cache(shaders)), shaders, job)
                };
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    if i >= count {
                        return;
                    }
                    let result = work(i, &mut compile);
                    results.lock().unwrap()[i] = result;
                }
            };
            // Long expressions nest deeply in naga.
            std::thread::Builder::new().stack_size(16 << 20).spawn_scoped(scope, run).unwrap();
        }
    });
    results.into_inner().unwrap()
}

fn compile(game: &Game, jobs: &[Job]) -> Vec<Outcome> {
    on_threads(game, jobs.len(), |i, compile| compile(&jobs[i]))
}

/// For each set whether one of its jobs compiles, else the first job's error.
fn one_compiles(game: &Game, sets: &[(String, Vec<Job>)]) -> Vec<Outcome> {
    on_threads(game, sets.len(), |i, compile| {
        let mut first = None;
        for job in &sets[i].1 {
            match compile(job) {
                Ok(()) => return Ok(()),
                Err(error) => {
                    first.get_or_insert(error);
                }
            }
        }
        Err(first.unwrap_or_default())
    })
}

/// The defines a shader's text asks for, and whether it compares their value.
fn asked(source: &str) -> BTreeMap<&str, bool> {
    let mut names = BTreeMap::new();
    for line in source.lines().map(str::trim_start).filter_map(|l| l.strip_prefix('#')) {
        let mut words = line.split_whitespace().skip_while(|w| *w == "else");
        if let (Some("ifdef" | "ifndef" | "if"), Some(name)) = (words.next(), words.next()) {
            *names.entry(name).or_default() |= words.next().is_some_and(|w| matches!(w, "==" | "!=" | "<" | ">" | "<=" | ">="));
        }
    }
    names
}

fn check(game: &Game) -> (Vec<String>, String) {
    let mut faults: Vec<String> = game.sources.faults.clone();
    let mut fault = |job: &Job, error: &str| {
        let defs: Vec<String> = job.defs.iter().map(define).collect();
        faults.push(format!("{} ({}) [{}]\n{error}", job.path, LIBRARIES[job.library], defs.join(" ")));
    };

    // 1. The variants of real pipelines.
    let jobs = recorded();
    let mut works: BTreeMap<String, Vec<Job>> = BTreeMap::new();
    for (job, result) in jobs.iter().zip(compile(game, &jobs)) {
        match result {
            Ok(()) => works.entry(short(&job.path).to_owned()).or_default().push(job.clone()),
            Err(error) => fault(job, &error),
        }
    }

    // 2. A shader without a record: one of the usual sets of defines has to do.
    let module = |s: &Shader| matches!(s.import_path, ShaderImport::Custom(_));
    let mut patterns: Vec<Job> = vec![Job { library: 0, path: String::new(), defs: Vec::new() }];
    for pattern in PATTERNS {
        let mut found: Vec<Job> = jobs.iter().filter(|j| short(&j.path) == pattern).cloned().collect();
        for job in &mut found {
            job.defs.retain(|d| !name(d).starts_with("GRID_") && !name(d).starts_with("DRIG_"));
        }
        found.sort_by_key(|j| std::cmp::Reverse(j.defs.len()));
        patterns.extend(found.into_iter().take(4));
    }
    let recorded_paths: BTreeSet<&str> = jobs.iter().map(|j| short(&j.path)).collect();
    let new: Vec<&String> = game.ours.iter().filter(|p| !recorded_paths.contains(p.as_str()) && game.day().get(*p).is_some_and(|s| !module(s))).collect();
    let tries: Vec<Job> = new.iter().flat_map(|path| patterns.iter().map(|p| Job { path: path.to_string(), ..p.clone() })).collect();
    let results = compile(game, &tries);
    for (tries, results) in tries.chunks(patterns.len()).zip(results.chunks(patterns.len())) {
        if results.iter().any(Result::is_ok) {
            let good = tries.iter().zip(results).filter(|(_, result)| result.is_ok()).map(|(job, _)| job.clone());
            works.entry(tries[0].path.clone()).or_default().extend(good);
        } else {
            // The error inside the shader itself says more than one about a missing Bevy define.
            let own = results.iter().position(|r| r.as_ref().is_err_and(|e| e.contains(&tries[0].path))).unwrap_or(0);
            fault(&tries[own], &format!("(no variant is recorded, tried {} sets of defines)\n{}", tries.len(), results[own].as_ref().unwrap_err()));
        }
    }

    // 3. Every define that our code can set and only our shaders know: a variant with it works.
    // Those of Bevy describe the pipeline, and a made-up combination of them says nothing.
    let bevy: HashSet<&str> = game.day().iter().filter(|(path, _)| path.contains('/')).flat_map(|(_, s)| asked(text(s)).into_keys()).collect();
    let mut extra: Vec<(String, Vec<Job>)> = Vec::new();
    for path in &game.ours {
        let (shader_path, Some(shader)) = (path, game.day().get(path)) else { continue };
        let users: Vec<&Job> = if module(shader) {
            let users = game.day().iter().filter(|(_, s)| s.imports.contains(&shader.import_path)).map(|(p, _)| p.as_str());
            users.filter_map(|p| works.get(p)).flatten().collect()
        } else {
            works.get(path.as_str()).into_iter().flatten().collect()
        };
        for (wanted, compared) in asked(text(shader)) {
            let known = |job: &&Job| job.defs.iter().any(|d| name(d) == wanted && !matches!(d, ShaderDefVal::Bool(_, false)));
            if users.is_empty() || bevy.contains(wanted) || users.iter().any(known) || !game.sources.sets(wanted) {
                continue;
            }
            // The same text with a head of its own (`enable …;`) is the shader that has the define.
            let twin = |(path, s): (&String, &Shader)| path != shader_path && text(s).ends_with(text(shader)) && works.get(path).is_some_and(|jobs| jobs.iter().any(|j| known(&j)));
            if game.day().iter().any(twin) {
                continue;
            }
            let def = if compared { ShaderDefVal::UInt(wanted.into(), 1) } else { wanted.into() };
            // Some of ours exclude shared material arrays.
            let with = users.iter().step_by(users.len().div_ceil(40)).flat_map(|job| {
                let mut job = (*job).clone();
                job.defs.retain(|d| name(d) != wanted);
                job.defs.push(def.clone());
                let mut own = job.clone();
                own.defs.retain(|d| name(d) != "BINDLESS");
                [job, own]
            });
            extra.push((wanted.to_owned(), with.collect()));
        }
    }
    for ((wanted, jobs), result) in extra.iter().zip(one_compiles(game, &extra)) {
        if let Err(error) = result {
            fault(&jobs[0], &format!("(no recorded variant has {wanted}, and none of {} compiles with it; if it needs another define, record a run that uses it: docs/TOOLCHAIN.md, Shader checks)\n{error}", jobs.len()));
        }
    }
    let count = format!(
        "{} recorded variants, {} shaders without a record, {} more defines; {} shaders of this crate",
        jobs.len(), new.len(), extra.len(), game.ours.len()
    );
    faults.extend(unreached(game));
    (faults, count)
}

/// WGSL of this crate that is in no shader above.
fn unreached(game: &Game) -> Vec<String> {
    let known: Vec<HashSet<&str>> = game.day().values().map(|s| text(s).lines().map(str::trim).collect()).collect();
    let reached = |wgsl: &str| {
        // A text may have its marks (GRID_...) filled in, so those lines do not count, and not every
        // other line has to be there.
        let own: Vec<&str> = wgsl.lines().map(str::trim).filter(|l| l.len() > 3 && !l.starts_with("//")).collect();
        let plain: Vec<&str> = own.iter().copied().filter(|l| !l.contains("GRID_")).collect();
        let lines = if plain.len() * 2 >= own.len() { plain } else { own };
        known.iter().any(|shader| lines.iter().filter(|l| shader.contains(*l)).count() * 10 >= lines.len() * 8)
    };
    let texts = game.sources.files.iter().chain(game.sources.inline.iter().map(|(place, text)| (place, text)));
    texts
        .filter(|(place, text)| !reached(text) && !NOT_COMPILED.iter().any(|(file, _)| place.starts_with(file)))
        .map(|(place, _)| format!("{place}: this WGSL is in no shader that the test compiles. If the game puts it together at run time, let `game()` in shader_errors/tests.rs call the function that does."))
        .collect()
}

// The source.

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Text(String),
    Word(String),
    Sign(char),
}
use Token::{Sign, Text, Word};

#[derive(Default)]
struct Sources {
    /// Shader name, the Rust file that names it and its text when the source alone tells it.
    shaders: BTreeMap<String, (String, Option<String>)>,
    /// Every WGSL file.
    files: BTreeMap<String, String>,
    /// WGSL entry points written in Rust files.
    inline: Vec<(String, String)>,
    /// Every string of the Rust files: the names a define can get.
    words: BTreeSet<String>,
    faults: Vec<String>,
}

impl Sources {
    fn read(root: &Path) -> Self {
        let mut paths = Vec::new();
        let mut folders = vec![root.to_owned()];
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(&folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() { folders.push(path) } else { paths.push(path) }
            }
        }
        paths.sort();
        let place = |path: &Path| path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
        let mut out = Self::default();
        let mut rust: HashMap<PathBuf, Vec<Token>> = HashMap::new();
        let mut tests: HashSet<PathBuf> = HashSet::new();
        for path in &paths {
            match path.extension().and_then(|e| e.to_str()) {
                Some("wgsl") => drop(out.files.insert(place(path), std::fs::read_to_string(path).unwrap())),
                Some("rs") => {
                    let (tokens, modules) = without_tests(tokens(&std::fs::read_to_string(path).unwrap()));
                    let stem = path.file_stem().unwrap();
                    let own = if stem == "main" || stem == "lib" || stem == "mod" { path.parent().unwrap().to_owned() } else { path.with_extension("") };
                    tests.extend(modules.iter().map(|m| own.join(format!("{m}.rs"))));
                    rust.insert(path.clone(), tokens);
                }
                _ => {}
            }
        }
        for path in paths.iter().filter(|p| !tests.contains(*p)) {
            if let Some(tokens) = rust.get(path) {
                out.rust(&place(path), path.parent().unwrap(), tokens);
            }
        }
        out
    }

    fn rust(&mut self, place: &str, folder: &Path, tokens: &[Token]) {
        for (i, token) in tokens.iter().enumerate() {
            let Text(string) = token else { continue };
            self.words.insert(string.clone());
            if ["@fragment", "@vertex", "@compute"].iter().any(|stage| string.contains(stage)) && string.contains('{') && string.contains('}') {
                self.inline.push((place.to_owned(), string.clone()));
            }
            // `text, "name.wgsl"`: an argument or a field after the shader's text.
            if string.ends_with(".wgsl") && !string.contains('/') && i >= 2 && tokens[i - 1] == Sign(',') {
                let text = evaluate(argument_before(tokens, i - 1), tokens, folder, 0);
                let known = self.shaders.entry(string.clone()).or_insert_with(|| (place.to_owned(), None));
                known.1 = text.or(known.1.take());
            }
        }
    }

    /// Whether the code can set a define of this name (`"GRID_X"` or `format!("GRID_X_{y}")`).
    fn sets(&self, name: &str) -> bool {
        self.words.contains(name)
            || self.words.iter().any(|w| w.split_once('{').is_some_and(|(start, _)| start.len() > 4 && start.starts_with("GRID_") && name.starts_with(start)))
    }
}

fn tokens(source: &str) -> Vec<Token> {
    let s: Vec<char> = source.chars().collect();
    let at = |i: usize| s.get(i).copied().unwrap_or('\0');
    let (mut out, mut i) = (Vec::new(), 0);
    while i < s.len() {
        let c = s[i];
        if c == '/' && at(i + 1) == '/' {
            while i < s.len() && s[i] != '\n' {
                i += 1;
            }
        } else if c == '/' && at(i + 1) == '*' {
            let mut depth = 0;
            loop {
                match (at(i), at(i + 1)) {
                    ('/', '*') => (depth, i) = (depth + 1, i + 2),
                    ('*', '/') => (depth, i) = (depth - 1, i + 2),
                    _ => i += 1,
                }
                if depth == 0 || i >= s.len() {
                    break;
                }
            }
        } else if c == '"' {
            let mut text = String::new();
            i += 1;
            while i < s.len() && s[i] != '"' {
                if s[i] != '\\' {
                    text.push(s[i]);
                    i += 1;
                    continue;
                }
                match at(i + 1) {
                    'n' => text.push('\n'),
                    't' => text.push('\t'),
                    'r' => text.push('\r'),
                    '\r' | '\n' => {
                        while at(i + 1).is_whitespace() {
                            i += 1;
                        }
                        i += 1;
                        continue;
                    }
                    other => text.push(other),
                }
                i += 2;
            }
            i += 1;
            out.push(Text(text));
        } else if c.is_alphabetic() || c == '_' {
            let start = i;
            while at(i).is_alphanumeric() || at(i) == '_' {
                i += 1;
            }
            let word: String = s[start..i].iter().collect();
            let hashes = (i..).take_while(|j| at(*j) == '#').count();
            if matches!(word.as_str(), "r" | "br") && at(i + hashes) == '"' {
                let end: String = std::iter::once('"').chain(std::iter::repeat_n('#', hashes)).collect();
                let rest: String = s[i + hashes + 1..].iter().collect();
                let length = rest.find(&end).unwrap_or(rest.len());
                i += hashes + 1 + rest[..length].chars().count() + end.len();
                out.push(Text(rest[..length].to_owned()));
            } else if !(word == "b" && matches!(at(i), '"' | '\'')) {
                out.push(Word(word));
            }
        } else if c == '\'' {
            // A character, or a lifetime.
            if at(i + 1) == '\\' {
                i += 3;
                while i < s.len() && s[i] != '\'' {
                    i += 1;
                }
                i += 1;
            } else if at(i + 2) == '\'' {
                i += 3;
            } else {
                out.push(Sign('\''));
                i += 1;
            }
        } else {
            if !c.is_whitespace() {
                out.push(Sign(c));
            }
            i += 1;
        }
    }
    out
}

/// The tokens without `#[test]` and `#[cfg(test)]` items, and the names of the test modules that
/// are files of their own.
fn without_tests(tokens: Vec<Token>) -> (Vec<Token>, Vec<String>) {
    let word = |w: &str| Word(w.to_owned());
    let marks = [
        vec![Sign('#'), Sign('['), word("test"), Sign(']')],
        vec![Sign('#'), Sign('['), word("cfg"), Sign('('), word("test"), Sign(')'), Sign(']')],
    ];
    let (mut out, mut modules, mut i) = (Vec::new(), Vec::new(), 0);
    while i < tokens.len() {
        let Some(mark) = marks.iter().find(|m| tokens[i..].starts_with(m)) else {
            out.push(tokens[i].clone());
            i += 1;
            continue;
        };
        i += mark.len();
        let start = i;
        let mut depth = 0;
        while i < tokens.len() {
            match tokens[i] {
                Sign('{' | '(' | '[') => depth += 1,
                Sign('}' | ')' | ']') => depth -= 1,
                _ => {}
            }
            i += 1;
            // The end of a further attribute is not the end of the item.
            if depth == 0 && matches!(tokens[i - 1], Sign('}' | ';' | ',')) {
                break;
            }
        }
        if let [Word(kind), Word(name), Sign(';')] = &tokens[start..i]
            && kind == "mod"
        {
            modules.push(name.clone());
        }
    }
    (out, modules)
}

/// The argument that ends before the comma at `comma`.
fn argument_before(tokens: &[Token], comma: usize) -> &[Token] {
    let (mut start, mut depth) = (comma, 0);
    while start > 0 {
        match tokens[start - 1] {
            Sign(')' | ']' | '}') => depth += 1,
            Sign('(' | '[' | '{') if depth == 0 => break,
            Sign('(' | '[' | '{') => depth -= 1,
            Sign(',' | ';') if depth == 0 => break,
            _ => {}
        }
        start -= 1;
    }
    &tokens[start..comma]
}

/// The text of an expression, as far as constants, `include_str!`, `concat!` and `format!` go.
fn evaluate(expression: &[Token], file: &[Token], folder: &Path, depth: usize) -> Option<String> {
    if depth > 6 {
        return None;
    }
    let again = |e: &[Token]| evaluate(e, file, folder, depth + 1);
    match expression {
        [Text(text)] => Some(text.clone()),
        [Sign('&'), rest @ ..] => again(rest),
        [Word(name)] => {
            // `let name = …;` or `const NAME: &str = …;`
            (0..file.len()).find_map(|i| {
                let (start, declared) = match &file[i..] {
                    [Word(kind), Word(n), Sign('='), ..] if kind == "let" => (i + 3, n),
                    [Word(kind), Word(n), Sign(':'), Sign('&'), Word(t), Sign('='), ..] if kind == "const" && t == "str" => (i + 6, n),
                    [Word(kind), Word(n), Sign(':'), Sign('&'), Sign('\''), Word(_), Word(t), Sign('='), ..] if kind == "const" && t == "str" => (i + 8, n),
                    _ => return None,
                };
                let end = start + file[start..].iter().position(|t| *t == Sign(';'))?;
                (declared == name).then(|| again(&file[start..end])).flatten()
            })
        }
        [Word(name), Sign('!'), Sign('('), inner @ .., Sign(')')] => {
            let mut arguments = Vec::new();
            let mut end = inner.len();
            while end > 0 {
                let argument = argument_before(inner, end);
                end -= argument.len();
                if !argument.is_empty() {
                    arguments.insert(0, argument);
                }
                end = end.saturating_sub(1);
            }
            match name.as_str() {
                "include_str" => match arguments[..] {
                    [[Text(path)]] => std::fs::read_to_string(folder.join(path)).ok(),
                    _ => None,
                },
                "concat" => arguments.into_iter().map(again).collect(),
                "format" => {
                    let [[Text(pattern)], values @ ..] = &arguments[..] else { return None };
                    let mut values = values.iter();
                    let mut out = String::new();
                    let mut rest = pattern.as_str();
                    while let Some(at) = rest.find(['{', '}']) {
                        out.push_str(&rest[..at]);
                        let brace = &rest[at..=at];
                        rest = &rest[at + 1..];
                        if let Some(after) = rest.strip_prefix(brace) {
                            out.push_str(brace);
                            rest = after;
                            continue;
                        }
                        let (name, after) = rest.split_once('}')?;
                        out.push_str(&if name.is_empty() { again(values.next()?)? } else { again(&[Word(name.to_owned())])? });
                        rest = after;
                    }
                    out.push_str(rest);
                    Some(out)
                }
                _ => None,
            }
        }
        _ => None,
    }
}

// The tests. They open no graphics device (app_plugins::without_device).

#[test]
fn every_shader_compiles() {
    let (mut faults, count) = check(&GAME);
    println!("{count}");
    let missing = |(name, (place, _)): (&String, &(String, Option<String>))| {
        (!GAME.day().contains_key(name)).then(|| format!("{name} ({place}): the test cannot tell this shader's text from the source. Let `game()` in shader_errors/tests.rs call the function that inserts it."))
    };
    faults.extend(GAME.sources.shaders.iter().filter_map(missing));
    assert!(faults.is_empty(), "{} shader faults ({count}):\n\n{}", faults.len(), faults.join("\n\n"));
}

/// Faults put in on purpose, each of a kind the game would only write into its log.
#[test]
fn a_fault_in_a_shader_is_found() {
    const SKY: &str = "grid_source_sky.wgsl";
    let job = recorded().into_iter().find(|j| j.path == SKY).unwrap_or(Job { library: 0, path: SKY.into(), defs: Vec::new() });
    let tail = |tail: &str| {
        let mut day = GAME.day().clone();
        let source = format!("{}\n{tail}\n", text(&day[SKY]));
        day.insert(SKY.into(), Shader::from_wgsl(source, SKY));
        compile_one(&mut cache(&day), &day, &job)
    };
    assert_eq!(tail("fn drig_right(a: f32) -> f32 { return a; }"), Ok(()));
    for (fault, wgsl) in [
        // Row 843: `a < b, c > d` reads as a list of types.
        ("a comparison", "fn drig_wrong(p: vec2<f32>, q: vec2<f32>) -> vec3<bool> { return vec3<bool>(p.y >= q.y, p.y < q.y, p.x * q.y > p.y * q.x); }"),
        ("a bracket", "fn drig_wrong(a: f32) -> f32 { return max(a, vec2<f32>(1.0, 2.0).x; }"),
        ("an unknown name", "fn drig_wrong(a: f32) -> f32 { return a + drig_nowhere; }"),
        ("a wrong type", "fn drig_wrong(a: f32) -> vec2<f32> { return a; }"),
        ("a missing import", "#import drig::nowhere::thing\nfn drig_wrong() -> f32 { return thing; }"),
        ("two bindings in one place", "@group(3) @binding(90) var<uniform> drig_a: f32;\n@group(3) @binding(90) var<uniform> drig_b: f32;\n@fragment fn drig_wrong() -> @location(0) vec4<f32> { return vec4(drig_a + drig_b); }"),
    ] {
        let error = tail(wgsl).expect_err(fault);
        assert!(error.len() > 10, "{fault}: {error}");
        println!("{fault}: {}", error.lines().next().unwrap_or(""));
    }
}

/// The reading of the source: a shader nobody told the test about, in each form the game uses.
#[test]
fn shaders_are_found_in_the_source() {
    let source = r##"
        const HEAD: &str = "enable dual_source_blending;";
        const WGSL: &str = r#"@fragment fn a() { "quoted" }"#; // "no.wgsl", "comment.wgsl"
        fn install(app: &mut App) {
            let source = "x\ny";
            shaders.insert(A.id(), Shader::from_wgsl(WGSL, "a.wgsl"));
            shaders.insert(B.id(), Shader::from_wgsl(format!("{HEAD}\n{source}"), "b.wgsl"));
            for (id, text, name) in [(C, concat!("1", "\n", "2"), "c.wgsl")] {}
            Shader::from_wgsl(made_at_run_time(), "d.wgsl");
            defs.push(format!("GRID_ROAD_DROP_{feature}").into());
        }
        #[cfg(test)]
        mod tests { fn t() { Shader::from_wgsl(X, "test.wgsl"); } }
        #[cfg(test)]
        mod more;
    "##;
    let (tokens, modules) = without_tests(tokens(source));
    let mut found = Sources::default();
    found.rust("x.rs", Path::new("."), &tokens);
    let texts: Vec<(&str, Option<&str>)> = found.shaders.iter().map(|(name, (_, text))| (name.as_str(), text.as_deref())).collect();
    assert_eq!(
        texts,
        [
            ("a.wgsl", Some("@fragment fn a() { \"quoted\" }")),
            ("b.wgsl", Some("enable dual_source_blending;\nx\ny")),
            ("c.wgsl", Some("1\n2")),
            ("d.wgsl", None),
        ]
    );
    assert_eq!(modules, ["more"]);
    assert_eq!(found.inline.len(), 1);
    assert!(found.sets("GRID_ROAD_DROP_NORMAL") && !found.sets("GRID_ROAD"));
}

#[test]
fn a_run_without_pictures_never_fails_for_its_shaders() {
    // The flag is set by capture runs only; other tests of this process take none.
    assert_eq!(failure(), None);
}
