//! The replay byte stream: encoded frames appended to chunks, the newest
//! chunks in memory and older ones spooled to a cache file, like the
//! original's two replay buffers (docs/REPLAY.md):
//!
//! - an in-memory buffer of 0x380000 bytes (3.5 MiB), constructed at
//!   0x64EDDF/0x936670 inside the 7.5 MiB `REPLAY` pool of
//!   `system/updateMemoryMap.xml`; seeks clamp to its oldest time (0x91CC00),
//!   which bounds Instant Replay;
//! - a disk-backed stream (`replay.pbf` in the per-user replay cache, opened
//!   with overlapped unbuffered I/O at 0x871D40) created with the limit
//!   0x7D000000 bytes (0x92E0E0), which keeps the whole race for the full
//!   replay. Without the cache the original keeps memory only ("Cache will
//!   be disabled").
//!
//! The chunk size and the file format are AUTHORED; the file is the port's
//! own private spool, deleted when the stream is cleared or dropped.
//!
//! A finished recording leaves through [`Stream::export`] (a saved replay,
//! file.rs) and comes back as [`Stream::saved`], which reads its chunks from
//! that file and records nothing.
use super::{
    file::SavedChunks,
    frame::{Encoder, Snapshot},
};
use std::{
    collections::VecDeque,
    fs::File,
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

/// [D] in-memory replay buffer, bytes.
pub const MEMORY_BYTES: usize = 0x38_0000;
/// [D] disk-backed replay stream limit, bytes.
pub const SPOOL_BYTES: u64 = 0x7D00_0000;
/// AUTHORED chunk size (the REPLAY pool is requested with 0x100000 at
/// 0x64EE25).
pub const CHUNK_BYTES: usize = 0x10_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub memory: usize,
    pub chunk: usize,
    pub spool: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            memory: MEMORY_BYTES,
            chunk: CHUNK_BYTES,
            spool: SPOOL_BYTES,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Entry {
    pub tick: u64,
    pub chunk: u32,
    pub offset: u32,
    pub len: u32,
}

#[derive(Debug)]
struct Chunk {
    number: u32,
    data: Option<Vec<u8>>,
    /// Offset in the spool file once written there.
    spooled: Option<u64>,
    len: usize,
}

struct Spool {
    file: Arc<SpoolFile>,
    written: u64,
    /// The handle an opened [`Export`] reads with.
    own: Option<File>,
}

/// The cache file, removed once neither the stream nor an [`Export`] needs it.
struct SpoolFile {
    path: PathBuf,
    file: File,
}

/// The cache files that streams and exports of this process hold: the next
/// race must not write over one that is still being saved.
static HELD: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

impl SpoolFile {
    /// `path`, or a sibling with a number while an earlier file is held.
    fn create(path: &Path) -> Option<Arc<Self>> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).ok()?;
        }
        let mut held = HELD.lock().unwrap_or_else(|e| e.into_inner());
        let stem = path.file_stem()?.to_string_lossy().into_owned();
        let extension = path.extension().map_or(String::new(), |e| format!(".{}", e.to_string_lossy()));
        let mut free = path.to_owned();
        let mut n = 2;
        while held.contains(&free) {
            free = path.with_file_name(format!("{stem}-{n}{extension}"));
            n += 1;
        }
        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&free)
            .ok()?;
        held.push(free.clone());
        Some(Arc::new(Self { path: free, file }))
    }
}

impl Drop for SpoolFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
        HELD.lock().unwrap_or_else(|e| e.into_inner()).retain(|p| *p != self.path);
    }
}

/// A recording to save: its frames and where the bytes of each chunk are.
/// It stays readable when the stream is cleared or dropped.
pub struct Export {
    /// Number of the first frame: frames refer to each other by number.
    pub(super) first: u32,
    pub(super) index: Vec<Entry>,
    /// Number, place and length.
    chunks: Vec<(u32, Held, usize)>,
    spool: Option<Arc<SpoolFile>>,
}

enum Held {
    Memory(Vec<u8>),
    Spooled { at: u64, len: usize },
}

impl Export {
    pub fn bytes(&self) -> u64 {
        self.index.iter().map(|e| u64::from(e.len)).sum()
    }

