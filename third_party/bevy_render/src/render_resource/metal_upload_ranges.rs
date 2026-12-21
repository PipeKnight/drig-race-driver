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
                runs[0] = 0..len;
                return &runs[..1];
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
    fn fragmented_changes_fall_back_to_one_complete_upload() {
        let mask = (0..MAX_WRITES).fold(0, |mask, i| mask | (1 << (3 * i)));
        assert_eq!(ranges(256, &[mask]).len(), MAX_WRITES);
        assert_eq!(ranges(256, &[mask | (1 << (3 * MAX_WRITES))]), vec![0..256]);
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
