//! Port of `SectionHeading.tsx` and the heading of `DailyMixesSection.tsx`.

use gpui::{
    App, FontWeight, HighlightStyle, IntoElement, ParentElement as _, Pixels, SharedString,
    Styled as _, StyledText, div, px,
};

use crate::theme::{ActiveTheme as _, font};

/// The first word in the text color, the rest heavier in the accent.
pub fn section_heading(
    title: SharedString,
    size: Pixels,
    margin_top: f32,
    cx: &App,
) -> impl IntoElement {
    let colors = cx.colors();
    let accent = title.find(' ').map(|at| {
        (
            at + 1..title.len(),
            HighlightStyle {
                color: Some(colors.accent_brand_text),
                font_weight: Some(FontWeight::BOLD),
                ..Default::default()
            },
        )
    });
    div()
        .mt(px(margin_top))
        .px(px(24.))
        .font_family(font::HEADING)
        .text_size(size)
        .line_height(size)
        .text_color(colors.text_primary)
        .whitespace_nowrap()
        .child(StyledText::new(title).with_highlights(accent))
}