    /// The recording as a stream to read, apart from the one it came from.
    pub(super) fn open(self) -> std::io::Result<Stream> {
        let own = self.spool.as_ref().map(|s| File::open(&s.path)).transpose()?;
        let mut stream = Stream::new(Limits::default(), None);
        stream.chunks = self
            .chunks
            .into_iter()
            .map(|(number, held, len)| match held {
                Held::Memory(data) => Chunk { number, data: Some(data), spooled: None, len },
                Held::Spooled { at, .. } => Chunk { number, data: None, spooled: Some(at), len },
            })
            .collect();
        stream.starts_at(self.first, self.index);
        stream.spool = self.spool.map(|file| Spool { file, written: 0, own });
        Ok(stream)
    }

    /// Every chunk in order, with its number.
    pub(super) fn each(self, mut take: impl FnMut(u32, &[u8]) -> std::io::Result<()>) -> std::io::Result<()> {
        // A handle of its own: the stream moves the position of the other.
        let mut file = self.spool.as_ref().map(|s| File::open(&s.path)).transpose()?;
        for (number, held, _) in self.chunks {
            match (held, &mut file) {
                (Held::Memory(data), _) => take(number, &data)?,
                (Held::Spooled { at, len }, Some(file)) => {
                    let mut data = vec![0; len];
                    file.seek(SeekFrom::Start(at))?;
                    file.read_exact(&mut data)?;
                    take(number, &data)?;
                }
                (Held::Spooled { .. }, None) => return Err(std::io::ErrorKind::NotFound.into()),
            }
        }
        Ok(())
    }
}

pub struct Stream {
    limits: Limits,
    chunks: VecDeque<Chunk>,
    index: Vec<Entry>,
    /// Frames before this one are gone (dropped without a spool).
    first: usize,
    spool: Option<Spool>,
    /// The saved replay the chunks come from; nothing is recorded then.
    saved: Option<SavedChunks>,
    /// Recording stopped: the spool limit was reached.
    full: bool,
    cache: Option<(u32, Vec<u8>)>,
}

impl Stream {
    /// `spool`: the cache file; `None` keeps memory only.
    pub fn new(limits: Limits, spool: Option<PathBuf>) -> Self {
        let spool = spool.and_then(|path| Some(Spool { file: SpoolFile::create(&path)?, written: 0, own: None }));
        Self {
            limits,
            chunks: VecDeque::new(),
            index: Vec::new(),
            first: 0,
            spool,
            saved: None,
            full: false,
            cache: None,
        }
    }

    /// The recording of a saved replay: every frame readable, none recorded.
    /// `first` is the number of the first one; those before it were gone when
    /// the race was saved.
    pub(super) fn saved(first: u32, index: Vec<Entry>, chunks: SavedChunks) -> Self {
        let mut stream = Self::new(Limits::default(), None);
        stream.chunks = index
            .chunk_by(|a, b| a.chunk == b.chunk)
            .map(|c| Chunk { number: c[0].chunk, data: None, spooled: None, len: c.iter().map(|e| e.len as usize).sum() })
            .collect();
        stream.starts_at(first, index);
        stream.saved = Some(chunks);
        stream
    }

    /// Frames from number `first` on, and no more to come.
    fn starts_at(&mut self, first: u32, index: Vec<Entry>) {
        self.first = first as usize;
        self.index = vec![Entry { tick: 0, chunk: 0, offset: 0, len: 0 }; self.first];
        self.index.extend(index);
        self.full = true;
    }

    /// A recording held in memory alone, without a copy of it.
    pub(super) fn into_export(mut self) -> Option<Export> {
        let index = self.index.split_off(self.first);
        let chunks = self
            .chunks
            .into_iter()
            .map(|c| Some((c.number, Held::Memory(c.data?), c.len)))
            .collect::<Option<_>>()?;
        (!index.is_empty()).then_some(Export { first: self.first as u32, index, chunks, spool: None })
    }

    /// Encodes and appends the next frame.
    pub(super) fn record(&mut self, encoder: &mut Encoder, snapshot: &Snapshot) -> bool {
        let number = self.next();
        let mut bytes = encoder.encode(snapshot, number);
        if self.opens_chunk(bytes.len()) {
            // A chunk starts with a frame that refers to no earlier one, so a
            // memory-only stream stays readable when it drops older chunks.
            *encoder = Encoder::default();
            bytes = encoder.encode(snapshot, number);
        }
        let pushed = self.push(snapshot.tick, &bytes);
        encoder.forget_before(self.frames().start as u32);
        pushed
    }

