//! The `animate-spin rounded-full border-t-transparent` ring.

use std::{f32::consts::TAU, panic::Location, time::Duration};

use gpui::{
    Animation, AnimationExt as _, App, Bounds, ElementId, Hsla, IntoElement, ParentElement as _,
    PathBuilder, Pixels, RenderOnce, Styled as _, Window, canvas, div, point, px,
};

use crate::theme::ActiveTheme as _;

/// A turning ring: three quarters of `color`, or with [`Spinner::track`] one quarter over a full
/// ring of the track color.
#[derive(IntoElement)]
pub struct Spinner {
    id: ElementId,
    size: Pixels,
    thickness: Pixels,
    color: Option<Hsla>,
    track: Option<Hsla>,
}

impl Spinner {
    #[track_caller]
    pub fn new() -> Self {
        Self {
            id: ElementId::CodeLocation(*Location::caller()),
            size: px(14.),
            thickness: px(2.),
            color: None,
            track: None,
        }
    }

    pub fn id(mut self, id: impl Into<ElementId>) -> Self {
        self.id = id.into();
        self
    }

    pub fn size(mut self, size: Pixels) -> Self {
        self.size = size;
        self
    }

    pub fn thickness(mut self, thickness: Pixels) -> Self {
        self.thickness = thickness;
        self
    }

    /// Defaults to `text_primary`.
    pub fn color(mut self, color: Hsla) -> Self {
        self.color = Some(color);
        self
    }

    pub fn track(mut self, color: Hsla) -> Self {
        self.track = Some(color);
        self
    }
}

/// Strokes `sweep` radians clockwise from `start` on the circle inside `bounds`.
fn paint_arc(
    bounds: Bounds<Pixels>,
    thickness: Pixels,
    start: f32,
    sweep: f32,
    color: Hsla,
    window: &mut Window,
) {
    let radius = (bounds.size.width.min(bounds.size.height) - thickness) / 2.;
    let center = bounds.center();
    let at = |angle: f32| center + point(radius * angle.cos(), radius * angle.sin());
    let pieces = (sweep / (TAU / 4.)).ceil().max(1.) as usize;
    let mut path = PathBuilder::stroke(thickness);
    path.move_to(at(start));
    for i in 1..=pieces {
        let to = at(start + sweep * i as f32 / pieces as f32);
        path.arc_to(point(radius, radius), px(0.), false, true, to);
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

impl RenderOnce for Spinner {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let color = self.color.unwrap_or(cx.colors().text_primary);
        let (track, thickness) = (self.track, self.thickness);
        div().flex_none().size(self.size).with_animation(
            self.id,
            Animation::new(Duration::from_secs(1)).repeat(),
            move |ring, delta| {
                ring.child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, (), window, _| {
                            let turn = delta * TAU;
                            match track {
                                Some(track) => {
                                    paint_arc(bounds, thickness, 0., TAU, track, window);
                                    let start = turn - TAU * 3. / 8.;
                                    paint_arc(bounds, thickness, start, TAU / 4., color, window);
                                }
                                None => {
                                    let start = turn - TAU / 8.;
                                    paint_arc(bounds, thickness, start, TAU * 0.75, color, window);
                                }
                            }
                        },
                    )
                    .size_full(),
                )
            },
        )
    }
}
