//! The tuning dial: lit glass with an engraved scale and a red needle. The seek bar of the
//! player, the fullscreen player and the wave on the home page are all drawn with it.

use gpui::{
    App, Bounds, FontWeight, Hsla, PathBuilder, Pixels, Point, SharedString, TextAlign, TextRun,
    Window, fill, font as face, linear_color_stop, linear_gradient, point, px, size,
};

use crate::{
    theme::{dial, font, white},
    util::format,
};

/// Seconds between two marks, and between two numbers, from fine to coarse.
const STEPS: [(u64, u64); 10] = [
    (1, 10),
    (2, 10),
    (2, 20),
    (5, 30),
    (10, 60),
    (15, 60),
    (30, 120),
    (60, 300),
    (120, 600),
    (600, 3_600),
];
const MIN_MARK_GAP: f32 = 6.;
const MIN_NUMBER_GAP: f32 = 58.;

/// The marks of a time scale: seconds between marks and between numbers, for a track of
/// `seconds` drawn over `width`.
fn step(seconds: f32, width: f32) -> (u64, u64) {
    let per_second = width / seconds.max(1.);
    STEPS
        .into_iter()
        .find(|(mark, number)| {
            *mark as f32 * per_second >= MIN_MARK_GAP
                && *number as f32 * per_second >= MIN_NUMBER_GAP
        })
        .unwrap_or(STEPS[STEPS.len() - 1])
}

/// The dark glass behind a scale, with the light catching its top edge.
pub fn paint_glass(bounds: Bounds<Pixels>, corner: Pixels, window: &mut Window) {
    let glow = linear_gradient(
        180.,
        linear_color_stop(dial::glass_top(), 0.),
        linear_color_stop(dial::glass_bottom(), 1.),
    );
    window.paint_quad(fill(bounds, glow).corner_radii(corner));
    let edge = Bounds::new(
        point(bounds.left() + corner, bounds.bottom() - px(1.)),
        size(bounds.size.width - corner * 2., px(1.)),
    );
    window.paint_quad(fill(edge, white(0.1)));
}

