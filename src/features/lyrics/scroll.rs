//! Port of `canvas/{wrapRuns,scrollPlan,scrollFollow,scrollMotion}.ts`: where rows go and how the
//! view moves to them. Times are milliseconds of the frame clock or of the track, as named.

use super::model::Line;
use crate::util::ease::cubic_bezier;

const SCROLL_TIME_OFFSET_MS: i64 = 500;
const TARGET_RATIO: f32 = 0.37;
const EARLY_SCROLL_CONSIDER_MS: i64 = 540;
const ENDING_THRESHOLD_MS: i64 = 500;
const TIME_JUMP_MS: i64 = 500;
const BASE_DURATION_MS: f32 = 750.;
const MAX_DURATION_MS: f32 = 1900.;
const WHEEL_SMOOTHING_MS: f32 = 70.;
const MIN_GLIDE_PX: f32 = 2.;

/// A word to place: its advance, and whether a row may end after it (it is a space).
#[derive(Clone, Copy, Debug)]
pub struct Run {
    pub width: f32,
    pub space: bool,
}

/// `(row, x)` of every run, breaking before a word that does not fit.
pub fn wrap(runs: &[Run], max_width: f32) -> Vec<(usize, f32)> {
    let mut placed = Vec::with_capacity(runs.len());
    let (mut row, mut x) = (0, 0.);
    for run in runs {
        if !run.space && x > 0. && x + run.width > max_width {
            row += 1;
            x = 0.;
        }
        placed.push((row, x));
        // spaces at the start of a row are dropped
        if !run.space || x > 0. {
            x += run.width;
        }
    }
    placed
}

/// The vertical span of a laid out line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span {
    pub top: f32,
    pub height: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub active: Vec<usize>,
    pub scroll_top: f32,
    pub anchor: usize,
    pub overflows: bool,
}

fn active_lines(lines: &[Line], time: i64) -> Vec<usize> {
    let mut active: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| {
            time >= line.start_ms - EARLY_SCROLL_CONSIDER_MS
                && (time < line.next_start_ms || time < line.end_ms)
        })
        .map(|(index, _)| index)
        .collect();
    if active.is_empty() && !lines.is_empty() {
        active.push(0);
    }
    active
}

/// The scroll position that shows the sung lines at 37% of the height (`scrollTarget`).
pub fn scroll_target(lines: &[Line], spans: &[Span], time: i64, viewport: f32) -> Option<Target> {
    if lines.is_empty() || lines.len() != spans.len() {
        return None;
    }
    let active = active_lines(lines, time);
    let sung: Vec<usize> = active
        .iter()
        .enumerate()
        .filter(|(position, index)| {
            time < lines[**index].end_ms - ENDING_THRESHOLD_MS || *position == active.len() - 1
        })
        .map(|(_, index)| *index)
        .collect();
    let running = sung
        .iter()
        .rev()
        .find(|&&i| lines[i].start_ms <= time && time < lines[i].end_ms);
    let started = sung.iter().rev().find(|&&i| lines[i].start_ms <= time);
    let (&first, &last) = (sung.first()?, sung.last()?);
    let anchor = *running.or(started).unwrap_or(&first);
    let bottom = |i: usize| spans[i].top + spans[i].height;
    let centre = sung
        .iter()
        .map(|&i| spans[i].top + spans[i].height / 2.)
        .sum::<f32>()
        / sung.len() as f32;
    let scroll_top = (centre - viewport * TARGET_RATIO)
        .max(bottom(last) - viewport)
        .min(spans[last].top)
        .min(spans[first].top)
        .max(bottom(anchor) - viewport)
        .min(spans[anchor].top);
    Some(Target {
        active,
        scroll_top,
        anchor,
        overflows: bottom(last) - spans[first].top > viewport,
    })
}

/// The furthest the view scrolls: the last line can reach the reading position.
pub fn max_scroll(spans: &[Span], viewport: f32) -> f32 {
    let Some(last) = spans.last() else {
        return 0.;
    };
    let content = last.top + last.height;
    let tail = 1. - TARGET_RATIO;
    let bottom = (last.top + last.height / 2. + viewport * tail - content)
        .max(viewport - content)
        .max(viewport * tail - last.height / 2.)
        .max(0.);
    (content + bottom.ceil() - viewport).max(0.)
}

/// Decides when the view has to move (`ScrollFollower`).
#[derive(Default)]
pub struct Follower {
    committed: Vec<usize>,
    pinned: Option<usize>,
    last_time: Option<i64>,
}

impl Follower {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// `(scroll_top, anchor)` when a new line came in, one ended, or the time jumped.
    pub fn decide(
        &mut self,
        lines: &[Line],
        spans: &[Span],
        time_ms: i64,
        viewport: f32,
    ) -> Option<(f32, usize)> {
        let time = time_ms + SCROLL_TIME_OFFSET_MS;
        let forced = self.last_time.is_none();
        let jumped = self
            .last_time
            .is_some_and(|last| (time_ms - last).abs() > TIME_JUMP_MS);
        let target = scroll_target(lines, spans, time, viewport)?;
        self.last_time = Some(time_ms);
        let entered = target
            .active
            .iter()
            .any(|&i| !self.committed.contains(&i) && time >= lines[i].start_ms);
        let ended = self.pinned.is_some_and(|pinned| {
            pinned != target.anchor
                && (!target.active.contains(&pinned) || time >= lines[pinned].end_ms)
        });
        if !forced && !jumped && !entered && !ended {
            return None;
        }
        self.pinned = target.overflows.then_some(target.anchor);
        let anchor = target.active.last().copied().unwrap_or(0);
        self.committed = target.active;
        Some((target.scroll_top, anchor))
    }
}

struct Glide {
    delta: f32,
    started: f32,
    anchor: usize,
}

