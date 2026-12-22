//! DRIG G491. Merge nearby dirty pages into a bounded number of queue writes.
//! The CPU owns the entire buffer, including the clean gaps between runs.
use core::ops::Range;

pub(super) const MAX_WRITES: usize = 8;

pub(super) fn upload_ranges(
    len: usize,
    page_size: usize,
    dirty_words: impl Iterator<Item = u64>,
    runs: &mut [Range<usize>; MAX_WRITES],
) -> &[Range<usize>] {
    let mut count = 0;
    for (word, mut bits) in dirty_words.enumerate() {
        while bits != 0 {
            let page = word * u64::BITS as usize + bits.trailing_zeros() as usize;
            bits &= bits - 1;
            let start = page * page_size;
            // grow() can mark pages beyond the allocation.
            if start >= len {
                return &runs[..count];
            }
            let end = (start + page_size).min(len);
            // Copy at most one clean page to avoid another staging allocation.
            if count > 0 && start <= runs[count - 1].end + page_size {
                runs[count - 1].end = end;
            } else if count == MAX_WRITES {
                // A new run would exceed the write budget. Bridge the
                // cheapest gap, including the one before this page.
                let last = MAX_WRITES - 1;
                let mut gap = start - runs[last].end;
                let mut join = last;
                for i in 0..last {
                    let distance = runs[i + 1].start - runs[i].end;
                    if distance < gap {
                        gap = distance;
                        join = i;
                    }
                }
                if join == last {
                    runs[last].end = end;
                } else {
                    runs[join].end = runs[join + 1].end;
                    runs[join + 1..].rotate_left(1);
                    runs[last] = start..end;
                }
            } else {
                runs[count] = start..end;
                count += 1;
            }
        }
    }
    &runs[..count]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ranges(len: usize, words: &[u64]) -> Vec<Range<usize>> {
        let mut runs = [const { 0..0 }; MAX_WRITES];
        upload_ranges(len, 4, words.iter().copied(), &mut runs).to_vec()
    }

    #[test]
    fn clips_growth_and_crosses_dirty_words() {
        assert!(ranges(0, &[u64::MAX]).is_empty());
        assert!(ranges(256, &[0, u64::MAX]).is_empty());
        assert_eq!(ranges(267, &[1 << 63, u64::MAX]), vec![252..267]);
        assert_eq!(ranges(36, &[0b10001011]), vec![0..16, 28..32]);
    }

    #[test]
    fn fragmentation_bridges_the_cheapest_gap_including_the_last() {
        let mask = |pages: &[usize]| pages.iter().fold(0u64, |bits, &page| bits | (1 << page));
        for near in [0, 3, 7] {
            let mut pages = [0, 5, 10, 15, 20, 25, 30, 35, 40];
            pages[near + 1] = pages[near] + 3;
            let runs = ranges(205, &[mask(&pages)]);
            assert_eq!(runs.len(), MAX_WRITES);
            assert_eq!(runs[near], pages[near] * 4..(pages[near + 1] + 1) * 4);
            assert_eq!(runs.iter().map(|r| r.len()).sum::<usize>(), 44);
        }
    }

    #[test]
    fn fragmented_updates_keep_the_largest_seven_gaps() {
        // Use an independent sorted gap calculation as a reference.
        for seed in 1..=128u64 {
            let mut state = seed;
            let mut next = || {
                state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
                state
            };
            let words = [next() & next(), next() & next(), next() & next()];
            let len = 4 * 157 + 1;
            let pages = (0..158)
                .filter(|&p| words[p / 64] >> (p % 64) & 1 != 0)
                .collect::<Vec<_>>();
            if pages.is_empty() {
                continue;
            }
            let mut gaps = pages
                .windows(2)
                .map(|pair| pair[1] - pair[0] - 1)
                .filter(|&gap| gap > 1)
                .collect::<Vec<_>>();
            gaps.sort_unstable_by(|a, b| b.cmp(a));
            let saved = gaps.iter().take(MAX_WRITES - 1).sum::<usize>() * 4;
            let span = len.min((*pages.last().unwrap() + 1) * 4) - pages[0] * 4;
            let runs = ranges(len, &words);
            assert!(runs.len() <= MAX_WRITES);
            assert!(runs.windows(2).all(|p| p[0].end < p[1].start));
            assert_eq!(runs.iter().map(|r| r.len()).sum::<usize>(), span - saved);
            for p in pages {
                let end = len.min((p + 1) * 4);
                assert!(runs.iter().any(|r| r.start <= p * 4 && r.end >= end));
            }
        }
    }

    #[test]
    fn every_dirty_element_reaches_the_device() {
        for mask in 0..=u16::MAX {
            let runs = ranges(61, &[mask.into()]);
            assert!(runs.windows(2).all(|pair| pair[0].end < pair[1].start));
            assert!(runs.iter().all(|r| r.start < r.end && r.end <= 61));
            for i in 0..61 {
                if mask & (1 << (i / 4)) != 0 {
                    assert!(runs.iter().any(|r| r.contains(&i)));
                }
            }
        }
    }
}