    /// The readable frames for a saved replay; `None` without any.
    pub fn export(&self) -> Option<Export> {
        let index = self.index.get(self.first..).filter(|i| !i.is_empty())?.to_vec();
        let chunks = self
            .chunks
            .iter()
            .filter(|c| c.number >= index[0].chunk && c.len > 0)
            .map(|c| {
                Some((c.number, match (&c.data, c.spooled) {
                    (Some(data), _) => Held::Memory(data.clone()),
                    (None, Some(at)) => Held::Spooled { at, len: c.len },
                    (None, None) => return None,
                }, c.len))
            })
            .collect::<Option<_>>()?;
        Some(Export { first: self.first as u32, index, chunks, spool: self.spool.as_ref().map(|s| s.file.clone()) })
    }

    pub fn spooling(&self) -> bool {
        self.spool.is_some()
    }

    pub fn full(&self) -> bool {
        self.full
    }

    /// Forget every frame (a new race); the spool file is reused.
    pub fn clear(&mut self) {
        self.chunks.clear();
        self.index.clear();
        self.first = 0;
        self.full = false;
        self.cache = None;
        self.saved = None;
        if let Some(spool) = &mut self.spool {
            spool.written = 0;
            if Arc::strong_count(&spool.file) == 1 {
                let _ = spool.file.file.set_len(0);
            } else if let Some(file) = SpoolFile::create(&spool.file.path) {
                // A save still reads the old race.
                spool.file = file;
            } else {
                self.spool = None;
            }
        }
    }

    /// Keeps frames up to and including `last` and forgets the later ones,
    /// so recording continues after `last` (a Flashback jump-in, the
    /// original's 0x93DDA0 cuts its stream there). `last` must be in memory.
    pub fn truncate(&mut self, last: usize) -> bool {
        if last < self.memory_start() || last >= self.index.len() {
            return false;
        }
        let keep = self.index[last];
        self.index.truncate(last + 1);
        while self.chunks.back().is_some_and(|c| c.number > keep.chunk) {
            self.chunks.pop_back();
        }
        if let Some(chunk) = self.chunks.back_mut()
            && let Some(data) = chunk.data.as_mut()
        {
            data.truncate((keep.offset + keep.len) as usize);
            chunk.len = data.len();
        }
        self.full = false;
        self.cache = None;
        true
    }

    /// Number of the next frame.
    pub fn next(&self) -> u32 {
        self.index.len() as u32
    }

    /// Readable frames, oldest first.
    pub fn frames(&self) -> std::ops::Range<usize> {
        self.first..self.index.len()
    }

    /// The first frame still in memory (the Instant Replay window).
    pub fn memory_start(&self) -> usize {
        self.chunks
            .iter()
            .find(|c| c.data.is_some())
            .map_or(self.index.len(), |c| {
                self.index
                    .partition_point(|e| e.chunk < c.number)
                    .max(self.first)
            })
    }

    pub fn tick(&self, frame: usize) -> u64 {
        self.index[frame].tick
    }

    /// The last readable frame at or before `tick`.
    pub fn at_or_before(&self, tick: u64) -> Option<usize> {
        let n = self.index.partition_point(|e| e.tick <= tick);
        (n > self.first).then_some(n - 1)
    }

    pub fn memory_bytes(&self) -> usize {
        self.chunks
            .iter()
            .filter_map(|c| c.data.as_ref())
            .map(Vec::len)
            .sum()
    }

    pub fn spooled_bytes(&self) -> u64 {
        self.spool.as_ref().map_or(0, |s| s.written)
    }

    /// A frame of `len` bytes would start a new chunk. A memory-only stream
    /// drops whole chunks, so the frame written there must not depend on
    /// earlier ones.
    pub fn opens_chunk(&self, len: usize) -> bool {
        !self.chunks.back().is_some_and(|c| {
            c.data
                .as_ref()
                .is_some_and(|d| d.len() + len <= self.limits.chunk)
        })
    }

    /// Appends a frame; false once recording has stopped. Frames before
    /// [`Self::frames`]`.start` are no longer readable afterwards, so the
    /// encoder must not reference them.
    pub fn push(&mut self, tick: u64, bytes: &[u8]) -> bool {
        if self.full || bytes.len() > self.limits.chunk {
            self.full = true;
            return false;
        }
        if self.opens_chunk(bytes.len()) {
            let number = self.chunks.back().map_or(0, |c| c.number + 1);
            self.chunks.push_back(Chunk {
                number,
                data: Some(Vec::with_capacity(self.limits.chunk.min(1 << 16))),
                spooled: None,
                len: 0,
            });
        }
        let chunk = self.chunks.back_mut().unwrap();
        let data = chunk.data.as_mut().unwrap();
        let offset = data.len() as u32;
        data.extend_from_slice(bytes);
        chunk.len = data.len();
        self.index.push(Entry {
            tick,
            chunk: chunk.number,
            offset,
            len: bytes.len() as u32,
        });
        self.trim();
        true
    }

