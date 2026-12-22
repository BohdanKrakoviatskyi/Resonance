//! Marks library items that come from YouTube Music (`features/library/ui/SourceBadge.tsx`) and
//! tracks that come from SoundCloud (`shared/ui/SourceBadge.tsx`).

use gpui::{App, IntoElement, RenderOnce, Window, px};

use crate::ui::IconBadge;

#[derive(IntoElement, Default)]
pub struct SourceBadge {
    medium: bool,
    soundcloud: bool,
}

impl SourceBadge {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn soundcloud() -> Self {
        Self {
            soundcloud: true,
            ..Self::default()
        }
    }

    /// The 15px variant.
    pub fn md(mut self) -> Self {
        self.medium = true;
        self
    }
}

impl RenderOnce for SourceBadge {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let badge = if self.soundcloud {
            IconBadge::new("icons/player/soundcloud.svg", "SoundCloud")
        } else {
            IconBadge::new("icons/mingcute/youtube-fill.svg", "YouTube Music")
        };
        if self.medium {
            badge.md().glyph(px(11.))
        } else {
            badge.glyph(px(9.))
        }
    }
}
