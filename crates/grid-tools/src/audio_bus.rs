//! A shared audio bus summed on the audio thread (FIDELITY_BACKLOG row 142): every voice adds
//! its frames, one reader takes them. It carries the reverb send (one channel, `reverb.rs`)
//! and the developer recording tap (the output's channels, GRID_AUDIO_RECORD).
//!
//! All sources of one output are pulled by the same mixer once per output frame, so a
//! writer's frame cursor, set from the reader's position when it first writes, stays in step
//! with the reader; the reader runs [`LATENCY`] frames behind. A writer whose cursor left the
//! window (it was paused, or the reader restarted) is set again; nothing is written while no
//! reader runs, so a reader never starts on a backlog.
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
};

/// Frames the ring holds.
pub const BUS_FRAMES: u64 = 8192;
/// Reader delay in frames (21 ms at 48 kHz) [I: room for the mixer's source order and the
/// resampler's look-ahead].
pub const LATENCY: u64 = 1024;

#[derive(Debug)]
pub struct Bus {
    channels: usize,
    slots: Box<[AtomicU32]>,
    /// Frames the reader has taken.
    read: AtomicU64,
    reading: AtomicBool,
}

/// A writer's position on a [`Bus`].
#[derive(Clone, Copy, Debug, Default)]
pub struct Cursor(Option<u64>);

impl Bus {
    pub fn new(channels: usize) -> Self {
        let channels = channels.max(1);
        Self {
            channels,
            slots: (0..BUS_FRAMES as usize * channels).map(|_| AtomicU32::new(0)).collect(),
            read: AtomicU64::new(0),
            reading: AtomicBool::new(false),
        }
    }
    pub fn shared(channels: usize) -> Arc<Self> {
        Arc::new(Self::new(channels))
    }
    pub fn channels(&self) -> usize {
        self.channels
    }
    /// Adds one frame at the writer's cursor and advances it. A shorter frame fills the first
    /// channels (a stereo voice on a 5.1 bus plays from the front pair, as the mixer plays it).
    pub fn add(&self, cursor: &mut Cursor, frame: &[f32]) {
        if !self.reading.load(Ordering::Relaxed) {
            cursor.0 = None;
            return;
        }
        let read = self.read.load(Ordering::Relaxed);
        let at = match cursor.0 {
            Some(at) if at >= read && at < read + BUS_FRAMES / 2 => at,
            _ => read + LATENCY,
        };
        cursor.0 = Some(at + 1);
        let base = (at % BUS_FRAMES) as usize * self.channels;
        for (slot, &value) in self.slots[base..base + self.channels].iter().zip(frame) {
            // Silence (a tail under −200 dBFS) is not written: the readers see exact 0.
            if value.abs() > crate::audio_mix::SILENCE && value.is_finite() {
                let _ = slot.try_update(Ordering::Relaxed, Ordering::Relaxed, |bits| {
                    Some((f32::from_bits(bits) + value).to_bits())
                });
            }
        }
    }
    /// The reader's next frame into `out` (its first `channels` values), cleared once read.
    pub fn take(&self, out: &mut [f32]) {
        self.reading.store(true, Ordering::Relaxed);
        let at = self.read.fetch_add(1, Ordering::Relaxed);
        let base = (at % BUS_FRAMES) as usize * self.channels;
        for (slot, value) in self.slots[base..base + self.channels].iter().zip(out.iter_mut()) {
            *value = f32::from_bits(slot.swap(0, Ordering::Relaxed));
        }
    }
    /// Whether a reader takes the bus (writers' frames reach it).
    pub fn reading(&self) -> bool {
        self.reading.load(Ordering::Relaxed)
    }
    /// Frames the reader has taken (a recording's length so far).
    pub fn position(&self) -> u64 {
        self.read.load(Ordering::Relaxed)
    }
    /// The reader stopped: writers pause until it reads again.
    pub fn stop(&self) {
        self.reading.store(false, Ordering::Relaxed);
        for slot in self.slots.iter() {
            slot.store(0, Ordering::Relaxed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn next(bus: &Bus) -> Vec<f32> {
        let mut out = vec![0.; bus.channels()];
        bus.take(&mut out);
        out
    }

    #[test]
    fn silence_is_not_written() {
        let bus = Bus::new(1);
        let mut a = Cursor::default();
        next(&bus);
        for v in [1e-40, 1e-12, 0.5] {
            bus.add(&mut a, &[v]);
        }
        let read: Vec<f32> = (0..LATENCY + 8).map(|_| next(&bus)[0]).filter(|&v| v != 0.).collect();
        assert_eq!(read, [0.5]);
    }

    #[test]
    fn writers_line_up_with_the_reader() {
        let bus = Bus::new(1);
        let (mut a, mut b) = (Cursor::default(), Cursor::default());
        // Nothing is kept before a reader runs.
        bus.add(&mut a, &[9.]);
        assert_eq!(next(&bus), [0.]);
        bus.add(&mut a, &[0.5]);
        bus.add(&mut b, &[0.25]);
        for _ in 0..LATENCY {
            assert_eq!(next(&bus), [0.]);
        }
        assert_eq!(next(&bus), [0.75]);
        assert_eq!(next(&bus), [0.]);
    }

    #[test]
    fn a_stalled_writer_is_set_again_and_short_frames_fill_the_front() {
        let bus = Bus::new(6);
        let mut a = Cursor::default();
        next(&bus);
        bus.add(&mut a, &[1., 2.]);
        for _ in 0..BUS_FRAMES {
            next(&bus);
        }
        // Its cursor is now behind the reader: the next frame lands LATENCY ahead again.
        bus.add(&mut a, &[3., 4.]);
        for _ in 0..LATENCY {
            assert_eq!(next(&bus), [0.; 6]);
        }
        assert_eq!(next(&bus), [3., 4., 0., 0., 0., 0.]);
        bus.stop();
        bus.add(&mut a, &[5.]);
        assert_eq!(next(&bus), [0.; 6]);
    }
}