    /// Moves the oldest sealed chunks out of memory while it is over budget.
    fn trim(&mut self) {
        while self.memory_bytes() > self.limits.memory {
            let last = self.chunks.len() - 1;
            let Some(i) = self.chunks.iter().position(|c| c.data.is_some()) else {
                return;
            };
            if i == last {
                return;
            }
            let chunk = &mut self.chunks[i];
            let data = chunk.data.take().unwrap();
            let written = self.spool.as_mut().and_then(|spool| {
                if spool.written + data.len() as u64 > self.limits.spool {
                    return None;
                }
                let mut file = &spool.file.file;
                file.seek(SeekFrom::Start(spool.written)).ok()?;
                file.write_all(&data).ok()?;
                let at = spool.written;
                spool.written += data.len() as u64;
                Some(at)
            });
            match written {
                Some(at) => chunk.spooled = Some(at),
                None if self.spool.is_some() => {
                    // Spool full or failing: keep what is readable and stop.
                    chunk.data = Some(data);
                    self.full = true;
                    return;
                }
                None => {
                    // Memory only: the oldest frames are gone.
                    let number = chunk.number;
                    self.chunks.remove(i);
                    self.first = self
                        .first
                        .max(self.index.partition_point(|e| e.chunk <= number));
                }
            }
        }
    }

