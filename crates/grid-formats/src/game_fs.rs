//! Game file access with the player's mods folder (docs/MODS.md).
//!
//! Every read of the game installation goes through [`resolve`] (directly or
//! through [`read`], [`open`], [`is_file`] and the other wrappers here). Without
//! an installed [`Overlay`] it returns the path unchanged, so a run without mods
//! reads exactly the bytes it read before the mods folder existed.
//!
//! Case: the data files name each other with Windows casing, and the code
//! derives names the same way, while the files on a case-sensitive filesystem
//! (Linux, Android storage, a case-sensitive macOS volume) may be spelled
//! differently. When `path` does not exist there, [`resolve`] returns the
//! spelling on disk whose components match ignoring ASCII case
//! ([`case_variant`], backlog row 86). Windows ignores case itself, so it
//! never takes that branch.
//!
//! An overlay maps game-relative paths (ASCII case ignored, `/` separators) to
//! files in the mods folder: `<mods>/<mod name>/<game-relative path>`. Mods are
//! applied in ascending order of their folder names (ASCII case ignored), so a
//! later folder wins over an earlier one for the same file. Folders whose names
//! start with `.` or `-` are disabled. Loose files directly in `<mods>` are
//! ignored.
//!
//! An unpacked archive often has folders of its own around the game's: when a
//! mod's folder holds none of the installation's folders (`cars`, `tracks`, ...),
//! the nearest folders below that do are taken ([`mod_roots`]). Game folders
//! directly in `<mods>` are one mod, and so is a folder in the game's folder
//! that holds a downloadable pack.
//!
//! LOD pairs: when a mod supplies one level of detail of a pair (a path with a
//! `high`/`low` or `highLOD`/`lowLOD` word, e.g. `textures_high/x_tex_high_00.pssg`)
//! and not the other, the other path also resolves to the mod's file whenever
//! the installation has it, so a far car does not switch back to the original
//! livery. The fill belongs to the mod that supplied the file and follows the
//! same order as its own files.
//!
//! Extra liveries: a mod whose folder holds a `drig-mod.ini` with
//! `liveries = extra` does not replace liveries. Each of its
//! `cars/<stem>/livery_NN/...` folders moves to the next free livery number
//! of that car (after the installation's and earlier mods' liveries), so the
//! original stays and the mod's livery becomes one more choice.
use std::{
    borrow::Cow,
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Component, Path, PathBuf},
    sync::{OnceLock, atomic::{AtomicUsize, Ordering}},
};

/// One mods folder applied over one installation root.
#[derive(Debug, Default)]
pub struct Overlay {
    root: PathBuf,
    /// Game-relative key -> file in the mods folder.
    files: BTreeMap<String, PathBuf>,
    /// Every ancestor directory key of a mod file ("" excluded).
    dirs: BTreeSet<String>,
    /// Livery slots the installation does not have: (car stem, number) ->
    /// the mod that supplies it.
    extra_liveries: BTreeMap<(String, usize), String>,
    report: Report,
}

/// The mod's own settings file, at the top of its folder; never a game file.
pub const MANIFEST: &str = "drig-mod.ini";

/// What a scan found, for the one startup summary line.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub mods_dir: PathBuf,
    /// Enabled mods in the order they apply, with their own file counts.
    pub mods: Vec<(String, usize)>,
    /// Game paths that now read a mod file and exist in the installation.
    pub shadowed: usize,
    /// Game paths that only a mod supplies.
    pub added: usize,
    /// Of `shadowed`, the missing LOD siblings filled from a mod's other level.
    pub lod_filled: usize,
    /// Files a later mod took over from an earlier one.
    pub conflicts: usize,
    /// Disabled mod folders (`.` or `-` prefix) and loose files skipped.
    pub skipped: usize,
    /// Livery slots the installation does not have (section 5 of MODS.md).
    pub extra_liveries: usize,
    /// Archives in the mods folder that nobody has unpacked.
    pub archives: Vec<String>,
}

impl Report {
    /// One line: `mods dir=... active=N shadowed=S added=A lod_filled=L ...`.
    pub fn line(&self) -> String {
        let names: Vec<String> = self.mods.iter().map(|(n, c)| format!("{n}:{c}")).collect();
        let packed = if self.archives.is_empty() { String::new() } else { format!(" packed={:?}", self.archives) };
        format!(
            "mods dir={} active={} shadowed={} added={} lod_filled={} conflicts={} skipped={} extra_liveries={} order=[{}]{packed}",
            self.mods_dir.display(),
            self.mods.len(),
            self.shadowed,
            self.added,
            self.lod_filled,
            self.conflicts,
            self.skipped,
            self.extra_liveries,
            names.join(",")
        )
    }
}

