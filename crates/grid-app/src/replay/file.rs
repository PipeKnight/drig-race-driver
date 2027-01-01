//! Saved race replays: the file of one recorded race (docs/REPLAY.md "Saved
//! replays"; backlog row 830). The original draws a save button and binds a
//! key, and nothing answers; the format is AUTHORED.
//!
//! ```text
//! magic   "DRIGRPLY"
//! u32     container version
//! section tag [4], length u64, CRC-32 u32, data; repeated:
//!   META  JSON: what the race was, for the list ([`Meta`])
//!   SIDE  JSON: laps, director zones, marshals' cues ([`Side`])
//!   INDX  number of the first frame, then every frame's tick, chunk and
//!         length, deflated; frames refer to each other by number
//!   CHNK  one chunk of the recording, deflated on its own
//!   "END " nothing: a file without it was not written to its end
//! ```
//!
//! Numbers are little endian. A reader skips tags it does not know. The
//! frames hold recorded states, so a newer game shows the race as it was
//! driven; how their bytes are read is [`super::frame::VERSION`].
use super::stream::{Entry, Export, Stream};
use flate2::{Compression, Crc, read::DeflateDecoder, write::DeflateEncoder};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs::File,
    io::{BufWriter, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

const MAGIC: &[u8; 8] = b"DRIGRPLY";
/// Changes only when an older program could not read the sections any more.
pub const CONTAINER: u32 = 1;
pub const EXTENSION: &str = "drigreplay";
/// The command-line flag that plays a file (`settings::load_race`).
pub const FLAG: &str = "--saved-replay";
/// Limits of what a reader accepts, so a damaged file cannot fill the memory.
const MAX_JSON: u64 = 16 << 20;
const MAX_INDEX: usize = 256 << 20;
const MAX_CHUNK: usize = 16 << 20;
const HEADER: u64 = 4 + 8 + 4;

#[derive(Debug)]
pub enum Error {
    /// Written by a newer version of the game.
    Newer,
    /// Not a replay, cut short or changed.
    Damaged(&'static str),
    /// The disk is full.
    Full,
    Io(std::io::Error),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Newer => write!(f, "written by a newer version"),
            Self::Damaged(what) => write!(f, "damaged ({what})"),
            Self::Full => write!(f, "the disk is full"),
            Self::Io(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        use std::io::ErrorKind as K;
        match error.kind() {
            K::StorageFull | K::QuotaExceeded | K::FileTooLarge => Self::Full,
            K::UnexpectedEof => Self::Damaged("cut short"),
            _ => Self::Io(error),
        }
    }
}

/// What the race was: read alone for the list.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Meta {
    /// The program that saved it.
    pub version: String,
    /// Unix seconds.
    pub saved: u64,
    /// First and last tick shown. A clip has frames before the first.
    pub ticks: (u64, u64),
    /// A part of a race (clip.rs).
    pub clip: bool,
    /// Bytes of the recording before compression.
    pub bytes: u64,
    /// The player's place from 1 and race time in seconds, when classified.
    pub place: Option<u32>,
    pub time: Option<f64>,
    /// How to build the same scene again: settings keys (`game.route`) and
    /// their values, each choice written out (scene.rs).
    pub scene: BTreeMap<String, String>,
}

/// What playback needs beside the frames.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Side {
    /// The player's lap starts, ticks.
    pub laps: Vec<u64>,
    /// Director zones the player entered: tick, zone.
    pub entries: Vec<(u64, u64)>,
    /// The marshals' cues and view demand, tick and bits; empty when their
    /// start was lost.
    pub cues: Vec<(u64, u64)>,
    pub demand: Vec<(u64, u64)>,
    /// The tick of GO: the time of day and the headlights follow the race
    /// clock.
    pub go: Option<u64>,
    /// Crashes the stands react to: tick and place.
    pub crashes: Vec<(u64, [f32; 3])>,
}

fn places(v: &Value) -> Option<Vec<(u64, [f32; 3])>> {
    let one = |p: &Value| {
        let mut place = [0.; 3];
        for (i, x) in place.iter_mut().enumerate() {
            *x = p.get(i + 1)?.as_f64()? as f32;
        }
        Some((p.get(0)?.as_u64()?, place))
    };
    v.as_array()?.iter().map(one).collect()
}

