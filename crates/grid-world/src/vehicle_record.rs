//! A car's vehicle record (0x21000 bytes) that knows whether its large, mostly
//! unchanged part is still the same as in another copy.
//!
//! Every tick works on a copy of each car's record. An ordinary tick writes
//! some 6 of its 132 KB, all in two places: the car itself (up to 0x2600) and
//! the damage and handling state (0xC700..0xD300). What lies between is the
//! deformation lattice, which only an impact changes; what follows are the
//! settings and tables. [`Record::refill`] leaves these two parts out when
//! both copies carry the same mark for them.
//!
//! Any mutable access to the record as a whole takes the mark away. Only
//! [`Record::front_mut`], which cannot reach those parts, and
//! [`Record::tick_mut`], whose callers do not write there, leave it.
//! `GRID_RECORD_AUDIT=1` compares every refilled record with its source.
use std::ops::{Deref, DerefMut, Range};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// The words of the car itself, which every tick writes.
const FRONT: Range<usize> = 0..0x2600 / 4;
/// The damage, synchronization and handling words, which every tick writes.
const STATE: Range<usize> = 0xc700 / 4..0xd300 / 4;

/// The `u32` words of a vehicle record; reads as a slice.
#[derive(Clone, Default)]
pub struct Record {
    words: Vec<u32>,
    /// The mark of the words outside [`FRONT`] and [`STATE`]: two records with
    /// the same one hold the same words there. 0 says nothing.
    rest: u64,
}

impl Record {
    /// The words up to 0x2600.
    pub fn front_mut(&mut self) -> &mut [u32] {
        let end = FRONT.end.min(self.words.len());
        &mut self.words[..end]
    }

    /// All words, for a caller that writes only below 0x2600 and in
    /// 0xC700..0xD300.
    pub fn tick_mut(&mut self) -> &mut [u32] {
        &mut self.words
    }

    /// Takes `words` for its own; keeps the mark if the rest is the same.
    pub fn replace(&mut self, words: Vec<u32>) {
        let same = |part: Range<usize>| self.words.get(part.clone()) == words.get(part);
        if self.words.len() != words.len()
            || !same(FRONT.end..STATE.start)
            || !same(STATE.end..words.len())
        {
            self.rest = 0;
        }
        self.words = words;
    }

    /// Marks the rest as it is now, if it has no mark: later copies of this
    /// record can be told from others.
    pub fn seal(&mut self) {
        static LAST: AtomicU64 = AtomicU64::new(0);
        if self.rest == 0 {
            self.rest = LAST.fetch_add(1, Relaxed) + 1;
        }
    }

    /// Whether both records are known to hold the same rest, the deformation
    /// lattice (0x4880..0xC580) among it.
    pub fn same_rest(&self, other: &Self) -> bool {
        self.rest != 0 && self.rest == other.rest
    }

    /// `*self = other.clone()` into the memory `self` already has, without the
    /// rest if it is the same.
    pub fn refill(&mut self, other: &Self) {
        if self.same_rest(other) && self.words.len() == other.words.len() && STATE.end <= self.words.len() {
            for part in [FRONT, STATE] {
                self.words[part.clone()].copy_from_slice(&other.words[part]);
            }
            if audit() {
                assert!(self.words == other.words, "a tick wrote outside its part of the vehicle record");
            }
        } else {
            self.words.clone_from(&other.words);
            self.rest = other.rest;
        }
    }
}

fn audit() -> bool {
    static AUDIT: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(|| std::env::var_os("GRID_RECORD_AUDIT").is_some_and(|v| v == "1"));
    *AUDIT
}

impl Deref for Record {
    type Target = [u32];
    fn deref(&self) -> &[u32] {
        &self.words
    }
}

impl DerefMut for Record {
    fn deref_mut(&mut self) -> &mut [u32] {
        self.rest = 0;
        &mut self.words
    }
}

impl From<Vec<u32>> for Record {
    fn from(words: Vec<u32>) -> Self {
        Self { words, rest: 0 }
    }
}

impl FromIterator<u32> for Record {
    fn from_iter<I: IntoIterator<Item = u32>>(words: I) -> Self {
        Vec::from_iter(words).into()
    }
}

impl From<Record> for Vec<u32> {
    fn from(record: Record) -> Self {
        record.words
    }
}

impl<'a> IntoIterator for &'a Record {
    type Item = &'a u32;
    type IntoIter = std::slice::Iter<'a, u32>;
    fn into_iter(self) -> Self::IntoIter {
        self.words.iter()
    }
}

/// By the words alone.
impl PartialEq for Record {
    fn eq(&self, other: &Self) -> bool {
        self.words == other.words
    }
}

impl PartialEq<Vec<u32>> for Record {
    fn eq(&self, other: &Vec<u32>) -> bool {
        self.words == *other
    }
}

impl PartialEq<Record> for Vec<u32> {
    fn eq(&self, other: &Record) -> bool {
        *self == other.words
    }
}

impl std::fmt::Debug for Record {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.words.fmt(f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record() -> Record {
        let mut record = Record::from((0..0x21000 / 4).collect::<Vec<u32>>());
        record.seal();
        record
    }

    #[test]
    fn a_refilled_record_equals_its_source_after_any_write() {
        let mut live = record();
        let mut spare = live.clone();
        // Words of a tick: only they are copied, and the mark stays.
        live.front_mut()[0x25fc / 4] = 1;
        live.tick_mut()[0xc700 / 4] = 2;
        live.tick_mut()[0xd2fc / 4] = 3;
        assert!(live.same_rest(&spare));
        spare.refill(&live);
        assert_eq!(spare, live);
        // Any other write, before or after a seal.
        for (at, sealed) in [(0x2600, true), (0xc6fc, false), (0xd300, true), (0x20ffc, false)] {
            live[at / 4] = 77 + at as u32;
            if sealed {
                live.seal();
            }
            assert!(!live.same_rest(&spare));
            spare.refill(&live);
            assert_eq!(spare, live);
        }
        // Both changed apart from each other.
        live[0x5000 / 4] = 1;
        spare[0x5000 / 4] = 2;
        assert!(!live.same_rest(&spare));
        spare.refill(&live);
        assert_eq!(spare, live);
    }

    #[test]
    fn a_replacement_keeps_the_mark_only_for_the_same_rest() {
        let first = record();
        let mut words = first.to_vec();
        words[0xc740 / 4] = 5;
        let mut next = first.clone();
        next.replace(words.clone());
        assert!(next.same_rest(&first) && next == words);
        for at in [0x4880, 0x20ffc] {
            let mut words = words.clone();
            words[at / 4] = 6;
            let mut next = first.clone();
            next.replace(words.clone());
            assert!(!next.same_rest(&first) && next == words);
        }
    }
}