/// The normalized key of a game-relative path: components without `.`,
/// `..` applied, ASCII lowercase, joined by `/`. None for a path that leaves
/// the root or is absolute.
pub fn key(relative: &Path) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    for component in relative.components() {
        match component {
            Component::Normal(part) => {
                // A Windows-built relative string may still carry `\` on Unix.
                for piece in part.to_str()?.split(['/', '\\']).filter(|p| !p.is_empty() && *p != ".") {
                    if piece == ".." {
                        parts.pop()?;
                    } else {
                        parts.push(piece.to_ascii_lowercase());
                    }
                }
            }
            Component::CurDir => {}
            Component::ParentDir => {
                parts.pop()?;
            }
            Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(parts.join("/"))
}

/// The other level of detail of a key, or None when it names none: the
/// words `high`/`low` and `highlod`/`lowlod` (between `/`, `_`, `.`, `-` or
/// the ends) swap.
pub fn lod_sibling(key: &str) -> Option<String> {
    let mut out = String::with_capacity(key.len());
    let mut changed = false;
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut String, changed: &mut bool| {
        let swapped = match word.as_str() {
            "high" => "low",
            "low" => "high",
            "highlod" => "lowlod",
            "lowlod" => "highlod",
            other => {
                out.push_str(other);
                word.clear();
                return;
            }
        };
        out.push_str(swapped);
        *changed = true;
        word.clear();
    };
    for c in key.chars() {
        if matches!(c, '/' | '_' | '.' | '-') {
            flush(&mut word, &mut out, &mut changed);
            out.push(c);
        } else {
            word.push(c);
        }
    }
    flush(&mut word, &mut out, &mut changed);
    changed.then_some(out)
}

/// The on-disk file for `root`/`key`: the exact spelling first, then each
/// component matched ignoring ASCII case (Android storage is case-sensitive,
/// the installation keeps Windows spellings).
fn installed(root: &Path, key: &str) -> Option<PathBuf> {
    find(root, key).filter(|p| p.is_file())
}

/// The on-disk entry (file or folder) for `root`/`key`, matched like
/// [`installed`].
fn find(root: &Path, key: &str) -> Option<PathBuf> {
    let exact = root.join(key);
    if exact.exists() {
        return Some(exact);
    }
    let mut path = root.to_path_buf();
    for part in key.split('/') {
        let name = fs::read_dir(&path)
            .ok()?
            .flatten()
            .map(|e| e.file_name())
            .find(|n| n.to_str().is_some_and(|n| n.eq_ignore_ascii_case(part)))?;
        path.push(name);
    }
    Some(path)
}

/// `cars/<stem>/livery_NN/...` keys: (stem, NN).
pub fn livery_slot(key: &str) -> Option<(&str, usize)> {
    let mut parts = key.split('/');
    let (cars, stem, folder) = (parts.next()?, parts.next()?, parts.next()?);
    parts.next()?;
    let digits = folder.strip_prefix("livery_")?;
    if cars != "cars" || digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((stem, digits.parse().ok()?))
}

/// `key` (a [`livery_slot`] key of number `from`) moved to livery `to`: the
/// folder and every `_NN` word of the file name (`lac_tex_high_00.pssg`).
fn move_livery(key: &str, from: usize, to: usize) -> String {
    let mut parts: Vec<String> = key.split('/').map(str::to_owned).collect();
    parts[2] = format!("livery_{to:02}");
    let name = parts.last_mut().expect("a livery key has a file name");
    let (old, new) = (format!("_{from:02}"), format!("_{to:02}"));
    let mut out = String::with_capacity(name.len());
    let mut rest = name.as_str();
    while let Some(at) = rest.find(&old) {
        let end = at + old.len();
        let bounded = rest[end..].chars().next().is_none_or(|c| matches!(c, '.' | '_' | '-'));
        out.push_str(&rest[..at]);
        out.push_str(if bounded { &new } else { &old });
        rest = &rest[end..];
    }
    out.push_str(rest);
    *name = out;
    parts.join("/")
}

/// Whether a mod's manifest asks for extra liveries (`liveries = extra`).
fn wants_extra_liveries(dir: &Path) -> io::Result<bool> {
    let text = match fs::read_to_string(dir.join(MANIFEST)) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };
    Ok(text.lines().any(|line| {
        let line = line.split(['#', ';']).next().unwrap_or("");
        line.split_once('=').is_some_and(|(k, v)| {
            k.trim().eq_ignore_ascii_case("liveries") && v.trim().eq_ignore_ascii_case("extra")
        })
    }))
}

/// Every regular file under `dir`, as (key relative to `from`, path), sorted.
fn files_under(dir: &Path, from: &Path) -> io::Result<Vec<(String, PathBuf)>> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(next) = stack.pop() {
        for entry in fs::read_dir(&next)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            let path = entry.path();
            if kind.is_dir() {
                stack.push(path);
            } else if kind.is_file()
                && let Some(key) = path.strip_prefix(from).ok().and_then(key)
            {
                out.push((key, path));
            }
        }
    }
    out.sort();
    Ok(out)
}

/// The folders in `dir`, by name; without disabled ones and macOS's shadow
/// copies of an archive.
fn folders(dir: &Path) -> Vec<(String, PathBuf)> {
    let entries = fs::read_dir(dir).into_iter().flatten().flatten();
    let mut out: Vec<(String, PathBuf)> = entries
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
        .filter(|(name, _)| !name.starts_with(['.', '-']) && name != "__MACOSX")
        .collect();
    out.sort_by_key(|(name, _)| name.to_ascii_lowercase());
    out
}

/// How many folders an archive may put around the game's folders.
const WRAPPERS: usize = 3;

/// The folders below `dir`, or `dir` itself, that hold one of the game's
/// folders `game`: the nearest on each way down. None when there is none.
fn mod_roots(dir: &Path, game: &BTreeSet<String>, depth: usize) -> Vec<PathBuf> {
    let below = folders(dir);
    if below.iter().any(|(name, _)| game.contains(&name.to_ascii_lowercase())) {
        return vec![dir.to_path_buf()];
    }
    if depth == 0 {
        return Vec::new();
    }
    below.iter().flat_map(|(_, path)| mod_roots(path, game, depth - 1)).collect()
}