fn pairs(v: &Value) -> Option<Vec<(u64, u64)>> {
    v.as_array()?.iter().map(|p| Some((p.get(0)?.as_u64()?, p.get(1)?.as_u64()?))).collect()
}

impl Meta {
    fn to_json(&self) -> Value {
        json!({
            "frames": super::frame::VERSION,
            "clip": self.clip,
            "version": self.version,
            "saved": self.saved,
            "ticks": [self.ticks.0, self.ticks.1],
            "bytes": self.bytes,
            "place": self.place,
            "time": self.time,
            "scene": self.scene,
        })
    }

    fn from_json(v: &Value) -> Option<Self> {
        let ticks = v.get("ticks")?;
        let ticks = (ticks.get(0)?.as_u64()?, ticks.get(1)?.as_u64()?);
        Some(Self {
            version: v.get("version")?.as_str()?.to_owned(),
            saved: v.get("saved")?.as_u64()?,
            ticks: (ticks.0 <= ticks.1).then_some(ticks)?,
            clip: v.get("clip").and_then(Value::as_bool).unwrap_or(false),
            bytes: v.get("bytes")?.as_u64()?,
            place: v.get("place").and_then(Value::as_u64).and_then(|p| p.try_into().ok()),
            time: v.get("time").and_then(Value::as_f64),
            scene: v
                .get("scene")?
                .as_object()?
                .iter()
                .map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned())))
                .collect::<Option<_>>()?,
        })
    }

    /// Seconds from the first to the last tick shown.
    pub fn seconds(&self) -> f64 {
        super::seconds(self.ticks.1 - self.ticks.0)
    }
}

impl Side {
    /// Without what comes after tick `end`. What came before a clip's first
    /// tick stays: cameras, marshals and stands act on it.
    pub(super) fn until(mut self, end: u64) -> Self {
        self.laps.retain(|&t| t <= end);
        self.entries.retain(|e| e.0 <= end);
        self.cues.retain(|e| e.0 <= end);
        self.demand.retain(|e| e.0 <= end);
        self.crashes.retain(|e| e.0 <= end);
        self
    }

    fn to_json(&self) -> Value {
        let crashes: Vec<_> = self.crashes.iter().map(|(tick, [x, y, z])| json!([tick, x, y, z])).collect();
        json!({
            "laps": self.laps, "entries": self.entries, "cues": self.cues, "demand": self.demand, "go": self.go,
            "crashes": crashes,
        })
    }

    /// A list this version does not find stays empty.
    fn from_json(v: &Value) -> Self {
        let list = |name| v.get(name).and_then(pairs).unwrap_or_default();
        Self {
            laps: v.get("laps").and_then(|l| l.as_array()?.iter().map(Value::as_u64).collect()).unwrap_or_default(),
            entries: list("entries"),
            cues: list("cues"),
            demand: list("demand"),
            go: v.get("go").and_then(Value::as_u64),
            crashes: v.get("crashes").and_then(places).unwrap_or_default(),
        }
    }
}

fn crc(parts: &[&[u8]]) -> u32 {
    let mut crc = Crc::new();
    parts.iter().for_each(|p| crc.update(p));
    crc.sum()
}

fn section(out: &mut impl Write, tag: &[u8; 4], data: &[u8]) -> std::io::Result<()> {
    out.write_all(tag)?;
    out.write_all(&(data.len() as u64).to_le_bytes())?;
    out.write_all(&crc(&[data]).to_le_bytes())?;
    out.write_all(data)
}

fn deflate(head: &[u8], data: &[u8]) -> std::io::Result<Vec<u8>> {
    let mut out = DeflateEncoder::new(head.to_vec(), Compression::default());
    out.write_all(data)?;
    out.finish()
}

/// Exactly `len` bytes, or nothing.
fn inflate(data: &[u8], len: usize) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(len);
    DeflateDecoder::new(data).take(len as u64 + 1).read_to_end(&mut out).ok()?;
    (out.len() == len).then_some(out)
}

/// Writes the race to `path`: beside it first, and in its place once complete.
/// Returns the size of the file.
pub fn write(path: &Path, meta: &Meta, side: &Side, race: Export) -> Result<u64, Error> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let part = path.with_extension("part");
    let written = fill(&part, meta, side, race).and_then(|size| {
        std::fs::rename(&part, path)?;
        Ok(size)
    });
    if written.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    written
}

