//! Port of `shared/lib/pageBackdrop.ts`: which cover the page shows behind itself.

use gpui::{App, SharedString};

use super::Notify;
use crate::theme::ActiveTheme as _;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BackdropOptions {
    /// Blur radius in px (default 32).
    pub blur: Option<f32>,
    /// Extra darkening on top of the cover, 0..1 (default 0).
    pub dim: Option<f32>,
}

/// The page backdrop.
#[derive(Default)]
pub struct PageBackdrop {
    pub cover_url: Option<SharedString>,
    pub options: BackdropOptions,
}

global_store!(PageBackdrop);

impl PageBackdrop {
    pub fn set_cover_url(
        &mut self,
        cover_url: Option<SharedString>,
        options: BackdropOptions,
        cx: &mut impl Notify,
    ) {
        let cover_url = cover_url.filter(|url| !url.is_empty());
        if self.cover_url == cover_url && self.options == options {
            return;
        }
        self.cover_url = cover_url;
        self.options = options;
        cx.changed();
    }
}

/// A page shows its cover glow: only in the dark theme.
pub fn has_page_backdrop(cx: &App) -> bool {
    cx.theme().is_dark && PageBackdrop::global(cx).read(cx).cover_url.is_some()
}
