//! `Notch.tsx`: a tab hanging from the top edge of the window.

use gpui::{
    AnyElement, App, Bounds, Hsla, IntoElement, ParentElement, PathBuilder, Pixels, RenderOnce,
    Styled as _, Window, canvas, div, point, px,
};

use crate::theme::{ActiveTheme as _, black};

const R: f32 = 8.;
const H: f32 = 30.;
const B: f32 = 15.;
const PAD_BOTTOM: f32 = 4.;

/// Which window edge the notch is flush with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotchAlign {
    Start,
    Center,
    End,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NotchTone {
    /// The window canvas color.
    #[default]
    Canvas,
    /// Translucent black over artwork.
    Glass,
}

#[derive(IntoElement)]
pub struct Notch {
    align: NotchAlign,
    tone: NotchTone,
    children: Vec<AnyElement>,
}

impl Notch {
    /// Round the outer bottom corner of the edge button by 10px yourself.
    pub fn new(align: NotchAlign) -> Self {
        Self {
            align,
            tone: NotchTone::Canvas,
            children: Vec::new(),
        }
    }

    pub fn tone(mut self, tone: NotchTone) -> Self {
        self.tone = tone;
        self
    }
}

impl ParentElement for Notch {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

fn paint_shape(bounds: Bounds<Pixels>, align: NotchAlign, color: Hsla, window: &mut Window) {
    let w = f32::from(bounds.size.width);
    let at = |x: f32, y: f32| bounds.origin + point(px(x), px(y));
    let small = point(px(R), px(R));
    let big = point(px(B), px(B));
    let zero = px(0.);
    let mut path = PathBuilder::fill();
    match align {
        NotchAlign::Center => {
            path.move_to(at(0., 0.));
            path.line_to(at(w, 0.));
            path.arc_to(small, zero, false, false, at(w - R, R));
            path.line_to(at(w - R, H - B));
            path.arc_to(big, zero, false, true, at(w - R - B, H));
            path.line_to(at(R + B, H));
            path.arc_to(big, zero, false, true, at(R, H - B));
            path.line_to(at(R, R));
            path.arc_to(small, zero, false, false, at(0., 0.));
        }
        NotchAlign::End => {
            path.move_to(at(0., 0.));
            path.line_to(at(w, 0.));
            path.line_to(at(w, H + R));
            path.arc_to(small, zero, false, false, at(w - R, H));
            path.line_to(at(R + B, H));
            path.arc_to(big, zero, false, true, at(R, H - B));
            path.line_to(at(R, R));
            path.arc_to(small, zero, false, false, at(0., 0.));
        }
        NotchAlign::Start => {
            path.move_to(at(w, 0.));
            path.line_to(at(0., 0.));
            path.line_to(at(0., H + R));
            path.arc_to(small, zero, false, true, at(R, H));
            path.line_to(at(w - R - B, H));
            path.arc_to(big, zero, false, false, at(w - R, H - B));
            path.line_to(at(w - R, R));
            path.arc_to(small, zero, false, true, at(w, 0.));
        }
    }
    path.close();
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

impl RenderOnce for Notch {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let align = self.align;
        let color = match self.tone {
            NotchTone::Canvas => cx.colors().bg_canvas,
            NotchTone::Glass => black(0.35),
        };
        let flare = if align == NotchAlign::Center { 0. } else { R };
        let shape = canvas(
            |_, _, _| (),
            move |bounds, (), window, _| paint_shape(bounds, align, color, window),
        )
        .absolute()
        .top_0()
        .left_0()
        .w_full()
        .h(px(H + flare));
        let content = div()
            .relative()
            .flex()
            .items_center()
            .gap(px(2.))
            .h(px(H - PAD_BOTTOM))
            .text_color(cx.colors().text_primary)
            .children(self.children);
        let (outer_left, outer_right, content) = match align {
            NotchAlign::Center => (R, R, content.px(px(4.))),
            NotchAlign::End => (R, 0., content.pr(px(2.)).pl(px(6.))),
            NotchAlign::Start => (0., R, content.pr(px(6.)).pl(px(2.))),
        };
        div()
            .relative()
            .flex_none()
            .flex()
            .items_start()
            .h(px(H))
            .pl(px(outer_left))
            .pr(px(outer_right))
            .child(shape)
            .child(content)
    }
}
