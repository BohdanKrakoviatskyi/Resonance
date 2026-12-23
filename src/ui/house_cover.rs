//! The house sleeve, for when nothing plays: three plain shapes in the two inks.

use gpui::{App, IntoElement, ParentElement as _, Pixels, Size, Styled as _, div};

use crate::theme::{ActiveTheme as _, radius};

/// A block of ink of this size with a disc of the ground rising in its corner.
pub fn house_cover(size: Size<Pixels>, cx: &App) -> impl IntoElement + use<> {
    let (ground, ink) = (cx.colors().bg_primary, cx.colors().text_primary);
    let side = size.width.max(size.height);
    let disc = |x: f32, y: f32, share: f32, color| {
        div()
            .absolute()
            .left(size.width * x - side * (share / 2.))
            .top(size.height * y - side * (share / 2.))
            .size(side * share)
            .rounded(radius::FULL)
            .bg(color)
    };
    div()
        .relative()
        .flex_none()
        .w(size.width)
        .h(size.height)
        .overflow_hidden()
        .bg(ink)
        .child(disc(1., 1., 1.5, ground))
        .child(disc(0.68, 0.68, 0.34, ink))
}
