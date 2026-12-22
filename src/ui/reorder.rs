//! `GrabberIcon.tsx`, `ReorderDropPlaceholder.tsx`, `FloatingDragCard.tsx`.

use gpui::{
    AnyElement, App, Bounds, Hsla, IntoElement, ParentElement, Pixels, Point, RenderOnce,
    Styled as _, Window, anchored, canvas, deferred, div, fill, point, px, size,
};

use crate::theme::{ActiveTheme as _, radius};

/// Three round-capped lines: the reorder handle.
#[derive(IntoElement)]
pub struct GrabberIcon {
    size: Pixels,
    color: Option<Hsla>,
}

impl GrabberIcon {
    pub fn new() -> Self {
        Self {
            size: px(18.),
            color: None,
        }
    }

    pub fn size(mut self, size: Pixels) -> Self {
        self.size = size;
        self
    }

    /// Defaults to `text_primary`.
    pub fn color(mut self, color: Hsla) -> Self {
        self.color = Some(color);
        self
    }
}

impl Default for GrabberIcon {
    fn default() -> Self {
        Self::new()
    }
}

impl RenderOnce for GrabberIcon {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let color = self.color.unwrap_or(cx.colors().text_primary);
        canvas(
            |_, _, _| (),
            move |bounds, (), window, _| {
                // the 20×20 view box of the original
                let unit = f32::from(bounds.size.width) / 20.;
                for y in [5.5, 10., 14.5] {
                    let line = Bounds::new(
                        bounds.origin + point(px(2.5 * unit), px((y - 1.) * unit)),
                        size(px(15. * unit), px(2. * unit)),
                    );
                    window.paint_quad(fill(line, color).corner_radii(px(unit)));
                }
            },
        )
        .flex_none()
        .size(self.size)
    }
}

/// The empty slot where a dragged row will land.
#[derive(IntoElement, Default)]
pub struct ReorderDropPlaceholder;

impl ReorderDropPlaceholder {
    pub fn new() -> Self {
        Self
    }
}

impl RenderOnce for ReorderDropPlaceholder {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        div()
            .size_full()
            .rounded(radius::CONTROL)
            .bg(cx.colors().border_alpha_14)
    }
}

/// The row under the pointer while it is dragged, above everything.
#[derive(IntoElement)]
pub struct FloatingDragCard {
    position: Point<Pixels>,
    grab: Point<Pixels>,
    width: Pixels,
    children: Vec<AnyElement>,
}

impl FloatingDragCard {
    /// `position` is the pointer in window coordinates, `grab` where the row was taken hold of.
    pub fn new(position: Point<Pixels>, grab: Point<Pixels>, width: Pixels) -> Self {
        Self {
            position,
            grab,
            width,
            children: Vec::new(),
        }
    }
}

impl ParentElement for FloatingDragCard {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for FloatingDragCard {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.colors();
        let card = div()
            .w(self.width)
            .rounded(radius::CONTROL)
            .bg(colors.bg_primary)
            .border_1()
            .border_color(colors.border_primary)
            .overflow_hidden()
            .child(
                div()
                    .size_full()
                    .bg(colors.border_alpha_14)
                    .children(self.children),
            );
        deferred(anchored().position(self.position - self.grab).child(card)).with_priority(100)
    }
}