/// Whether `dir` holds the database of a downloadable pack.
fn is_pack(dir: &Path) -> bool {
    let Some(database) = find(dir, "database") else { return false };
    let names = fs::read_dir(database).into_iter().flatten().flatten().map(|e| e.file_name());
    names.filter_map(|n| n.to_str().map(str::to_ascii_lowercase)).any(|n| n.starts_with("dlc-database-"))
}

/// A mod: its name and the folders whose files it supplies.
struct Mod {
    name: String,
    /// Each folder to read, and the folder its game paths start in.
    parts: Vec<(PathBuf, PathBuf)>,
}

/// The mods of a run, in the order they apply, and what was left aside.
fn mods(root: &Path, mods_dir: &Path, report: &mut Report) -> io::Result<Vec<Mod>> {
    let whole = |name: String, roots: Vec<PathBuf>| Mod { name, parts: roots.into_iter().map(|r| (r.clone(), r)).collect() };
    let mut out = Vec::new();
    // A pack that was unpacked into the game's folder with a folder of its own.
    for (name, dir) in folders(root) {
        let inner = folders(&dir).into_iter().map(|(_, path)| path);
        let roots: Vec<PathBuf> = std::iter::once(dir).chain(inner).filter(|d| is_pack(d)).collect();
        if !roots.is_empty() {
            out.push(whole(name, roots));
        }
    }
    let entries = match fs::read_dir(mods_dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(out),
        Err(e) => return Err(e),
    };
    let game: BTreeSet<String> = folders(root).into_iter().map(|(name, _)| name.to_ascii_lowercase()).collect();
    let mut own = Vec::new();
    let mut loose = Mod { name: "loose".into(), parts: Vec::new() };
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let lower = name.to_ascii_lowercase();
        if !entry.file_type()?.is_dir() || name.starts_with(['.', '-']) {
            if [".zip", ".rar", ".7z"].iter().any(|end| lower.ends_with(end)) {
                report.archives.push(name);
            }
            report.skipped += 1;
            continue;
        }
        let dir = entry.path();
        // One of the game's folders without a mod's folder around it: the game
        // has the same folders in it, such as `audio/cars`.
        if let Some(original) = find(root, &lower).filter(|_| game.contains(&lower)) {
            let foreign = |n: &str| game.contains(&n.to_ascii_lowercase()) && find(&original, n).is_none();
            if !folders(&dir).iter().any(|(n, _)| foreign(n)) {
                loose.parts.push((dir, mods_dir.to_path_buf()));
                continue;
            }
        }
        let mut roots = mod_roots(&dir, &game, WRAPPERS);
        if roots.is_empty() {
            roots.push(dir);
        }
        own.push((lower, whole(name, roots)));
    }
    report.archives.sort();
    loose.parts.sort();
    if !loose.parts.is_empty() {
        out.push(loose);
    }
    own.sort_by(|a, b| a.0.cmp(&b.0));
    out.extend(own.into_iter().map(|(_, m)| m));
    Ok(out)
}

