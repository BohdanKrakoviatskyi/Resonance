//! `.skeleton-shimmer` of `globals.css` (breathe and sweep) and Tailwind's `animate-pulse`.

use std::{panic::Location, time::Duration};

use gpui::{
    Animation, AnimationElement, AnimationExt as _, App, Bounds, ElementId, Hsla, IntoElement,
    ParentElement as _, Pixels, RenderOnce, StyleRefinement, Styled, Window, canvas, div, fill,
    linear_color_stop, linear_gradient, point, px, size,
};

use crate::{theme::ActiveTheme as _, util::ease::cubic_bezier};

const BREATHE: f32 = 2.4;
const SWEEP: f32 = 2.2;
/// Both periods fit a whole number of times.
const CYCLE: f32 = 26.4;

/// Tailwind `animate-pulse`: opacity 1 → 0.5 → 1 every two seconds.
pub fn pulse<E: IntoElement + Styled + 'static>(
    id: impl Into<ElementId>,
    element: E,
) -> AnimationElement<E> {
    let ease = cubic_bezier(0.4, 0., 0.6, 1.);
    element.with_animation(
        id,
        Animation::new(Duration::from_secs(2)).repeat(),
        move |element, delta| {
            let half = if delta < 0.5 {
                ease(delta * 2.)
            } else {
                1. - ease(delta * 2. - 1.)
            };
            element.opacity(1. - 0.5 * half)
        },
    )
}

/// A breathing placeholder block. Size and round it like a `div`.
#[derive(IntoElement)]
pub struct Skeleton {
    id: ElementId,
    style: StyleRefinement,
}

impl Skeleton {
    #[track_caller]
    pub fn new() -> Self {
        Self {
            id: ElementId::CodeLocation(*Location::caller()),
            style: StyleRefinement::default(),
        }
    }

    /// Needed only when siblings are built at one source line and may differ in start time.
    pub fn id(mut self, id: impl Into<ElementId>) -> Self {
        self.id = id.into();
        self
    }
}

impl Styled for Skeleton {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

/// Alpha of the sweep at `t` (0..1 across the highlight).
fn sweep_alpha(t: f32, soft: f32, bright: f32) -> f32 {
    const STOPS: [f32; 5] = [0., 0.35, 0.5, 0.65, 1.];
    let alphas = [0., soft, bright, soft, 0.];
    if !(0. ..=1.).contains(&t) {
        return 0.;
    }
    for i in 0..4 {
        if t <= STOPS[i + 1] {
            let f = (t - STOPS[i]) / (STOPS[i + 1] - STOPS[i]);
            return alphas[i] + (alphas[i + 1] - alphas[i]) * f;
        }
    }
    0.
}

/// Paints the highlight, keeping it inside the rounded corners (content masks are square).
fn paint_sweep(
    bounds: Bounds<Pixels>,
    radius: Pixels,
    offset: f32,
    soft: Hsla,
    bright: Hsla,
    window: &mut Window,
) {
    let width = f32::from(bounds.size.width);
    let height = f32::from(bounds.size.height);
    if width <= 0. || height <= 0. {
        return;
    }
    let r = f32::from(radius).min(width / 2.).min(height / 2.);
    let shift = offset * width;
    let color = |x: f32| Hsla {
        a: sweep_alpha((x - shift) / width, soft.a, bright.a),
        ..soft
    };
    let quad = |x0: f32, x1: f32, inset: f32| {
        Bounds::new(
            bounds.origin + point(px(x0), px(inset)),
            size(px(x1 - x0), px(height - 2. * inset)),
        )
    };

    let mut edges = vec![r, width - r];
    for stop in [0., 0.35, 0.5, 0.65, 1.] {
        let x = shift + stop * width;
        if x > r && x < width - r {
            edges.push(x);
        }
    }
    edges.sort_by(f32::total_cmp);
    for pair in edges.windows(2) {
        let (x0, x1) = (pair[0], pair[1]);
        let (from, to) = (color(x0 + 0.001), color(x1 - 0.001));
        if x1 - x0 < 0.01 || (from.a <= 0. && to.a <= 0.) {
            continue;
        }
        let gradient = linear_gradient(90., linear_color_stop(from, 0.), linear_color_stop(to, 1.));
        window.paint_quad(fill(quad(x0, x1, 0.), gradient));
    }

    let columns = r.ceil() as usize;
    for i in 0..columns {
        let x0 = i as f32;
        let x1 = (x0 + 1.).min(r);
        let dx = r - (x0 + x1) / 2.;
        let inset = r - (r * r - dx * dx).max(0.).sqrt();
        for (a, b) in [(x0, x1), (width - x1, width - x0)] {
            let shade = color((a + b) / 2.);
            if shade.a > 0. {
                window.paint_quad(fill(quad(a, b, inset), shade));
            }
        }
    }
}

impl RenderOnce for Skeleton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let soft = cx.colors().border_alpha_14;
        let bright = cx.colors().border_alpha_33;
        let radius = self
            .style
            .corner_radii
            .top_left
            .map_or(px(0.), |r| r.to_pixels(window.rem_size()));
        let still = cx.reduce_motion();
        let mut block = div();
        *block.style() = self.style;
        if block.style().position.is_none() {
            block = block.relative();
        }
        let block = block.overflow_hidden().bg(soft);
        let ease = cubic_bezier(0.4, 0., 0.2, 1.);
        block.with_animation(
            self.id,
            Animation::new(Duration::from_secs_f32(CYCLE)).repeat_synced(),
            move |block, delta| {
                if still {
                    return block.opacity(0.6);
                }
                let time = delta * CYCLE;
                let half = (time % BREATHE) / BREATHE * 2.;
                let breathe =
                    cubic_bezier(0.42, 0., 0.58, 1.)(if half < 1. { half } else { 2. - half });
                let offset = -1. + 2. * ease((time % SWEEP) / SWEEP);
                block.opacity(0.95 - (0.95 - 0.42) * breathe).child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, (), window, _| {
                            paint_sweep(bounds, radius, offset, soft, bright, window)
                        },
                    )
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
                )
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sweep_peaks_in_the_middle() {
        assert_eq!(sweep_alpha(0.5, 0.1, 0.2), 0.2);
        assert_eq!(sweep_alpha(0., 0.1, 0.2), 0.);
        assert_eq!(sweep_alpha(1.2, 0.1, 0.2), 0.);
        assert!((sweep_alpha(0.35, 0.1, 0.2) - 0.1).abs() < 1e-6);
    }
}