fn fill(part: &Path, meta: &Meta, side: &Side, race: Export) -> Result<u64, Error> {
    let mut out = BufWriter::new(File::create(part)?);
    out.write_all(MAGIC)?;
    out.write_all(&CONTAINER.to_le_bytes())?;
    section(&mut out, b"META", meta.to_json().to_string().as_bytes())?;
    section(&mut out, b"SIDE", side.to_json().to_string().as_bytes())?;
    let mut index = Vec::with_capacity(race.index.len() * 16);
    for e in &race.index {
        index.extend(e.tick.to_le_bytes());
        index.extend(e.chunk.to_le_bytes());
        index.extend(e.len.to_le_bytes());
    }
    let mut head = race.first.to_le_bytes().to_vec();
    head.extend((index.len() as u32).to_le_bytes());
    section(&mut out, b"INDX", &deflate(&head, &index)?)?;
    race.each(|number, data| {
        let mut head = number.to_le_bytes().to_vec();
        head.extend((data.len() as u32).to_le_bytes());
        section(&mut out, b"CHNK", &deflate(&head, data)?)
    })?;
    section(&mut out, b"END ", &[])?;
    let file = out.into_inner().map_err(|e| e.into_error())?;
    // A full disk can show only here.
    file.sync_all()?;
    Ok(file.metadata()?.len())
}

/// Walks the sections of a file.
struct Sections {
    file: File,
    size: u64,
    next: u64,
}

struct Header {
    tag: [u8; 4],
    at: u64,
    len: u64,
    crc: u32,
}

impl Sections {
    fn open(path: &Path) -> Result<Self, Error> {
        let mut file = File::open(path)?;
        let size = file.metadata()?.len();
        let mut head = [0; 12];
        file.read_exact(&mut head)?;
        if &head[..8] != MAGIC {
            return Err(Error::Damaged("not a replay"));
        }
        if u32::from_le_bytes(head[8..].try_into().unwrap()) > CONTAINER {
            return Err(Error::Newer);
        }
        Ok(Self { file, size, next: 12 })
    }

    fn next(&mut self) -> Result<Header, Error> {
        let mut head = [0; HEADER as usize];
        self.file.seek(SeekFrom::Start(self.next))?;
        self.file.read_exact(&mut head)?;
        let len = u64::from_le_bytes(head[4..12].try_into().unwrap());
        let at = self.next + HEADER;
        if len > self.size.saturating_sub(at) {
            return Err(Error::Damaged("cut short"));
        }
        self.next = at + len;
        Ok(Header {
            tag: head[..4].try_into().unwrap(),
            at,
            len,
            crc: u32::from_le_bytes(head[12..].try_into().unwrap()),
        })
    }

    fn json(&mut self, h: &Header) -> Result<Value, Error> {
        if h.len > MAX_JSON {
            return Err(Error::Damaged("text"));
        }
        serde_json::from_slice(&bytes(&mut self.file, h)?).map_err(|_| Error::Damaged("text"))
    }

    fn meta(&mut self) -> Result<Meta, Error> {
        loop {
            let h = self.next()?;
            match &h.tag {
                b"META" => {
                    let v = self.json(&h)?;
                    // Before the rest: a newer game may write other fields.
                    let frames = v.get("frames").and_then(Value::as_u64).ok_or(Error::Damaged("description"))?;
                    if frames > u64::from(super::frame::VERSION) {
                        return Err(Error::Newer);
                    }
                    return Meta::from_json(&v).ok_or(Error::Damaged("description"));
                }
                b"END " => return Err(Error::Damaged("description")),
                _ => {}
            }
        }
    }
}

fn bytes(file: &mut File, h: &Header) -> Result<Vec<u8>, Error> {
    let mut data = vec![0; h.len as usize];
    file.seek(SeekFrom::Start(h.at))?;
    file.read_exact(&mut data)?;
    if crc(&[&data]) != h.crc {
        return Err(Error::Damaged("checksum"));
    }
    Ok(data)
}

/// The chunks of an open file, for [`Stream::saved`].
pub(super) struct SavedChunks {
    file: File,
    at: BTreeMap<u32, Header>,
}