impl Overlay {
    /// Scans `mods_dir` for `root`. A missing mods folder gives an empty
    /// overlay; an unreadable one is an error.
    pub fn scan(root: &Path, mods_dir: &Path) -> io::Result<Self> {
        let mut overlay = Overlay {
            root: root.to_path_buf(),
            report: Report { mods_dir: mods_dir.to_path_buf(), ..Report::default() },
            ..Overlay::default()
        };
        let mods = mods(root, mods_dir, &mut overlay.report)?;
        // Which mod supplied each key, to count conflicts, and the keys
        // claimed only as another level's fill.
        let mut owner: BTreeMap<String, usize> = BTreeMap::new();
        let mut filled: BTreeSet<String> = BTreeSet::new();
        // Installed livery folders of each car, counted once.
        let mut installed_liveries: BTreeMap<String, usize> = BTreeMap::new();
        for (index, Mod { name, parts }) in mods.iter().enumerate() {
            let mut own: Vec<(String, PathBuf)> = Vec::new();
            for (dir, from) in parts {
                own.extend(files_under(dir, from)?.into_iter().filter(|(k, _)| k != MANIFEST));
            }
            overlay.report.mods.push((name.clone(), own.len()));
            let own_keys: BTreeSet<&str> = own.iter().map(|(k, _)| k.as_str()).collect();
            // Extra liveries: this mod's (stem, NN) -> the next free number.
            let mut moved: BTreeMap<(String, usize), usize> = BTreeMap::new();
            let mut extra = wants_extra_liveries(&mods_dir.join(name))?;
            for (dir, _) in parts {
                extra |= wants_extra_liveries(dir)?;
            }
            if extra {
                for (key, _) in &own {
                    let Some((stem, from)) = livery_slot(key) else { continue };
                    if moved.contains_key(&(stem.to_owned(), from)) {
                        continue;
                    }
                    let base = *installed_liveries.entry(stem.to_owned()).or_insert_with(|| {
                        (0..100)
                            .take_while(|n| find(root, &format!("cars/{stem}/livery_{n:02}")).is_some())
                            .count()
                    });
                    let taken = |n: usize| {
                        let folder = format!("cars/{stem}/livery_{n:02}/");
                        overlay.files.keys().any(|k| k.starts_with(&folder))
                            || moved.iter().any(|((s, _), &to)| s == stem && to == n)
                    };
                    let to = (base..).find(|&n| !taken(n)).expect("a free livery number");
                    moved.insert((stem.to_owned(), from), to);
                }
            }
            let place = |key: &str| match livery_slot(key) {
                Some((stem, from)) => moved
                    .get(&(stem.to_owned(), from))
                    .map_or_else(|| key.to_owned(), |&to| move_livery(key, from, to)),
                None => key.to_owned(),
            };
            let mut claims: Vec<(String, PathBuf, bool)> = Vec::new();
            for (key, path) in &own {
                claims.push((place(key), path.clone(), false));
                if let Some(sibling) = lod_sibling(key)
                    && !own_keys.contains(sibling.as_str())
                    && installed(root, &sibling).is_some()
                {
                    claims.push((place(&sibling), path.clone(), true));
                }
            }
            for (key, path, fill) in claims {
                if owner.insert(key.clone(), index).is_some_and(|before| before != index) {
                    overlay.report.conflicts += 1;
                }
                if fill {
                    filled.insert(key.clone());
                } else {
                    filled.remove(&key);
                }
                if let Some((stem, n)) = livery_slot(&key)
                    && find(root, &format!("cars/{stem}/livery_{n:02}")).is_none()
                {
                    overlay.extra_liveries.insert((stem.to_owned(), n), name.clone());
                }
                overlay.files.insert(key, path);
            }
        }
        overlay.report.extra_liveries = overlay.extra_liveries.len();
        overlay.report.lod_filled = filled.len();
        for key in overlay.files.keys() {
            if installed(root, key).is_some() {
                overlay.report.shadowed += 1;
            } else {
                overlay.report.added += 1;
            }
            let mut dir = key.as_str();
            while let Some(cut) = dir.rfind('/') {
                dir = &dir[..cut];
                overlay.dirs.insert(dir.to_owned());
            }
        }
        Ok(overlay)
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    pub fn report(&self) -> &Report {
        &self.report
    }

    /// The key of `path` when it lies under this overlay's root.
    fn key_of(&self, path: &Path) -> Option<String> {
        key(path.strip_prefix(&self.root).ok()?)
    }

    /// The mod file that replaces `path`, if any.
    pub fn lookup(&self, path: &Path) -> Option<&Path> {
        self.files.get(&self.key_of(path)?).map(PathBuf::as_path)
    }

    /// The livery numbers of car `stem` that only mods supply, with the mod
    /// that supplies each, in number order.
    pub fn extra_liveries(&self, stem: &str) -> Vec<(usize, &str)> {
        let stem = stem.to_ascii_lowercase();
        self.extra_liveries
            .iter()
            .filter(|((s, _), _)| *s == stem)
            .map(|((_, n), m)| (*n, m.as_str()))
            .collect()
    }

    /// Whether `path` is a directory a mod adds files to.
    pub fn has_dir(&self, path: &Path) -> bool {
        self.key_of(path).is_some_and(|k| self.dirs.contains(&k))
    }
}

static OVERLAY: OnceLock<Overlay> = OnceLock::new();

/// Installs the process's overlay once; an empty overlay is not installed,
/// so a run with an empty mods folder takes the same path as one without.
/// Returns false when an overlay was already installed.
pub fn install(overlay: Overlay) -> bool {
    if overlay.is_empty() {
        return OVERLAY.get().is_none();
    }
    OVERLAY.set(overlay).is_ok()
}

/// The installed overlay, if any.
pub fn overlay() -> Option<&'static Overlay> {
    OVERLAY.get()
}

/// How many threads record, so that a run without a recorder only reads this.
static RECORDERS: AtomicUsize = AtomicUsize::new(0);
thread_local! {
    static ASKED: RefCell<Option<Vec<PathBuf>>> = const { RefCell::new(None) };
}

/// Every path that `work` asked [`resolve`] for on this thread: for tests that
/// compare the player's files with a list. Tests beside it in the same process
/// read files too, so other threads do not count, not even those `work` starts.
pub fn recorded<T>(work: impl FnOnce() -> T) -> (T, Vec<PathBuf>) {
    let outer = ASKED.replace(Some(Vec::new()));
    RECORDERS.fetch_add(1, Ordering::Relaxed);
    let out = work();
    RECORDERS.fetch_sub(1, Ordering::Relaxed);
    (out, ASKED.replace(outer).unwrap_or_default())
}

/// The file to read for `path`: the mod file that shadows it, else `path`,
/// else (on a case-sensitive filesystem) its spelling on disk.
pub fn resolve(path: &Path) -> Cow<'_, Path> {
    if RECORDERS.load(Ordering::Relaxed) > 0 {
        ASKED.with_borrow_mut(|asked| {
            if let Some(asked) = asked {
                asked.push(path.to_path_buf());
            }
        });
    }
    if let Some(found) = OVERLAY.get().and_then(|o| o.lookup(path)) {
        return Cow::Owned(found.to_path_buf());
    }
    if !cfg!(windows)
        && !path.exists()
        && let Some(found) = case_variant(path)
    {
        return Cow::Owned(found);
    }
    Cow::Borrowed(path)
}