    /// The bytes of frame `frame`; `None` once gone or on a read error.
    pub fn read(&mut self, frame: usize) -> Option<Vec<u8>> {
        if !self.frames().contains(&frame) {
            return None;
        }
        let e = self.index[frame];
        let range = e.offset as usize..(e.offset + e.len) as usize;
        let chunk = self.chunks.iter().find(|c| c.number == e.chunk)?;
        if let Some(data) = &chunk.data {
            return data.get(range).map(<[u8]>::to_vec);
        }
        if self.cache.as_ref().is_none_or(|(n, _)| *n != e.chunk) {
            let buffer = if let Some(saved) = &mut self.saved {
                saved.read(e.chunk, chunk.len)?
            } else {
                let at = chunk.spooled?;
                let mut buffer = vec![0; chunk.len];
                let spool = self.spool.as_ref()?;
                let mut file = spool.own.as_ref().unwrap_or(&spool.file.file);
                file.seek(SeekFrom::Start(at)).ok()?;
                file.read_exact(&mut buffer).ok()?;
                buffer
            };
            self.cache = Some((e.chunk, buffer));
        }
        self.cache.as_ref()?.1.get(range).map(<[u8]>::to_vec)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(n: u64, len: usize) -> Vec<u8> {
        (0..len).map(|i| (n as usize * 31 + i) as u8).collect()
    }

    #[test]
    fn memory_only_keeps_a_bounded_window() {
        let limits = Limits {
            memory: 1000,
            chunk: 300,
            spool: 0,
        };
        let mut s = Stream::new(limits, None);
        for n in 0..100u64 {
            assert!(s.push(n * 2, &bytes(n, 50)));
            assert!(s.memory_bytes() <= 1000 + 300, "{}", s.memory_bytes());
        }
        let frames = s.frames();
        assert!(frames.start > 0 && frames.end == 100);
        assert_eq!(s.memory_start(), frames.start);
        for f in frames.clone() {
            assert_eq!(s.read(f).unwrap(), bytes(f as u64, 50));
        }
        assert!(s.read(frames.start - 1).is_none());
        assert_eq!(s.at_or_before(0), None);
        assert_eq!(s.at_or_before(199), Some(99));
        assert_eq!(s.at_or_before(frames.start as u64 * 2 + 1), Some(frames.start));
    }

    #[test]
    fn a_jump_in_cut_keeps_the_frames_up_to_it_and_records_on() {
        let limits = Limits {
            memory: 1000,
            chunk: 300,
            spool: 0,
        };
        let mut s = Stream::new(limits, None);
        for n in 0..100u64 {
            s.push(n * 2, &bytes(n, 50));
        }
        let start = s.frames().start;
        assert!(!s.truncate(start - 1), "before the memory window");
        assert!(!s.truncate(100));
        assert!(s.truncate(95));
        assert_eq!(s.frames(), start..96);
        assert_eq!(s.at_or_before(1000), Some(95));
        assert_eq!(s.read(95).unwrap(), bytes(95, 50));
        // Recording continues from the cut with new frames.
        for n in 96..100u64 {
            assert!(s.push(n * 2 + 1, &bytes(n + 7, 50)));
        }
        for f in s.frames() {
            let n = f as u64;
            assert_eq!(s.read(f).unwrap(), bytes(if n > 95 { n + 7 } else { n }, 50));
        }
        assert_eq!(s.tick(96), 193);
    }

    #[test]
    fn the_spool_keeps_everything_and_reads_it_back() {
        let dir = std::env::temp_dir().join(format!("grid-replay-test-{}", std::process::id()));
        let path = dir.join("spool.bin");
        let limits = Limits {
            memory: 1000,
            chunk: 300,
            spool: 1 << 20,
        };
        let mut s = Stream::new(limits, Some(path.clone()));
        assert!(s.spooling());
        for n in 0..200u64 {
            assert!(s.push(n, &bytes(n, 70)));
        }
        assert_eq!(s.frames(), 0..200);
        assert!(s.memory_bytes() <= 1000);
        assert!(s.spooled_bytes() > 0);
        assert!(s.memory_start() > 0);
        // Out of order: spooled and in-memory frames alike.
        for f in [0, 150, 3, 199, 77, 78, 1] {
            assert_eq!(s.read(f).unwrap(), bytes(f as u64, 70), "frame {f}");
        }
        s.clear();
        assert_eq!(s.frames(), 0..0);
        assert!(s.push(5, &bytes(5, 70)));
        assert_eq!(s.read(0).unwrap(), bytes(5, 70));
        drop(s);
        assert!(!path.exists());
        let _ = std::fs::remove_dir(dir);
    }

    /// The next race may start, and the last one end, while a save still reads.
    #[test]
    fn an_export_outlives_the_race_it_came_from() {
        let dir = std::env::temp_dir().join(format!("grid-replay-export-{}", std::process::id()));
        let path = dir.join("replay.spool");
        let limits = Limits { memory: 1000, chunk: 300, spool: 1 << 20 };
        let mut s = Stream::new(limits, Some(path.clone()));
        let race = |s: &mut Stream, first: u64| {
            for n in first..first + 100 {
                assert!(s.push(n, &bytes(n, 70)));
            }
        };
        let read = |e: Export| {
            let (index, mut all) = (e.index.clone(), std::collections::HashMap::new());
            e.each(|n, data| {
                all.insert(n, data.to_vec());
                Ok(())
            })
            .unwrap();
            index.iter().map(|e| (e.tick, all[&e.chunk][e.offset as usize..][..e.len as usize].to_vec())).collect::<Vec<_>>()
        };
        let want = |first: u64| (first..first + 100).map(|n| (n, bytes(n, 70))).collect::<Vec<_>>();
        race(&mut s, 0);
        assert!(s.spooled_bytes() > 0);
        let one = s.export().unwrap();
        s.clear();
        race(&mut s, 500);
        let two = s.export().unwrap();
        drop(s);
        let mut next = Stream::new(limits, Some(path.clone()));
        race(&mut next, 900);
        assert_eq!(read(one), want(0));
        assert_eq!(read(two), want(500));
        assert_eq!(read(next.export().unwrap()), want(900));
        next.clear();
        assert!(next.export().is_none());
        drop(next);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0, "every cache file is gone");
        let _ = std::fs::remove_dir(dir);
    }

    #[test]
    fn a_full_spool_stops_recording() {
        let dir = std::env::temp_dir().join(format!("grid-replay-full-{}", std::process::id()));
        let limits = Limits {
            memory: 600,
            chunk: 300,
            spool: 600,
        };
        let mut s = Stream::new(limits, Some(dir.join("spool.bin")));
        let mut stored = 0;
        for n in 0..100u64 {
            if !s.push(n, &bytes(n, 100)) {
                break;
            }
            stored += 1;
        }
        assert!(s.full());
        assert!(stored < 100);
        assert_eq!(s.frames(), 0..stored);
        for f in 0..stored {
            assert_eq!(s.read(f).unwrap(), bytes(f as u64, 100));
        }
        drop(s);
        let _ = std::fs::remove_dir_all(dir);
    }
}
