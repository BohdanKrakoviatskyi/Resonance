//! `PlayIcon.tsx`: the play glyph beside labels.

use gpui::{App, Hsla, IntoElement, Pixels, RenderOnce, Styled as _, Window, px, svg};

use crate::theme::ActiveTheme as _;

#[derive(IntoElement)]
pub struct PlayIcon {
    size: Pixels,
    color: Option<Hsla>,
}

impl PlayIcon {
    pub fn new() -> Self {
        Self {
            size: px(16.),
            color: None,
        }
    }

    pub fn size(mut self, size: Pixels) -> Self {
        self.size = size;
        self
    }

    /// `svg()` does not inherit color; defaults to `text_primary`.
    pub fn color(mut self, color: Hsla) -> Self {
        self.color = Some(color);
        self
    }
}

impl Default for PlayIcon {
    fn default() -> Self {
        Self::new()
    }
}

impl RenderOnce for PlayIcon {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        svg()
            .path("icons/mingcute/play-fill.svg")
            .flex_none()
            .size(self.size)
            .text_color(self.color.unwrap_or(cx.colors().text_primary))
    }
}
