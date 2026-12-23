//! The name of a shelf.

use gpui::{App, FontWeight, IntoElement, ParentElement as _, SharedString, Styled as _, div, px};

use crate::theme::{ActiveTheme as _, font, layout};

pub fn section_heading(title: SharedString, margin_top: f32, cx: &App) -> impl IntoElement {
    div()
        .mt(px(margin_top))
        .px(layout::PAGE_EDGE)
        .font_family(font::DISPLAY)
        .font_weight(FontWeight::EXTRA_BOLD)
        .text_size(px(28.))
        .line_height(px(32.))
        .text_color(cx.colors().text_primary)
        .truncate()
        .child(title)
}
