//! Design tokens. The window is printed in two inks taken from the cover of the playing song
//! ([`crate::inks`]); every color here is one of them or a share of one on the other.
//! docs/DESIGN.md describes how the parts are meant to be used.

use gpui::{App, BoxShadow, Global, Hsla, Pixels, WindowAppearance, hsla, point, px, rgb};

use crate::inks::{Inks, Print};

/// `#rrggbb`.
fn hex(value: u32) -> Hsla {
    rgb(value).into()
}

/// CSS `rgba(0, 0, 0, a)`.
pub fn black(alpha: f32) -> Hsla {
    hsla(0., 0., 0., alpha)
}

/// CSS `rgba(255, 255, 255, a)`; also Tailwind `white/[a]`.
pub fn white(alpha: f32) -> Hsla {
    hsla(0., 0., 1., alpha)
}

/// Colors of one theme. Field names are the CSS custom properties.
#[derive(Clone, Debug, PartialEq)]
pub struct Colors {
    pub login_backdrop: Hsla,
    pub login_glow: Hsla,
    pub login_glow_secondary: Hsla,
    pub bg_canvas: Hsla,
    pub bg_surface: Hsla,
    pub bg_primary: Hsla,
    pub bg_elevated: Hsla,
    pub bg_panel: Hsla,
    pub bg_overlay: Hsla,
    pub bg_toolbox: Hsla,
    pub bg_toolbox_active: Hsla,
    pub bg_glass: Hsla,
    pub border_toolbox_divider: Hsla,
    pub border_primary: Hsla,
    pub border_secondary: Hsla,
    pub border_tertiary: Hsla,
    /// `--border-white-alpha-14`, Tailwind `border-alpha-14`
    pub border_alpha_14: Hsla,
    /// `--border-white-alpha-33`, Tailwind `border-alpha-33`
    pub border_alpha_33: Hsla,
    pub text_primary: Hsla,
    pub text_secondary: Hsla,
    pub text_tertiary: Hsla,
    pub accent_primary: Hsla,
    pub accent_secondary: Hsla,
    pub accent_tertiary: Hsla,
    pub accent_warning: Hsla,
    pub accent_brand: Hsla,
    pub accent_brand_text: Hsla,
    pub btn_primary_bg: Hsla,
    pub btn_primary_text: Hsla,
    pub fill_subtle: Hsla,
    pub fill: Hsla,
    pub fill_hover: Hsla,
    pub fill_strong: Hsla,
    pub surface_glass: Hsla,
}

impl Colors {
    /// Everything in two inks: the ground, the ink, and shares of the ink on the ground.
    pub fn printed(inks: Inks) -> Self {
        let (ground, ink) = (inks.ground.color(), inks.ink.color());
        // an opaque layer above the ground
        let over = |share: f32| inks.ground.mix(inks.ink, share).color();
        let dark = inks.ground.l < 0.5;
        // the one foreign color: something went wrong or gets deleted
        let warning = if dark { 0xffa08c } else { 0x8a0f12 };
        Self {
            login_backdrop: ground,
            login_glow: ground,
            login_glow_secondary: ground,
            bg_canvas: ground,
            bg_surface: over(0.09),
            bg_primary: ground,
            bg_elevated: over(0.13),
            bg_panel: over(0.09),
            bg_overlay: over(0.09),
            bg_toolbox: ink.opacity(0.06),
            bg_toolbox_active: ink.opacity(0.14),
            bg_glass: over(0.13),
            border_toolbox_divider: ink.opacity(0.18),
            border_primary: over(0.2),
            border_secondary: over(0.26),
            border_tertiary: over(0.36),
            border_alpha_14: ink.opacity(0.1),
            border_alpha_33: ink.opacity(0.22),
            text_primary: ink,
            text_secondary: ink.opacity(0.88),
            text_tertiary: ink.opacity(0.8),
            accent_primary: hex(warning),
            accent_secondary: hex(warning),
            accent_tertiary: hex(warning),
            accent_warning: ink,
            accent_brand: ink,
            accent_brand_text: ink,
            btn_primary_bg: ink,
            btn_primary_text: ground,
            fill_subtle: ink.opacity(0.05),
            fill: ink.opacity(0.09),
            fill_hover: ink.opacity(0.14),
            fill_strong: ink.opacity(0.22),
            surface_glass: over(0.09),
        }
    }
}

/// Corners. Paper is cut straight, so nothing is rounded except what is a full circle: the play
/// button, an artist's portrait, a spinner.
pub mod radius {
    use super::{Pixels, px};
    pub const XS: Pixels = px(0.);
    pub const CONTROL: Pixels = px(0.);
    pub const LG: Pixels = px(0.);
    pub const ITEM: Pixels = px(0.);
    pub const XL2: Pixels = px(0.);
    pub const XL3: Pixels = px(0.);
    pub const PANEL: Pixels = px(0.);
    pub const FULL: Pixels = px(9999.);
}