/// The existing path that differs from `path` only in the ASCII case of the
/// components that do not exist as spelled: the deepest existing ancestor is
/// kept, and each later component is looked up in its directory, exactly
/// first, else ignoring ASCII case (the byte-wise smallest of several such
/// names, so the choice does not depend on listing order). None when `path`
/// exists as spelled or a component has no match. Only a miss lists
/// directories, one per missing component.
pub fn case_variant(path: &Path) -> Option<PathBuf> {
    case_variant_by(path, Path::exists)
}

/// [`case_variant`] with the existence check as a parameter: the test checks
/// the exact spelling, which Windows' own check ignores.
fn case_variant_by(path: &Path, exists: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    let mut missing = Vec::new();
    let mut base = path;
    while !base.as_os_str().is_empty() && !exists(base) {
        missing.push(base.file_name()?);
        base = base.parent()?;
    }
    if missing.is_empty() {
        return None;
    }
    let mut found = base.to_path_buf();
    for name in missing.into_iter().rev() {
        let wanted = name.to_str()?;
        let dir = if found.as_os_str().is_empty() { Path::new(".") } else { found.as_path() };
        let real = fs::read_dir(dir)
            .ok()?
            .flatten()
            .map(|entry| entry.file_name())
            .filter(|n| n.to_str().is_some_and(|n| n.eq_ignore_ascii_case(wanted)))
            .min_by(|a, b| (a != name).cmp(&(b != name)).then_with(|| a.cmp(b)))?;
        found.push(real);
    }
    Some(found)
}

/// [`Overlay::extra_liveries`] of the installed overlay (none without one).
pub fn extra_liveries(stem: &str) -> Vec<(usize, &'static str)> {
    OVERLAY.get().map_or_else(Vec::new, |o| o.extra_liveries(stem))
}

/// A missing file's error with its name: on a phone or a damaged installation the player sees only this text.
fn named<T>(path: &Path, result: io::Result<T>) -> io::Result<T> {
    result.map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => io::Error::new(e.kind(), format!("{}: {e}", path.display())),
        _ => e,
    })
}

/// [`fs::read`] through [`resolve`].
pub fn read(path: impl AsRef<Path>) -> io::Result<Vec<u8>> {
    named(path.as_ref(), fs::read(resolve(path.as_ref())))
}

/// [`fs::read_to_string`] through [`resolve`].
pub fn read_to_string(path: impl AsRef<Path>) -> io::Result<String> {
    named(path.as_ref(), fs::read_to_string(resolve(path.as_ref())))
}

/// [`fs::File::open`] through [`resolve`].
pub fn open(path: impl AsRef<Path>) -> io::Result<fs::File> {
    named(path.as_ref(), fs::File::open(resolve(path.as_ref())))
}

/// [`fs::metadata`] through [`resolve`].
pub fn metadata(path: impl AsRef<Path>) -> io::Result<fs::Metadata> {
    fs::metadata(resolve(path.as_ref()))
}

/// [`Path::is_file`] through [`resolve`].
pub fn is_file(path: impl AsRef<Path>) -> bool {
    resolve(path.as_ref()).is_file()
}

/// [`Path::is_dir`] through [`resolve`], also true for a directory only a mod
/// supplies.
pub fn is_dir(path: impl AsRef<Path>) -> bool {
    let path = path.as_ref();
    resolve(path).is_dir() || OVERLAY.get().is_some_and(|o| o.has_dir(path))
}

/// [`Path::exists`] through [`resolve`] and [`is_dir`].
pub fn exists(path: impl AsRef<Path>) -> bool {
    let path = path.as_ref();
    resolve(path).exists() || OVERLAY.get().is_some_and(|o| o.has_dir(path))
}

