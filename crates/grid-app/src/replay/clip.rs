//! A part of a race replay as a small replay file of its own (docs/REPLAY.md
//! "Clips"; owner queue Q50): the marks set while the replay plays, and the
//! cut. An extra like the saved replays; the original has nothing of it.
//!
//! The frames of the part are decoded and encoded again, because a frame
//! refers to earlier ones. They hold states, so nothing is lost. The file
//! begins some seconds before the mark ([`LEAD`]): the replay's smoke, skid
//! marks and camera are computed from the frames before the first picture.
use super::{
    file,
    frame::{Decoder, Encoder},
    stream::{Export, Limits, Stream},
};
use std::{ops::Range, path::PathBuf};

/// The shortest part, seconds.
pub const SHORTEST: f64 = 0.5;
/// Recorded ticks kept before the first picture: at least 10 s, and back to
/// where the replay camera was chosen up to 30 s.
pub const LEAD: (u64, u64) = (625, 1875);

/// Start and end of the part, simulation seconds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Marks {
    pub start: Option<f64>,
    pub end: Option<f64>,
}

impl Marks {
    /// A mark that leaves no part with the other one replaces it.
    pub fn set_start(&mut self, time: f64) {
        self.start = Some(time);
        self.end = self.end.filter(|end| end - time >= SHORTEST);
    }

    pub fn set_end(&mut self, time: f64) {
        self.end = Some(time);
        self.start = self.start.filter(|start| time - start >= SHORTEST);
    }

    pub fn any(&self) -> bool {
        self.start.is_some() || self.end.is_some()
    }

    /// The part inside the replay's window; a missing mark is the window's
    /// end on that side.
    pub fn range(&self, (first, last): (f64, f64)) -> (f64, f64) {
        (self.start.unwrap_or(first).max(first), self.end.unwrap_or(last).min(last))
    }

    /// The part when there is one long enough to save.
    pub fn part(&self, window: (f64, f64)) -> Option<(f64, f64)> {
        let (start, end) = self.range(window);
        (self.any() && end - start >= SHORTEST).then_some((start, end))
    }
}

/// Which frames of the replay a file of the part holds.
pub struct Part {
    pub frames: Range<usize>,
    /// First and last tick shown.
    pub ticks: (u64, u64),
}

/// The frames for the part `(start, end)` in ticks. `camera` is the tick at
/// which the replay camera of `start` was chosen.
pub fn part(stream: &Stream, (start, end): (u64, u64), camera: impl Fn(u64) -> Option<u64>) -> Option<Part> {
    let all = stream.frames();
    let first = stream.at_or_before(start).or((!all.is_empty()).then_some(all.start))?;
    let mut last = stream.at_or_before(end)?;
    if stream.tick(last) < end && last + 1 < all.end {
        last += 1;
    }
    if last <= first {
        return None;
    }
    let ticks = (stream.tick(first), stream.tick(last));
    let lead = camera(ticks.0).map_or(LEAD.0, |chosen| ticks.0.saturating_sub(chosen)).clamp(LEAD.0, LEAD.1);
    let from = stream.at_or_before(ticks.0.saturating_sub(lead)).unwrap_or(all.start);
    Some(Part { frames: from..last + 1, ticks })
}

/// Where the frames are read when the file is written.
pub enum Source {
    /// The race that just ended.
    Race(Export),
    /// A saved race or clip.
    File(PathBuf),
}

/// `frames` as a recording of their own.
pub fn cut(source: Source, frames: Range<usize>) -> Result<Export, file::Error> {
    let mut from = match source {
        Source::Race(race) => race.open()?,
        Source::File(path) => file::open(&path)?.stream,
    };
    let limits = Limits { memory: usize::MAX, spool: 0, ..Limits::default() };
    let (mut part, mut encoder, mut decoder) = (Stream::new(limits, None), Encoder::default(), Decoder::default());
    for n in frames {
        let frame = decoder.snapshot(n, |k| from.read(k)).ok_or(file::Error::Damaged("frame"))?;
        part.record(&mut encoder, &frame);
    }
    part.into_export().ok_or(file::Error::Damaged("frame"))
}

#[cfg(test)]
mod tests {
    use super::{
        super::{file::tests::{all, folder, meta, race, side}, frame::Snapshot},
        *,
    };

    #[test]
    fn a_later_mark_replaces_one_that_leaves_no_part() {
        let window = (10., 70.);
        let mut m = Marks::default();
        assert_eq!((m.any(), m.part(window)), (false, None));
        m.set_start(20.);
        assert_eq!(m.part(window), Some((20., 70.)));
        m.set_end(30.);
        assert_eq!(m.part(window), Some((20., 30.)));
        // Behind the end: a new part begins there.
        m.set_start(40.);
        assert_eq!((m.end, m.part(window)), (None, Some((40., 70.))));
        m.set_end(25.);
        assert_eq!((m.start, m.part(window)), (None, Some((10., 25.))));
        // Too near the window's end: marked, and nothing to save.
        m = Marks::default();
        m.set_start(69.8);
        assert_eq!((m.any(), m.part(window)), (true, None));
    }

    #[test]
    fn a_part_begins_with_its_camera_and_ends_with_the_mark() {
        // Two ticks a frame.
        let stream = race(3000, None, 1 << 30);
        let ticks = |p: &Part| (stream.tick(p.frames.start), stream.tick(p.frames.end - 1));
        for (camera, first) in [(None, 3375), (Some(3999), 3375), (Some(3000), 3000), (Some(0), 2125)] {
            let p = part(&stream, (4000, 4401), |_| camera).unwrap();
            assert_eq!(p.ticks, (4000, 4402));
            // The frame at or before that tick.
            assert_eq!(ticks(&p), (first & !1, 4402), "{camera:?}");
        }
        let p = part(&stream, (100, 9000), |_| None).unwrap();
        assert_eq!((p.ticks, ticks(&p)), ((100, 5998), (0, 5998)));
        assert!(part(&stream, (100, 100), |_| None).is_none());
        assert!(part(&Stream::new(Limits::default(), None), (0, 9), |_| None).is_none());
    }

    #[test]
    fn a_clip_holds_the_same_frames_and_can_be_cut_again() {
        let dir = folder("clip");
        // From the cache file and memory, as after a long race.
        let mut live = race(300, Some(dir.join("replay.spool")), 40_000);
        assert!(live.spooled_bytes() > 0);
        let want: Vec<Snapshot> = all(&mut live);
        let path = dir.join("clip.drigreplay");
        let export = cut(Source::Race(live.export().unwrap()), 37..211).unwrap();
        let bytes = export.bytes();
        file::write(&path, &file::Meta { clip: true, ticks: (120, 420), bytes, ..meta(&live) }, &side(), export).unwrap();
        // The race goes on being played while the file is written.
        assert_eq!(all(&mut live), want);
        let mut clip = file::open(&path).unwrap();
        assert!(clip.meta.clip);
        assert_eq!((clip.path.as_path(), clip.meta.ticks), (path.as_path(), (120, 420)));
        assert_eq!(clip.stream.frames(), 0..174);
        assert_eq!(all(&mut clip.stream), want[37..211]);

        let again = cut(Source::File(path.clone()), 80..100).unwrap();
        assert_eq!(all(&mut again.open().unwrap()), want[117..137]);

        // A source that cannot be read makes no file.
        let good = std::fs::read(&path).unwrap();
        std::fs::write(&path, &good[..good.len() / 2]).unwrap();
        assert!(matches!(cut(Source::File(path), 0..20), Err(file::Error::Damaged(_))));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
