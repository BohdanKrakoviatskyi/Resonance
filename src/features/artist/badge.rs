//! The "verified" mark of an artist's name, in the inks of the window.

use gpui::{App, IntoElement, ParentElement as _, Styled as _, div, px, svg};

use crate::theme::ActiveTheme as _;

/// The mark at `size` pixels.
pub fn verified_badge(size: f32, cx: &App) -> impl IntoElement {
    let colors = cx.colors();
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(size))
        .rounded_full()
        .bg(colors.text_primary)
        .child(
            svg()
                .path("icons/mingcute/check-line.svg")
                .size(px(size * 0.66))
                .text_color(colors.bg_canvas),
        )
}
