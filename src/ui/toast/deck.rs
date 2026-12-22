//! Lifetime bookkeeping of the toast deck.

use std::time::{Duration, Instant};

use gpui::SharedString;

const MAX_BATCH_SIZE: usize = 6;
const MIN_DELAY: Duration = Duration::from_millis(50);

/// Over the limit the oldest timed toasts go; the ones that stay until closed are never dropped.
pub(super) fn trim<T>(toasts: &mut Vec<T>, timed: impl Fn(&T) -> bool) {
    let mut ix = toasts.len();
    while ix > 0 && toasts.len() > MAX_BATCH_SIZE {
        ix -= 1;
        if timed(&toasts[ix]) {
            toasts.remove(ix);
        }
    }
}

/// What a running timer depends on; it restarts only when this changes.
#[derive(Clone, PartialEq, Debug)]
pub(super) struct TimerKey {
    top: SharedString,
    bottom: SharedString,
    revision: u64,
    timed: usize,
}

pub(super) struct Plan {
    pub(super) expiring: SharedString,
    pub(super) delay: Duration,
    pub(super) key: TimerKey,
}

/// The deck shares the newest toast's lifetime between all timed ones, and stops under the pointer.
#[derive(Default)]
pub(super) struct Clock {
    top: Option<SharedString>,
    target: Option<Instant>,
    remaining: Option<Duration>,
    hovered: bool,
}

impl Clock {
    /// `toasts` is newest first as `(id, lifetime if it runs out, revision)`.
    pub(super) fn plan(
        &mut self,
        toasts: &[(SharedString, Option<Duration>, u64)],
        hovered: bool,
        now: Instant,
    ) -> Option<Plan> {
        let top = toasts.first();
        if self.top.as_ref() != top.map(|t| &t.0) {
            self.top = top.map(|t| t.0.clone());
            match top {
                Some((_, Some(lifetime), _)) => {
                    self.target = Some(now + *lifetime);
                    self.remaining = None;
                }
                Some(_) => {}
                None => {
                    self.target = None;
                    self.remaining = None;
                }
            }
        }
        if self.hovered != hovered {
            self.hovered = hovered;
            if hovered {
                self.remaining = self.target.map(|t| t.saturating_duration_since(now));
            } else if let Some(remaining) = self.remaining.take() {
                self.target = Some(now + remaining);
            }
        }
        if hovered {
            return None;
        }

        let mut timed = toasts.iter().rev().filter(|t| t.1.is_some());
        let (bottom, lifetime, revision) = timed.next()?;
        let count = 1 + timed.count();
        let delay = match self.target {
            Some(target) => {
                let total = target.saturating_duration_since(now).max(MIN_DELAY);
                (total / count as u32).max(MIN_DELAY)
            }
            None => (*lifetime)?,
        };
        Some(Plan {
            expiring: bottom.clone(),
            delay,
            key: TimerKey {
                top: self.top.clone()?,
                bottom: bottom.clone(),
                revision: *revision,
                timed: count,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, secs: Option<u64>) -> (SharedString, Option<Duration>, u64) {
        (id.to_string().into(), secs.map(Duration::from_secs), 0)
    }

    #[test]
    fn oldest_timed_goes_first_in_a_share_of_the_top_lifetime() {
        let mut clock = Clock::default();
        let now = Instant::now();
        let deck = [
            entry("new", Some(3)),
            entry("keep", None),
            entry("old", Some(3)),
        ];
        let plan = clock.plan(&deck, false, now).expect("a timed toast");
        assert_eq!(plan.expiring, "old");
        assert_eq!(plan.delay, Duration::from_millis(1500));
    }

    #[test]
    fn hover_pauses_the_remaining_time() {
        let mut clock = Clock::default();
        let now = Instant::now();
        let deck = [entry("a", Some(3))];
        clock.plan(&deck, false, now);
        assert!(
            clock
                .plan(&deck, true, now + Duration::from_secs(1))
                .is_none()
        );
        let plan = clock
            .plan(&deck, false, now + Duration::from_secs(60))
            .expect("resumed");
        assert_eq!(plan.delay, Duration::from_secs(2));
    }

    #[test]
    fn trim_keeps_persistent_toasts() {
        let mut deck: Vec<(u32, bool)> = (0..9).map(|ix| (ix, ix != 8)).collect();
        trim(&mut deck, |t| t.1);
        assert_eq!(
            deck.iter().map(|t| t.0).collect::<Vec<_>>(),
            [0, 1, 2, 3, 4, 8]
        );
    }
}
