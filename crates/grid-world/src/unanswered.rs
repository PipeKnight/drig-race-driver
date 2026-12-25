//! Pairs whose contact query has no answer. AUTHORED.
//!
//! The port's queries report numbers they cannot work with (a clipped polygon
//! out of range, a face without an area) as errors. The original has no such
//! errors: a pair it cannot answer has no contact in that step (0x00B45310
//! returns without a feature). Failing the whole step instead took a car out
//! of the race after a second of such steps, so only the pair's contacts are
//! dropped here, and the soak reports the pair ([`take`]).
use crate::{Error, physical_pose::Matrix};
use std::sync::Mutex;

/// The pairs dropped since the last [`take`]: how many, and the first error.
static DROPPED: Mutex<Option<(u64, Error)>> = Mutex::new(None);

/// The answer for a pair of shapes at `poses`; `None` when the query failed.
/// A pose that is not finite stays an error: that body is broken, not the pair.
pub(crate) fn or_none<T>(poses: &[&Matrix], answer: Result<T, Error>) -> Result<Option<T>, Error> {
    match answer {
        Ok(answer) => Ok(Some(answer)),
        Err(error) if poses.iter().all(|m| m.iter().flatten().all(|v| v.is_finite())) => {
            let mut dropped = DROPPED.lock().unwrap_or_else(|e| e.into_inner());
            dropped.get_or_insert((0, error)).0 += 1;
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

/// How many pairs had no answer since the last call, and the first one's error.
pub fn take() -> Option<(u64, Error)> {
    DROPPED.lock().unwrap_or_else(|e| e.into_inner()).take()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_query_drops_the_pair_but_not_a_broken_pose() {
        let pose: Matrix = std::array::from_fn(|i| std::array::from_fn(|j| f32::from(u8::from(i == j))));
        assert_eq!(or_none(&[&pose], Ok(3)), Ok(Some(3)));
        assert_eq!(or_none::<u8>(&[&pose], Err(Error("no answer"))), Ok(None));
        assert!(take().is_some_and(|(n, _)| n >= 1));
        let mut broken = pose;
        broken[3][1] = f32::NAN;
        assert_eq!(or_none::<u8>(&[&pose, &broken], Err(Error("no answer"))), Err(Error("no answer")));
    }
}