impl SavedChunks {
    /// Chunk `number`, which holds `len` bytes of frames.
    pub(super) fn read(&mut self, number: u32, len: usize) -> Option<Vec<u8>> {
        let read = bytes(&mut self.file, self.at.get(&number)?)
            .and_then(|data| data.get(8..).and_then(|d| inflate(d, len)).ok_or(Error::Damaged("chunk")));
        // Named once; playback holds the last good picture there.
        read.inspect_err(|error| {
            bevy::log::error!("Saved replay, part {number}: {error}");
            self.at.remove(&number);
        })
        .ok()
    }
}

/// A saved race, open for playback.
pub struct Saved {
    pub path: PathBuf,
    pub meta: Meta,
    pub side: Side,
    pub stream: Stream,
}

/// What the race was, without reading the recording.
pub fn read_meta(path: &Path) -> Result<Meta, Error> {
    Sections::open(path)?.meta()
}

/// Opens a file and checks its structure; a chunk's checksum is checked when
/// playback reads it.
pub fn open(path: &Path) -> Result<Saved, Error> {
    let mut sections = Sections::open(path)?;
    let meta = sections.meta()?;
    let (mut side, mut first, mut index, mut at) = (Side::default(), 0, Vec::new(), BTreeMap::new());
    loop {
        let h = sections.next()?;
        match &h.tag {
            b"SIDE" => side = Side::from_json(&sections.json(&h)?),
            b"INDX" => {
                (first, index) = read_index(&bytes(&mut sections.file, &h)?).ok_or(Error::Damaged("index"))?;
            }
            b"CHNK" => {
                let mut head = [0; 8];
                if h.len < 8 {
                    return Err(Error::Damaged("chunk"));
                }
                sections.file.seek(SeekFrom::Start(h.at))?;
                sections.file.read_exact(&mut head)?;
                at.insert(u32::from_le_bytes(head[..4].try_into().unwrap()), h);
            }
            b"END " if h.len == 0 && h.crc == 0 => break,
            b"END " => return Err(Error::Damaged("end")),
            _ => {}
        }
    }
    if index.is_empty() || index.iter().any(|e| !at.contains_key(&e.chunk)) {
        return Err(Error::Damaged("index"));
    }
    Ok(Saved { path: path.to_owned(), meta, side, stream: Stream::saved(first, index, SavedChunks { file: sections.file, at }) })
}

/// The first frame's number and the frames.
fn read_index(data: &[u8]) -> Option<(u32, Vec<Entry>)> {
    let head = |i: usize| Some(u32::from_le_bytes(data.get(i..i + 4)?.try_into().ok()?));
    let (first, len) = (head(0)?, head(4)? as usize);
    if len > MAX_INDEX || !len.is_multiple_of(16) || first as usize > MAX_INDEX / 16 {
        return None;
    }
    let raw = inflate(&data[8..], len)?;
    let mut out: Vec<Entry> = Vec::with_capacity(len / 16);
    for e in raw.as_chunks::<16>().0 {
        let word = |i: usize| u32::from_le_bytes(e[i..i + 4].try_into().unwrap());
        let (tick, chunk, len) = (u64::from_le_bytes(e[..8].try_into().unwrap()), word(8), word(12));
        let offset = match out.last() {
            Some(last) if last.tick >= tick || last.chunk > chunk => return None,
            Some(last) if last.chunk == chunk => last.offset.checked_add(last.len)?,
            _ => 0,
        };
        if offset.checked_add(len)? as usize > MAX_CHUNK {
            return None;
        }
        out.push(Entry { tick, chunk, offset, len });
    }
    Some((first, out))
}

/// A file of the replay folder: what it is, or why it cannot be played.
pub struct Listed {
    pub path: PathBuf,
    pub size: u64,
    pub meta: Result<Meta, Error>,
}

/// The saved replays in `dir`, newest first.
pub fn list(dir: &Path) -> Vec<Listed> {
    let mut out: Vec<Listed> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION)))
        .filter_map(|path| Some(Listed { size: std::fs::metadata(&path).ok()?.len(), meta: read_meta(&path), path }))
        .collect();
    let when = |l: &Listed| l.meta.as_ref().map_or(0, |m| m.saved);
    out.sort_by(|a, b| when(b).cmp(&when(a)).then_with(|| b.path.cmp(&a.path)));
    out
}