fn glide_duration(relative: i64, delta: f32) -> f32 {
    let distance = relative.unsigned_abs() as f32;
    let above = (relative < 0 && delta >= 0.) || (relative > 0 && delta < 0.);
    if above {
        return BASE_DURATION_MS + distance.min(6.) * 20.;
    }
    BASE_DURATION_MS + (distance + 2.).ln() * 80. + (distance + 1.) * 20.
}

/// The scroll position with its per-line glides and the smoothed wheel (`ScrollMotion`).
#[derive(Default)]
pub struct Motion {
    pub position: f32,
    max: f32,
    glides: Vec<Glide>,
    wheel_target: Option<f32>,
}

impl Motion {
    fn clamp(&self, value: f32) -> f32 {
        value.min(self.max).max(0.)
    }

    pub fn set_max(&mut self, max: f32) {
        self.max = max.max(0.);
        self.position = self.clamp(self.position);
        self.wheel_target = self.wheel_target.map(|target| self.clamp(target));
    }

    pub fn jump_to(&mut self, value: f32) {
        self.position = self.clamp(value);
        self.glides.clear();
        self.wheel_target = None;
    }

    pub fn glide_to(&mut self, value: f32, anchor: usize, now: f32) {
        let target = self.clamp(value);
        self.wheel_target = None;
        let delta = target - self.position;
        self.position = target;
        if delta.abs() > MIN_GLIDE_PX {
            self.glides.push(Glide {
                delta,
                started: now,
                anchor,
            });
        }
    }

    pub fn wheel(&mut self, delta: f32) {
        let from = self.wheel_target.unwrap_or(self.position);
        self.wheel_target = Some(self.clamp(from + delta));
    }

    fn wheel_moving(&self) -> bool {
        self.wheel_target
            .is_some_and(|target| (target - self.position).abs() >= 0.5)
    }

    pub fn step(&mut self, now: f32, elapsed_ms: f32) {
        self.glides
            .retain(|glide| now - glide.started < MAX_DURATION_MS);
        let Some(target) = self.wheel_target else {
            return;
        };
        let remaining = target - self.position;
        if remaining.abs() < 0.5 {
            self.position = target;
        } else {
            self.position += remaining * (1. - (-elapsed_ms / WHEEL_SMOOTHING_MS).exp());
        }
    }

    /// How far line `index` still trails behind the position.
    pub fn offset_for(&self, index: usize, now: f32) -> f32 {
        let easing = cubic_bezier(0.86, 0., 0.2, 1.);
        self.glides
            .iter()
            .map(|glide| {
                let duration = glide_duration(index as i64 - glide.anchor as i64, glide.delta);
                let progress = ((now - glide.started) / duration).clamp(0., 1.);
                glide.delta * (1. - easing(progress))
            })
            .sum()
    }

    pub fn is_moving(&self) -> bool {
        !self.glides.is_empty() || self.wheel_moving()
    }

    pub fn at_top(&self) -> bool {
        self.position <= 4.
    }

    pub fn at_bottom(&self) -> bool {
        self.max - self.position <= 4.
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(count: i64) -> (Vec<Line>, Vec<Span>) {
        let lines = (0..count)
            .map(|i| Line {
                start_ms: i * 2_000,
                end_ms: i * 2_000 + 1_800,
                next_start_ms: if i == count - 1 {
                    i64::MAX
                } else {
                    (i + 1) * 2_000
                },
                instrumental: false,
                tokens: Vec::new(),
            })
            .collect();
        let spans = (0..count)
            .map(|i| Span {
                top: 32. + i as f32 * 100.,
                height: 100.,
            })
            .collect();
        (lines, spans)
    }

    #[test]
    fn words_wrap_and_rows_do_not_start_with_a_space() {
        let word = |width| Run {
            width,
            space: false,
        };
        let space = Run {
            width: 10.,
            space: true,
        };
        let placed = wrap(&[word(60.), space, word(60.), space, word(20.)], 100.);
        assert_eq!(placed, [(0, 0.), (0, 60.), (1, 0.), (1, 60.), (1, 70.)]);
    }

    #[test]
    fn the_sung_line_sits_at_the_reading_position() {
        let (lines, spans) = lines(20);
        let target = scroll_target(&lines, &spans, 20_500, 600.).unwrap();
        assert_eq!(target.anchor, 10);
        assert!((target.scroll_top - (1082. - 222.)).abs() < 0.01);
    }

    #[test]
    fn the_follower_moves_only_on_new_lines_and_jumps() {
        let (lines, spans) = lines(20);
        let mut follower = Follower::default();
        assert!(follower.decide(&lines, &spans, 10_000, 600.).is_some());
        assert!(follower.decide(&lines, &spans, 10_100, 600.).is_none());
        assert!(follower.decide(&lines, &spans, 30_000, 600.).is_some());
    }

    #[test]
    fn a_glide_ends_on_the_target_and_the_wheel_is_clamped() {
        let mut motion = Motion::default();
        motion.set_max(500.);
        motion.glide_to(300., 2, 0.);
        assert_eq!(motion.offset_for(2, 0.), 300.);
        assert!(motion.offset_for(3, 400.) > motion.offset_for(2, 400.));
        motion.step(2_000., 16.);
        assert!(!motion.is_moving());
        motion.wheel(1_000.);
        for frame in 0..100 {
            motion.step(2_000. + frame as f32 * 16., 16.);
        }
        assert_eq!(motion.position, 500.);
        assert!(motion.at_bottom() && !motion.at_top());
    }

    #[test]
    fn scrolling_stops_with_the_last_line_in_view() {
        let (_, spans) = lines(3);
        assert!(max_scroll(&spans, 600.) > 0.);
        assert_eq!(max_scroll(&[], 600.), 0.);
    }
}
