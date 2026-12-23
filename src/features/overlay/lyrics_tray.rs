//! Port of `OverlayLyricsTray.tsx`: the black tray under the card with the line being sung.
//! InnerTube times lines only, so the word sweep of the original has nothing to show.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, FontWeight, IntoElement, ParentElement as _, SharedString,
    Styled as _, TextRun, Window, div, font, linear_color_stop, linear_gradient,
    prelude::FluentBuilder as _, px,
};

use super::{
    pixel_mascot::{self, Pose},
    presence::{LYRICS_TRAY_HEIGHT, WIDTH},
};
use crate::{
    theme::{self, font as fonts},
    util::ease::cubic_bezier,
};

/// The part of the tray tucked under the card.
const TUCK: f32 = 16.;
const CARD_HEIGHT: f32 = 48.;
const PADDING: f32 = 4.;
/// The text's inset from the tray's sides.
const SIDE: f32 = 14.;
const SCROLL_HOLD_MS: i64 = 700;
/// A line with no next one is taken to last this long.
pub const LAST_LINE_MS: i64 = 5_000;
const TEXT_SIZE: f32 = 13.;

/// What the tray shows.
pub struct Tray {
    /// Out, or on its way back under the card.
    pub open: bool,
    /// Counts openings and closings, to restart the slide.
    pub slide: usize,
    /// Counts line changes, to restart the swap.
    pub swap: usize,
    pub line: SharedString,
    pub previous: SharedString,
    pub start_ms: i64,
    pub end_ms: i64,
    pub position_ms: i64,
    pub mascot: Option<Pose>,
}

/// How far a line `overflow` pixels too long has scrolled.
pub fn scroll_offset(overflow: f32, start_ms: i64, end_ms: i64, position_ms: i64) -> f32 {
    let hold = if end_ms - start_ms > SCROLL_HOLD_MS * 3 {
        SCROLL_HOLD_MS
    } else {
        0
    };
    let from = start_ms + hold;
    let to = (end_ms - hold).max(from + 1);
    let progress = ((position_ms - from) as f32 / (to - from) as f32).clamp(0., 1.);
    -overflow * progress
}

fn overflow(text: &SharedString, window: &Window) -> f32 {
    if text.is_empty() {
        return 0.;
    }
    let mut face = font(fonts::SANS);
    face.weight = FontWeight::SEMIBOLD;
    let run = TextRun {
        len: text.len(),
        font: face,
        color: theme::white(1.),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line = window
        .text_system()
        .shape_line(text.clone(), px(TEXT_SIZE), &[run], None);
    let room = WIDTH - PADDING * 2. - SIDE * 2.;
    (f32::from(line.width()) - room).max(0.)
}

/// Three dots breathing in turn.
fn breathing_dots() -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap(px(5.))
        .children((0..3usize).map(|index| {
            div()
                .size(px(5.))
                .rounded_full()
                .bg(theme::white(1.))
                .with_animation(
                    ("overlay-dot", index),
                    Animation::new(Duration::from_millis(1400)).repeat(),
                    move |dot, delta| {
                        let phase = (delta - index as f32 * 0.2 / 1.4).rem_euclid(1.);
                        let wave = 0.5 - 0.5 * (phase * std::f32::consts::TAU).cos();
                        dot.opacity(0.25 + 0.65 * wave)
                    },
                )
        }))
}

fn line_box(text: &SharedString, offset: Option<f32>, window: &Window) -> gpui::Div {
    let layer = div().absolute().inset_0().flex().items_center();
    if text.is_empty() {
        return layer.justify_center().child(breathing_dots());
    }
    let long = overflow(text, window);
    let words = div()
        .flex_none()
        .whitespace_nowrap()
        .text_size(px(TEXT_SIZE))
        .line_height(px(16.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme::white(1.))
        .child(text.clone());
    if long > 0. {
        // the line on its way out stays at its end
        layer.child(words.ml(px(SIDE + offset.unwrap_or(-long))))
    } else {
        layer.justify_center().child(words)
    }
}

/// The tray, placed in the window under the card.
pub fn lyrics_tray(tray: Tray, window: &Window) -> impl IntoElement {
    let ease = cubic_bezier(0.22, 1., 0.36, 1.);
    let offset = scroll_offset(
        overflow(&tray.line, window),
        tray.start_ms,
        tray.end_ms,
        tray.position_ms,
    );
    let entering = line_box(&tray.line, Some(offset), window).with_animation(
        ("overlay-line-in", tray.swap),
        Animation::new(Duration::from_millis(300)).with_easing(ease.clone()),
        |layer, delta| layer.top(px(12. * (1. - delta))).opacity(delta),
    );
    let leaving = (tray.swap > 0).then(|| {
        line_box(&tray.previous, None, window).with_animation(
            ("overlay-line-out", tray.swap),
            Animation::new(Duration::from_millis(300)).with_easing(ease.clone()),
            |layer, delta| layer.top(px(-12. * delta)).opacity(1. - delta),
        )
    });
    let edge = |angle: f32| {
        div()
            .absolute()
            .top_0()
            .bottom_0()
            .w(px(24.))
            .bg(linear_gradient(
                angle,
                linear_color_stop(theme::black(1.), 0.),
                linear_color_stop(theme::black(0.), 1.),
            ))
    };
    let height = TUCK + LYRICS_TRAY_HEIGHT - PADDING;
    let open = tray.open;
    div()
        .absolute()
        .left(px(PADDING))
        .right(px(PADDING))
        .top(px(PADDING + CARD_HEIGHT - TUCK))
        .h(px(height))
        .rounded_b(crate::theme::radius::XL2)
        .bg(theme::black(1.))
        .child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .top(px(TUCK))
                .bottom_0()
                .overflow_hidden()
                .children(leaving)
                .child(entering)
                .child(edge(90.).left_0())
                .child(edge(270.).right_0()),
        )
        .when_some(tray.mascot, |this, pose| {
            // half off the tray's bottom left corner, in the window's margin
            this.child(
                div()
                    .absolute()
                    .left(px(-3.))
                    .bottom(px(-6. + f32::from(pose.lift)))
                    .child(pixel_mascot::mascot(pose)),
            )
        })
        .with_animation(
            ("overlay-tray", tray.slide),
            Animation::new(Duration::from_millis(360)).with_easing(ease),
            move |tray, delta| {
                let out = if open { delta } else { 1. - delta };
                tray.top(px(PADDING + CARD_HEIGHT
                    - TUCK
                    - LYRICS_TRAY_HEIGHT * (1. - out)))
                    .opacity(out)
            },
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_lines_hold_at_both_ends() {
        assert_eq!(scroll_offset(100., 0, 4000, 700), 0.);
        assert_eq!(scroll_offset(100., 0, 4000, 2000), -50.);
        assert_eq!(scroll_offset(100., 0, 4000, 3300), -100.);
        assert_eq!(scroll_offset(100., 0, 1000, 500), -50.);
    }
}