/// Text sizes.
pub mod text {
    use super::{Pixels, px};
    pub const CAPTION: Pixels = px(13.);
    pub const BODY: Pixels = px(14.);
    pub const LABEL: Pixels = px(15.);
    pub const TITLE: Pixels = px(16.);
    pub const HEADING: Pixels = px(26.);
}

/// Bundled font families. Both faces are Commissioner: the plain cut for reading, and the cut with
/// flared stems, as if carved in lino, for names. Its Cyrillic is drawn by the same hand.
pub mod font {
    pub const SANS: &str = "Commissioner";
    pub const DISPLAY: &str = "Commissioner Flair";
    /// Digits line up in the text face as well, so times use it too.
    pub const MONO: &str = SANS;
    pub const PIXELIFY: &str = "Pixelify Sans";
    pub const PLAYFAIR: &str = "Playfair";
    pub const BARCODE: &str = "Libre Barcode 128 Text";
    pub const BROKEN_FAX: &str = "Rubik Broken Fax";
    pub const COMIC: &str = "Comic Neue";
}

/// Shell metrics.
pub mod layout {
    use gpui::Size;

    use super::{Pixels, px};
    /// The strip with the names of the pages.
    pub const HEADER: Pixels = px(60.);
    /// The column of playlist covers along the right edge.
    pub const RAIL: Pixels = px(64.);
    /// The queue, and how far it travels.
    pub const RIGHT_DRAWER: Pixels = px(400.);
    /// The inner edge every page starts at.
    pub const PAGE_EDGE: Pixels = px(32.);

    /// Between the covers of a wall or a shelf.
    pub const CARD_GAP: Pixels = px(14.);

    /// How many covers stand in a row of the page, and their side: whole ones, edge to edge.
    pub fn cards(window: Size<Pixels>) -> (usize, Pixels) {
        let room = window.width - sleeve(window) - RAIL - PAGE_EDGE * 2.;
        let columns = ((room + CARD_GAP) / px(186.)).round().max(3.) as usize;
        let side = (room - CARD_GAP * (columns - 1) as f32) / columns as f32;
        (columns, side.floor())
    }

    /// What the sleeve keeps free under the cover for the name and the controls.
    pub const SLEEVE_TEXT: Pixels = px(369.);

    /// The sleeve of the playing song: its cover fills this width from edge to edge.
    pub fn sleeve(window: Size<Pixels>) -> Pixels {
        let tallest = (window.height - SLEEVE_TEXT).max(px(336.));
        (window.width * 0.3).clamp(px(336.), tallest).round()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    #[default]
    System,
    Light,
    Dark,
}

/// The active theme, a GPUI global. Read it with `cx.theme()`.
#[derive(Clone, Debug)]
pub struct Theme {
    pub mode: ThemeMode,
    pub is_dark: bool,
    pub print: Print,
    pub colors: Colors,
}

impl Global for Theme {}

impl Theme {
    pub fn resolve(mode: ThemeMode, appearance: WindowAppearance) -> Self {
        let is_dark = match mode {
            ThemeMode::Light => false,
            ThemeMode::Dark => true,
            ThemeMode::System => matches!(
                appearance,
                WindowAppearance::Dark | WindowAppearance::VibrantDark
            ),
        };
        Self::printed(mode, is_dark, Print::house())
    }

    pub fn printed(mode: ThemeMode, is_dark: bool, print: Print) -> Self {
        Self {
            mode,
            is_dark,
            print,
            colors: Colors::printed(if is_dark { print.dark } else { print.light }),
        }
    }

    /// Always-dark surfaces (the desktop overlay): the CSS `.dark` scope.
    pub fn dark_scope(&self) -> Colors {
        Colors::printed(self.print.dark)
    }
}

/// `cx.theme()` from any context that derefs to [`App`].
pub trait ActiveTheme {
    fn theme(&self) -> &Theme;
    fn colors(&self) -> &Colors {
        &self.theme().colors
    }
}

impl ActiveTheme for App {
    fn theme(&self) -> &Theme {
        self.global::<Theme>()
    }
}

/// `shadow-[0_24px_80px_rgba(0,0,0,0.35)]`, the dialog shadow.
pub fn dialog_shadow() -> Vec<BoxShadow> {
    shadow(24., 80., 0.35)
}

/// One black drop shadow: `0 {y}px {blur}px rgba(0,0,0,alpha)`.
pub fn shadow(y: f32, blur: f32, alpha: f32) -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: black(alpha),
        offset: point(px(0.), px(y)),
        blur_radius: px(blur),
        spread_radius: px(0.),
        inset: false,
    }]
}