/// A line of dial lettering around `at` (its top): centered, or from the left.
pub fn paint_label(
    text: SharedString,
    at: Point<Pixels>,
    centered: bool,
    height: f32,
    weight: FontWeight,
    color: Hsla,
    window: &mut Window,
    cx: &mut App,
) {
    if text.is_empty() {
        return;
    }
    let mut font = face(font::SANS);
    font.weight = weight;
    let run = TextRun {
        len: text.len(),
        font,
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line = window
        .text_system()
        .shape_line(text, px(height), &[run], None);
    let left = if centered {
        at.x - line.width() / 2.
    } else {
        at.x
    };
    if let Err(error) = line.paint(
        point(left, at.y),
        px(height * 1.2),
        TextAlign::Left,
        None,
        window,
        cx,
    ) {
        log::debug!("dial lettering not painted: {error}");
    }
}

/// The needle at `x`, its light on the glass and the pointer at its top.
pub fn paint_needle(x: Pixels, top: Pixels, bottom: Pixels, lit: f32, window: &mut Window) {
    let color = dial::needle();
    let spread = px(26.);
    let height = bottom - top;
    for (left, angle) in [(x - spread, 90.), (x, 270.)] {
        window.paint_quad(fill(
            Bounds::new(point(left, top), size(spread, height)),
            linear_gradient(
                angle,
                linear_color_stop(color.opacity(0.), 0.),
                linear_color_stop(color.opacity(0.22 * lit), 1.),
            ),
        ));
    }
    window.paint_quad(fill(
        Bounds::new(point(x - px(1.), top), size(px(2.), height)),
        color,
    ));
    let mut cap = PathBuilder::fill();
    cap.move_to(point(x - px(5.), top));
    cap.line_to(point(x + px(5.), top));
    cap.line_to(point(x, top + px(6.)));
    cap.close();
    if let Ok(path) = cap.build() {
        window.paint_path(path, color);
    }
}

/// A row of marks that rise like a resonance curve around `peak` (0..1), `gap` apart and standing
/// on the lower edge.
pub fn paint_resonance(
    bounds: Bounds<Pixels>,
    peak: f32,
    gap: Pixels,
    color: Hsla,
    window: &mut Window,
) {
    let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    let count = (width / f32::from(gap)) as usize;
    if count == 0 || height <= 0. {
        return;
    }
    window.paint_layer(|window| {
        for index in 0..=count {
            let share = index as f32 / count as f32;
            let off = (share - peak) / 0.09;
            let raised = 1. / (1. + off * off);
            let rest = if index % 5 == 0 { 0.05 } else { 0.025 };
            let tall = height * (rest + (0.92 - rest) * raised);
            window.paint_quad(fill(
                Bounds::new(
                    point(
                        bounds.left() + px(width * share),
                        bounds.bottom() - px(tall),
                    ),
                    size(px(2.), px(tall)),
                ),
                color.opacity(0.35 + 0.65 * raised),
            ));
        }
    });
}

/// What a time scale shows.
#[derive(Clone, Copy)]
pub struct TimeScale {
    pub duration_ms: u64,
    /// Where the needle is, 0..1.
    pub at: f32,
    /// The pointer is over it or drags it.
    pub active: bool,
    /// How strong the lamp is: 1 while playing.
    pub lit: f32,
}

/// Paints a time scale over `bounds`: marks on the lower edge, numbers above them, the needle.
/// What has been played is bright.
pub fn paint_time_scale(
    bounds: Bounds<Pixels>,
    scale: TimeScale,
    window: &mut Window,
    cx: &mut App,
) {
    let width = f32::from(bounds.size.width);
    if width < 40. {
        return;
    }
    let base = bounds.bottom() - px(6.);
    let needle = bounds.left() + bounds.size.width * scale.at.clamp(0., 1.);
    let mark = dial::mark();
    let (ahead, behind) = if scale.active {
        (0.6, 1.)
    } else {
        (0.42, 0.95)
    };
    let tone = |x: Pixels| mark.opacity(if x <= needle { behind } else { ahead });

    // the line the marks stand on
    for (from, to, alpha) in [
        (bounds.left(), needle, behind),
        (needle, bounds.right(), ahead),
    ] {
        window.paint_quad(fill(
            Bounds::new(point(from, base), size(to - from, px(1.))),
            mark.opacity(alpha),
        ));
    }

    let seconds = scale.duration_ms as f32 / 1_000.;
    if seconds >= 1. {
        let (every, numbered) = step(seconds, width);
        let x_of = |second: u64| bounds.left() + px(width * second as f32 / seconds);
        window.paint_layer(|window| {
            let mut second = 0;
            while second as f32 <= seconds {
                let x = x_of(second);
                let height = if second % numbered == 0 {
                    11.
                } else if numbered / every % 2 == 0 && second % (numbered / 2) == 0 {
                    8.
                } else {
                    5.
                };
                window.paint_quad(fill(
                    Bounds::new(point(x, base - px(height)), size(px(1.), px(height))),
                    tone(x),
                ));
                second += every;
            }
        });
        let mut second = numbered;
        while second as f32 <= seconds {
            let x = x_of(second);
            // a number that would run off the glass is left out
            if bounds.right() - x > px(16.) {
                paint_label(
                    format::duration(second * 1_000).into(),
                    point(x, bounds.top() + px(5.)),
                    true,
                    11.,
                    FontWeight::MEDIUM,
                    tone(x),
                    window,
                    cx,
                );
            }
            second += numbered;
        }
    }
    paint_needle(
        needle,
        bounds.top() + px(3.),
        bounds.bottom() - px(3.),
        0.45 + 0.55 * scale.lit,
        window,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_and_numbers_keep_apart() {
        for seconds in [20., 213., 600., 3_700., 7_200.] {
            for width in [340., 640., 1_050.] {
                let (mark, number) = step(seconds, width);
                assert_eq!(number % mark, 0);
                if (mark, number) != STEPS[STEPS.len() - 1] {
                    let gap = |every: u64| every as f32 * width / seconds;
                    assert!(gap(mark) >= MIN_MARK_GAP && gap(number) >= MIN_NUMBER_GAP);
                }
            }
        }
        // a three and a half minute song in the bottom player
        assert_eq!(step(213., 1_050.), (2, 20));
    }
}
