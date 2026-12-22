//! `features/library/ui/SourceBadge.tsx`: marks items that come from YouTube Music.
//! (`shared/ui/SourceBadge.tsx` marked SoundCloud tracks, which this port does not have.)

use gpui::{App, IntoElement, RenderOnce, Window, px};

use crate::ui::IconBadge;

#[derive(IntoElement, Default)]
pub struct SourceBadge {
    medium: bool,
}

impl SourceBadge {
    pub fn new() -> Self {
        Self::default()
    }

    /// The 15px variant.
    pub fn md(mut self) -> Self {
        self.medium = true;
        self
    }
}

impl RenderOnce for SourceBadge {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let badge = IconBadge::new("icons/mingcute/youtube-fill.svg", "YouTube Music");
        if self.medium {
            badge.md().glyph(px(11.))
        } else {
            badge.glyph(px(9.))
        }
    }
}