/// [`fs::read_dir`] through [`resolve`]: lists the directory as spelled on
/// disk (a mod's own directories are not merged in).
pub fn read_dir(path: impl AsRef<Path>) -> io::Result<fs::ReadDir> {
    fs::read_dir(resolve(path.as_ref()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Rows 974 and 977: another test's reads at the same moment are not on the list.
    #[test]
    fn a_recording_holds_only_the_reads_of_its_own_thread() {
        let stop = std::sync::atomic::AtomicBool::new(false);
        let own: Vec<PathBuf> = (0..200).map(|i| PathBuf::from(format!("own/{i}"))).collect();
        std::thread::scope(|scope| {
            let (started, running) = std::sync::mpsc::channel();
            let (stop, own) = (&stop, &own);
            scope.spawn(move || {
                resolve(Path::new("other"));
                started.send(()).unwrap();
                while !stop.load(Ordering::Relaxed) {
                    resolve(Path::new("other"));
                }
            });
            running.recv().unwrap();
            let (inner, asked) = recorded(|| {
                own.iter().for_each(|path| drop(resolve(path)));
                recorded(|| drop(resolve(Path::new("inner")))).1
            });
            stop.store(true, Ordering::Relaxed);
            assert_eq!((asked, inner), (own.clone(), vec![PathBuf::from("inner")]));
        });
        assert!(recorded(|| ()).1.is_empty());
    }

    /// A fresh temporary folder; removed by the caller.
    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("grid-game-fs-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(path: &Path, bytes: &[u8]) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    #[test]
    fn a_missing_file_is_named() {
        for error in [
            read("nowhere/track.jpk").unwrap_err(),
            read_to_string("nowhere/track.jpk").unwrap_err(),
            open("nowhere/track.jpk").unwrap_err(),
        ] {
            assert_eq!(error.kind(), io::ErrorKind::NotFound);
            assert!(error.to_string().starts_with("nowhere/track.jpk: "), "{error}");
        }
    }

    #[test]
    fn keys_normalize_case_separators_and_dots() {
        assert_eq!(key(Path::new("Cars/LAC/./livery_00/x.PSSG")).unwrap(), "cars/lac/livery_00/x.pssg");
        assert_eq!(key(Path::new("cars/lac/../bmw/a")).unwrap(), "cars/bmw/a");
        assert_eq!(key(Path::new("cars\\lac\\a")).unwrap(), "cars/lac/a");
        assert_eq!(key(Path::new("../a")), None);
    }

    #[test]
    fn lod_siblings_swap_whole_words_only() {
        assert_eq!(
            lod_sibling("cars/lac/livery_00/textures_high/lac_tex_high_00.pssg").unwrap(),
            "cars/lac/livery_00/textures_low/lac_tex_low_00.pssg"
        );
        assert_eq!(
            lod_sibling("cars/lac/livery_00/textures_low/lac_tex_low_00.pssg").unwrap(),
            "cars/lac/livery_00/textures_high/lac_tex_high_00.pssg"
        );
        assert_eq!(lod_sibling("cars/lac/lac_highlod.pssg").unwrap(), "cars/lac/lac_lowlod.pssg");
        assert_eq!(lod_sibling("cars/lac/lac_gen_low.pssg").unwrap(), "cars/lac/lac_gen_high.pssg");
        // `highway`, `slow`, `lowered` are not LOD words.
        assert_eq!(lod_sibling("tracks/highway/slow_lowered.xml"), None);
        assert_eq!(lod_sibling("cars/lac/lac.ned"), None);
    }

    /// Shadowing, order between mods, LOD fill, added files, disabled mods and
    /// the summary counts on a synthetic installation.
    #[test]
    fn overlay_shadows_by_relative_path_in_folder_order() {
        let base = temp("overlay");
        let root = base.join("Grid");
        let mods = base.join("mods");
        let high = "cars/lac/livery_00/textures_high/lac_tex_high_00.pssg";
        let low = "cars/lac/livery_00/textures_low/lac_tex_low_00.pssg";
        write(&root.join(high), b"orig-high");
        write(&root.join(low), b"orig-low");
        write(&root.join("cars/lac/lac.ned"), b"orig-ned");
        write(&root.join("cars/bmw/livery_00/textures_high/bmw_tex_high_00.pssg"), b"orig-bmw-high");
        write(&root.join("cars/bmw/livery_00/textures_low/bmw_tex_low_00.pssg"), b"orig-bmw-low");
        // `a-first` gives a whole Lacetti pair, `b-second` only the high level
        // (with a different case), so it takes both; `c` adds a new file.
        write(&mods.join("a-first").join(high), b"a-high");
        write(&mods.join("a-first").join(low), b"a-low");
        write(&mods.join("a-first/cars/bmw/livery_00/textures_low/bmw_tex_low_00.pssg"), b"a-bmw-low");
        write(&mods.join("B-second/Cars/LAC/livery_00/textures_high/LAC_tex_high_00.pssg"), b"b-high");
        write(&mods.join("c/cars/lac/livery_10/textures_high/lac_tex_high_10.pssg"), b"c-new");
        write(&mods.join("-disabled").join("cars/lac/lac.ned"), b"disabled");
        write(&mods.join("loose.txt"), b"loose");
        let overlay = Overlay::scan(&root, &mods).unwrap();
        let read = |rel: &str| fs::read(overlay.lookup(&root.join(rel)).map_or_else(|| root.join(rel), Path::to_path_buf)).unwrap();
        assert_eq!(read(high), b"b-high");
        assert_eq!(read(low), b"b-high", "the later mod's high level fills its missing low level");
        assert_eq!(read("cars/lac/lac.ned"), b"orig-ned", "a disabled mod changes nothing");
        assert_eq!(read("CARS/BMW/livery_00/textures_high/bmw_tex_high_00.pssg"), b"a-bmw-low", "low fills high");
        assert_eq!(read("cars/bmw/livery_00/textures_low/bmw_tex_low_00.pssg"), b"a-bmw-low");
        assert_eq!(read("cars/lac/livery_10/textures_high/lac_tex_high_10.pssg"), b"c-new");
        assert!(overlay.has_dir(&root.join("cars/lac/livery_10")));
        assert!(overlay.lookup(Path::new("elsewhere/cars/lac/lac.ned")).is_none());
        let report = overlay.report();
        assert_eq!(
            report.mods,
            vec![("a-first".into(), 3), ("B-second".into(), 1), ("c".into(), 1)]
        );
        // Shadowed: lac high+low, bmw high+low; added: livery_10.
        assert_eq!((report.shadowed, report.added, report.lod_filled), (4, 1, 2));
        assert_eq!((report.conflicts, report.skipped), (2, 2));
        assert!(report.line().starts_with("mods dir="), "{}", report.line());
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn livery_keys_move_folder_and_number_words() {
        assert_eq!(livery_slot("cars/lac/livery_07/textures_high/lac_tex_high_07.pssg"), Some(("lac", 7)));
        assert_eq!(livery_slot("cars/lac/lac.ned"), None);
        assert_eq!(livery_slot("cars/lac/livery_x/a"), None);
        assert_eq!(
            move_livery("cars/lac/livery_00/textures_high/lac_tex_high_00.pssg", 0, 11),
            "cars/lac/livery_11/textures_high/lac_tex_high_11.pssg"
        );
        // `_001` is not the number word `_00`.
        assert_eq!(move_livery("cars/a/livery_00/a_001_00.dds", 0, 3), "cars/a/livery_03/a_001_03.dds");
    }

    /// `liveries = extra`: the mod's livery 00 becomes the car's next free
    /// livery and the original 00 stays; a second extra mod takes the number
    /// after it; a mod without the manifest still replaces.
    #[test]
    fn extra_liveries_take_the_next_free_numbers() {
        let base = temp("extra");
        let root = base.join("Grid");
        let mods = base.join("mods");
        let high = |n: usize| format!("cars/lac/livery_{n:02}/textures_high/lac_tex_high_{n:02}.pssg");
        let low = |n: usize| format!("cars/lac/livery_{n:02}/textures_low/lac_tex_low_{n:02}.pssg");
        for n in 0..2 {
            write(&root.join(high(n)), b"orig-high");
            write(&root.join(low(n)), b"orig-low");
        }
        write(&mods.join("a-extra").join(high(0)), b"a-high");
        write(&mods.join("a-extra").join(MANIFEST), b"# extra livery\n[mod]\nLiveries = Extra ; keep 00\n");
        write(&mods.join("b-extra").join(high(1)), b"b-high");
        write(&mods.join("b-extra").join(MANIFEST), b"liveries = extra\n");
        write(&mods.join("c-replace").join(high(1)), b"c-high");
        let overlay = Overlay::scan(&root, &mods).unwrap();
        let read = |rel: &str| fs::read(overlay.lookup(&root.join(rel)).map_or_else(|| root.join(rel), Path::to_path_buf)).unwrap();
        assert_eq!(read(&high(0)), b"orig-high", "the original livery stays");
        assert_eq!(read(&high(2)), b"a-high");
        assert_eq!(read(&low(2)), b"a-high", "the install's low level of the mod's own number is filled");
        assert_eq!(read(&high(3)), b"b-high");
        assert_eq!(read(&high(1)), b"c-high", "a mod without the manifest replaces");
        assert!(overlay.lookup(&root.join(MANIFEST)).is_none(), "the manifest is no game file");
        assert_eq!(overlay.extra_liveries("LAC"), vec![(2, "a-extra"), (3, "b-extra")]);
        let report = overlay.report();
        assert_eq!((report.extra_liveries, report.shadowed, report.added), (2, 2, 4));
        fs::remove_dir_all(&base).unwrap();
    }

    /// However the player unpacks a pack, its files are found once.
    #[test]
    fn a_pack_is_found_under_the_folders_of_its_archive() {
        let base = temp("wrapped");
        let (root, dir) = (base.join("Grid"), base.join("mods"));
        for file in ["cars/lac/lac.csv", "database/database.bin", "tracks/usa/x.xml", "audio/cars/lacgear.ini"] {
            write(&root.join(file), b"game");
        }
        let places = [
            "Pack/", "Pack Archive/Pack/", "Pack Archive/a/Pack/", "",
        ];
        for place in places {
            let _ = fs::remove_dir_all(&dir);
            for file in ["Cars/s20/s20.csv", "database/dlc-database-a1.bin", "audio/cars/s20gear.ini", "readme.txt"] {
                write(&dir.join(format!("{place}{file}")), b"pack");
            }
            let o = Overlay::scan(&root, &dir).unwrap();
            let found = |file: &str| o.lookup(&root.join(file)).is_some();
            assert!(found("cars/s20/s20.csv") && found("database/dlc-database-a1.bin"), "{place}: {:?}", o.files);
            assert!(found("audio/cars/s20gear.ini") && !found("cars/s20gear.ini"), "{place}: {:?}", o.files);
            assert!(o.has_dir(&root.join("cars/s20")) && o.report().mods.len() == 1, "{place}: {:?}", o.report());
        }
        // Too deep is not searched, and a mod's own backup is not taken.
        let _ = fs::remove_dir_all(&dir);
        write(&dir.join("a/b/c/d/e/cars/s20/s20.csv"), b"pack");
        write(&dir.join("mod/cars/lac/lac.csv"), b"new");
        write(&dir.join("mod/backup/cars/lac/lac.csv"), b"old");
        write(&dir.join("New Pack.RAR"), b"packed");
        let o = Overlay::scan(&root, &dir).unwrap();
        assert!(o.lookup(&root.join("cars/s20/s20.csv")).is_none());
        assert_eq!(fs::read(o.lookup(&root.join("cars/lac/lac.csv")).unwrap()).unwrap(), b"new");
        assert_eq!((o.report().archives.as_slice(), o.report().skipped), (&["New Pack.RAR".to_owned()][..], 1));
        assert!(o.report().line().ends_with(r#" packed=["New Pack.RAR"]"#), "{}", o.report().line());
        // In the game's own folder: only a pack, with one or two folders around.
        for place in ["Grid DLC/", "Grid_PC_DLC/Grid DLC/"] {
            write(&root.join(format!("{place}database/dlc-database-a1.bin")), b"pack");
            write(&root.join(format!("{place}cars/s20/s20.csv")), b"pack");
            let o = Overlay::scan(&root, &base.join("none")).unwrap();
            assert!(o.lookup(&root.join("cars/s20/s20.csv")).is_some() && o.report().shadowed == 0, "{place}");
            fs::remove_dir_all(root.join(place.split('/').next().unwrap())).unwrap();
        }
        write(&root.join("Backup/database/database.bin"), b"old");
        assert!(Overlay::scan(&root, &base.join("none")).unwrap().is_empty());
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn missing_or_empty_mods_folder_is_an_empty_overlay() {
        let base = temp("empty");
        let overlay = Overlay::scan(&base, &base.join("absent")).unwrap();
        assert!(overlay.is_empty());
        fs::create_dir_all(base.join("mods/empty-mod")).unwrap();
        let overlay = Overlay::scan(&base, &base.join("mods")).unwrap();
        assert!(overlay.is_empty());
        assert_eq!(overlay.report().mods, vec![("empty-mod".into(), 0)]);
        fs::remove_dir_all(&base).unwrap();
    }

    /// A name the data spells in another case than the file on disk resolves
    /// to the file on disk (row 86). The walk is tested directly with an
    /// exact-spelling existence check because Windows' filesystem already
    /// ignores case, so `resolve` never needs it there; a name that exists as
    /// spelled is not walked.
    #[test]
    fn case_variant_finds_the_spelling_on_disk() {
        let root = temp("case");
        write(&root.join("tracks/usa/Washington/route_0/Track.PSSG"), b"x");
        write(&root.join("cars/lac/lac.ned"), b"y");
        // Exists with every component below `root` spelled as on disk.
        let exact = |path: &Path| {
            let Ok(rel) = path.strip_prefix(&root) else { return path.exists() };
            let mut dir = root.clone();
            rel.iter().all(|name| {
                let listed = fs::read_dir(&dir).is_ok_and(|mut list| list.any(|e| e.is_ok_and(|e| e.file_name() == name)));
                dir.push(name);
                listed
            })
        };
        let case_variant = |path: &Path| case_variant_by(path, exact);
        let found = case_variant(&root.join("TRACKS/usa/washington/Route_0/track.pssg")).unwrap();
        let on_disk: Vec<_> = found.strip_prefix(&root).unwrap().iter().map(|c| c.to_str().unwrap().to_owned()).collect();
        assert_eq!(on_disk, ["tracks", "usa", "Washington", "route_0", "Track.PSSG"]);
        assert_eq!(fs::read(found).unwrap(), b"x");
        assert_eq!(case_variant(&root.join("cars/lac/lac.ned")), None, "an existing path is not walked");
        assert_eq!(case_variant(&root.join("cars/LAC/missing.ned")), None, "a missing file stays missing");
        assert_eq!(case_variant(&root.join("cars/lac/lac.ned/x")), None, "a file is no directory");
        if !cfg!(windows) {
            assert_eq!(read(root.join("TRACKS/USA/WASHINGTON/ROUTE_0/TRACK.PSSG")).unwrap(), b"x");
            assert!(is_dir(root.join("Tracks/USA")));
        }
        fs::remove_dir_all(&root).unwrap();
    }

    /// Without an installed overlay every wrapper reads the path itself.
    #[test]
    fn without_an_overlay_resolve_is_the_identity() {
        let path = Path::new("C:/Grid/cars/lac/lac.ned");
        if OVERLAY.get().is_none() {
            assert!(matches!(resolve(path), Cow::Borrowed(p) if p == path));
        }
    }

    /// Real mods the player has put in a local folder: every shadowed texture
    /// package must hold the same texture names, sizes and formats as the
    /// original it replaces, or the car would lose textures. Reads
    /// `GRID_MODS_DIR` (default: `local/mods` of the repository); without such
    /// a folder there is nothing to check. Mod files never enter the repository
    /// (docs/MODS.md section 6).
    #[test]
    #[ignore = "requires GRID_GAME_ROOT and a local mods folder"]
    fn local_mod_texture_packages_match_the_originals() {
        let root = PathBuf::from(std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT"));
        let mods = std::env::var_os("GRID_MODS_DIR").map(PathBuf::from).unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../local/mods")
        });
        let overlay = Overlay::scan(&root, &mods).unwrap();
        println!("{}", overlay.report().line());
        let mut checked = 0;
        for (key, file) in &overlay.files {
            let original = root.join(key);
            if !key.ends_with(".pssg") || !key.contains("textures_") || !original.is_file() {
                continue;
            }
            let set = |bytes: &[u8]| -> BTreeMap<String, (u32, u32, crate::texture::Format)> {
                let tree = crate::pssg::read_tree(bytes).unwrap();
                crate::texture::read_textures(&tree)
                    .unwrap()
                    .into_iter()
                    .map(|t| (String::from_utf8_lossy(t.id).into_owned(), (t.width, t.height, t.format)))
                    .collect()
            };
            let (modded, installed) = (fs::read(file).unwrap(), fs::read(&original).unwrap());
            let (modded, installed) = (set(&modded), set(&installed));
            let names = |m: &BTreeMap<String, _>| m.keys().cloned().collect::<Vec<_>>();
            assert_eq!(names(&modded), names(&installed), "{key}: texture names differ from the original");
            for (name, shape) in &modded {
                if shape != &installed[name] {
                    println!("{key}: {name} {shape:?} replaces {:?}", installed[name]);
                }
            }
            checked += 1;
        }
        println!("checked {checked} shadowed texture packages");
    }
}
