//! How far two lengths are apart (`shared/media/matching/duration.ts`).

pub const DISQUALIFY_DELTA_MS: u64 = 15_000;

/// `None` when either length is unknown (0).
pub fn duration_delta(left: u64, right: u64) -> Option<u64> {
    (left > 0 && right > 0).then(|| left.abs_diff(right))
}

pub fn duration_score(delta: Option<u64>) -> i32 {
    match delta {
        None => 10,
        Some(..=3_000) => 30,
        Some(..=5_000) => 22,
        Some(..=8_000) => 12,
        Some(..=12_000) => 2,
        Some(..=DISQUALIFY_DELTA_MS) => -20,
        Some(_) => -100,
    }
}