#[cfg(test)]
pub(super) mod tests {
    use super::{
        super::{
            frame::{Decoder, Encoder, Snapshot, tests::{snapshot, wobbling}},
            stream::Limits,
        },
        *,
    };

    pub fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("grid-replay-file-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A race of `n` frames, recorded as `Replay::record` does.
    pub fn race(n: u64, spool: Option<PathBuf>, memory: usize) -> Stream {
        race_of(snapshot, n, spool, memory)
    }

    fn race_of(snapshot: fn(u64) -> Snapshot, n: u64, spool: Option<PathBuf>, memory: usize) -> Stream {
        let mut stream = Stream::new(Limits { memory, chunk: 15_000, spool: 1 << 30 }, spool);
        let mut encoder = Encoder::default();
        for k in 0..n {
            assert!(stream.record(&mut encoder, &snapshot(k * 2)));
        }
        stream
    }

    pub fn all(stream: &mut Stream) -> Vec<Snapshot> {
        let mut decoder = Decoder::default();
        stream.frames().map(|n| decoder.snapshot(n, |k| stream.read(k)).unwrap()).collect()
    }

    pub fn meta(stream: &Stream) -> Meta {
        let frames = stream.frames();
        Meta {
            version: "0.0.0-test".into(),
            saved: 1_798_329_600,
            ticks: (stream.tick(frames.start), stream.tick(frames.end - 1)),
            clip: false,
            bytes: stream.export().unwrap().bytes(),
            place: Some(3),
            time: Some(61.5),
            scene: [("game.route".to_owned(), "tracks/a/b/route_0".to_owned())].into(),
        }
    }

    pub fn side() -> Side {
        Side { laps: vec![4, 90], entries: vec![(0, 2), (17, 0)], cues: vec![(0, 0), (12, 5)], demand: vec![(0, 8)], go: Some(3), crashes: vec![(9, [1.5, -0.1, 300.25])] }
    }

    #[test]
    fn a_saved_race_comes_back_exactly() {
        let dir = folder("round");
        // From memory and the cache file, and from memory alone, where the
        // oldest frames are gone.
        for spool in [Some(dir.join("replay.spool")), None] {
            let whole = spool.is_some();
            let mut live = race(300, spool, 40_000);
            assert_eq!(live.frames().start == 0, whole);
            assert_eq!(live.spooled_bytes() > 0, whole);
            let path = dir.join("race.drigreplay");
            let meta = meta(&live);
            let size = write(&path, &meta, &side(), live.export().unwrap()).unwrap();
            assert_eq!(size, std::fs::metadata(&path).unwrap().len());
            assert!(!path.with_extension("part").exists());
            assert_eq!(read_meta(&path).unwrap(), meta);
            let mut saved = open(&path).unwrap();
            assert_eq!((&saved.meta, &saved.side), (&meta, &side()));
            let want = all(&mut live);
            assert_eq!(all(&mut saved.stream), want);
            // Any order, as a rewinding player reads.
            let (mut decoder, first) = (Decoder::default(), saved.stream.frames().start);
            assert_eq!(first, live.frames().start);
            for n in [250, 3, 120, 119, 0, 299].into_iter().filter(|&n| n < want.len()) {
                assert_eq!(decoder.snapshot(first + n, |k| saved.stream.read(k)).unwrap(), want[n]);
            }
            // It is full: a race never records into it.
            assert!(saved.stream.full() && !saved.stream.push(9999, &[0; 9]));
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_clip_forgets_what_comes_after_it() {
        let side = Side { crashes: vec![(9, [1.; 3]), (30, [2.; 3])], ..side() };
        let cut = side.until(12);
        assert_eq!((cut.laps, cut.entries, cut.cues), (vec![4], vec![(0, 2)], vec![(0, 0), (12, 5)]));
        assert_eq!((cut.demand, cut.go, cut.crashes), (vec![(0, 8)], Some(3), vec![(9, [1.; 3])]));
    }

    /// Every byte of a file matters or is reported; nothing panics.
    #[test]
    fn a_damaged_file_is_reported() {
        let dir = folder("damage");
        let path = dir.join("race.drigreplay");
        let live = race(40, None, 40_000);
        write(&path, &meta(&live), &side(), live.export().unwrap()).unwrap();
        let good = std::fs::read(&path).unwrap();
        let readable = |bytes: &[u8]| -> Result<bool, Error> {
            std::fs::write(&path, bytes)?;
            let mut saved = open(&path)?;
            Ok(saved.stream.frames().all(|n| saved.stream.read(n).is_some()))
        };
        assert!(readable(&good).unwrap());
        for cut in [0, 7, 11, 12, 20, good.len() / 2, good.len() - 1] {
            assert!(matches!(readable(&good[..cut]), Err(Error::Damaged(_))), "cut at {cut}");
        }
        for at in (0..good.len()).step_by(7) {
            let mut bad = good.clone();
            bad[at] ^= 0x10;
            // A changed tag makes an unknown section, which is skipped.
            assert!(!matches!(readable(&bad), Ok(true)) || bad[at].is_ascii_uppercase(), "byte {at}");
        }
        let mut newer = good.clone();
        newer[8] = 2;
        assert!(matches!(readable(&newer), Err(Error::Newer)));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_section_of_a_later_version_is_skipped() {
        let dir = folder("later");
        let path = dir.join("race.drigreplay");
        let live = race(40, None, 40_000);
        write(&path, &meta(&live), &side(), live.export().unwrap()).unwrap();
        let good = std::fs::read(&path).unwrap();
        let mut more = good[..12].to_vec();
        section(&mut more, b"CLIP", b"start and end").unwrap();
        more.extend(&good[12..]);
        std::fs::write(&path, more).unwrap();
        assert_eq!(open(&path).unwrap().side, side());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_list_shows_the_newest_first_and_names_what_it_cannot_play() {
        let dir = folder("list");
        let live = race(10, None, 40_000);
        for (name, saved) in [("a", 5), ("b", 9)] {
            let meta = Meta { saved, ..meta(&live) };
            write(&dir.join(name).with_extension(EXTENSION), &meta, &side(), live.export().unwrap()).unwrap();
        }
        std::fs::write(dir.join("c.drigreplay"), b"nonsense").unwrap();
        std::fs::write(dir.join("notes.txt"), b"x").unwrap();
        std::fs::write(dir.join("d.part"), b"x").unwrap();
        let shown = list(&dir);
        let names: Vec<_> = shown.iter().map(|l| l.path.file_stem().unwrap().to_str().unwrap()).collect();
        assert_eq!(names, ["b", "a", "c"]);
        assert!(shown[2].meta.is_err() && shown[0].size > 0);
        assert!(list(&dir.join("missing")).is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// The files of released versions stay readable. This one was written by
    /// this test when frame version 1 was made (synthetic cars, no game data).
    /// If it or the next one fails after a change to `frame.rs`, the bytes of a frame
    /// have changed: raise `frame::VERSION`, keep the old reading for the old
    /// number, and add a file of the new version here.
    #[test]
    fn a_file_of_version_1_still_plays() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/replay/saved/v1.drigreplay");
        let mut saved = open(&path).unwrap();
        assert_eq!(saved.side, side());
        assert_eq!(saved.meta.scene["game.route"], "tracks/a/b/route_0");
        let frames = all(&mut saved.stream);
        assert!(frames.len() > super::super::frame::KEY_INTERVAL);
        assert!(frames.iter().all(|f| *f == snapshot(f.tick)));
    }

    /// Version 2: a wheel wobbles. `GRID_WRITE_REPLAY_SAMPLE` writes the file.
    #[test]
    fn a_file_of_version_2_still_plays() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/replay/saved/v2.drigreplay");
        if std::env::var_os("GRID_WRITE_REPLAY_SAMPLE").is_some() {
            let live = race_of(wobbling, 70, None, 40_000);
            write(&path, &meta(&live), &side(), live.export().unwrap()).unwrap();
        }
        let mut saved = open(&path).unwrap();
        let frames = all(&mut saved.stream);
        assert!(frames.iter().any(|f| f.cars[0].geometry[2].look.wobble != 0.));
        assert!(frames.iter().all(|f| *f == wobbling(f.tick)));
    }
}
