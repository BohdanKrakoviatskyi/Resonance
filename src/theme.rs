//! Design tokens, transcribed from `src/app/globals.css` (`:root`, `[data-theme]`, `@theme inline`).

use gpui::{App, BoxShadow, Global, Hsla, Pixels, WindowAppearance, hsla, point, px, rgb, rgba};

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
    pub fn light() -> Self {
        Self {
            login_backdrop: hex(0x141417),
            login_glow: hex(0x4b5272),
            login_glow_secondary: hex(0x3f4560),
            bg_canvas: hex(0xe4e4e7),
            bg_surface: hex(0xffffff),
            bg_primary: hex(0xf5f5f7),
            bg_elevated: hex(0xe6e6eb),
            bg_panel: hex(0xdedee3),
            bg_overlay: rgba(0xf5f5f7f5).into(),
            bg_toolbox: black(0.04),
            bg_toolbox_active: black(0.08),
            bg_glass: white(0.55),
            border_toolbox_divider: black(0.1),
            border_primary: hex(0xe4e4e7),
            border_secondary: hex(0xd4d4d8),
            border_tertiary: hex(0xa1a1aa),
            border_alpha_14: black(0.06),
            border_alpha_33: black(0.14),
            text_primary: hex(0x18181b),
            text_secondary: black(0.65),
            text_tertiary: black(0.45),
            accent_primary: hex(0xff3b3b),
            accent_secondary: hex(0xff5c5c),
            accent_tertiary: hex(0xff7d7d),
            accent_warning: hex(0xd97706),
            accent_brand: hex(0xc4e8a8),
            accent_brand_text: hex(0x86b864),
            btn_primary_bg: hex(0xc4e8a8),
            btn_primary_text: hex(0x10140d),
            fill_subtle: black(0.03),
            fill: black(0.05),
            fill_hover: black(0.08),
            fill_strong: black(0.1),
            surface_glass: rgba(0xf5f5f7eb).into(),
        }
    }

    pub fn dark() -> Self {
        Self {
            login_backdrop: hex(0x141417),
            login_glow: hex(0x4b5272),
            login_glow_secondary: hex(0x3f4560),
            bg_canvas: hex(0x000000),
            bg_surface: hex(0x0a0a0a),
            bg_primary: hex(0x0a0a0a),
            bg_elevated: hex(0x141414),
            bg_panel: hex(0x1a1a1a),
            bg_overlay: rgba(0x0a0a0af5).into(),
            bg_toolbox: white(0.04),
            bg_toolbox_active: white(0.09),
            bg_glass: rgba(0x46464633).into(),
            border_toolbox_divider: white(0.1),
            border_primary: hex(0x1a1a1a),
            border_secondary: hex(0x1d1f23),
            border_tertiary: hex(0x1e2024),
            border_alpha_14: white(0.08),
            border_alpha_33: white(0.2),
            text_primary: hex(0xffffff),
            text_secondary: white(0.7),
            text_tertiary: white(0.45),
            accent_primary: hex(0xff4d4d),
            accent_secondary: hex(0xff8a8a),
            accent_tertiary: hex(0xff9b9b),
            accent_warning: hex(0xffde9e),
            accent_brand: hex(0xdcf4ca),
            accent_brand_text: hex(0xdcf4ca),
            btn_primary_bg: hex(0xdcf4ca),
            btn_primary_text: hex(0x10140d),
            fill_subtle: white(0.04),
            fill: white(0.07),
            fill_hover: white(0.1),
            fill_strong: white(0.14),
            surface_glass: rgba(0x161618e6).into(),
        }
    }

    /// The accent picked in settings replaces the brand colors (`accentTones`).
    pub fn with_accent(mut self, fill: Hsla, text: Hsla, ink: Hsla) -> Self {
        self.accent_brand = fill;
        self.accent_brand_text = text;
        self.btn_primary_bg = fill;
        self.btn_primary_text = ink;
        self
    }
}

/// `--radius-*`.
pub mod radius {
    use super::{Pixels, px};
    pub const XS: Pixels = px(4.);
    pub const CONTROL: Pixels = px(8.);
    pub const LG: Pixels = px(10.);
    pub const ITEM: Pixels = px(12.);
    pub const XL2: Pixels = px(14.);
    pub const XL3: Pixels = px(16.);
    pub const PANEL: Pixels = px(20.);
    pub const FULL: Pixels = px(9999.);
}

/// `--text-*`.
pub mod text {
    use super::{Pixels, px};
    pub const CAPTION: Pixels = px(12.);
    pub const BODY: Pixels = px(13.);
    pub const LABEL: Pixels = px(14.);
    pub const TITLE: Pixels = px(15.);
    pub const HEADING: Pixels = px(18.);
}

/// Bundled font families. `SANS` is the text cut of SF Pro, `DISPLAY` its large optical size (use from 20px up).
pub mod font {
    pub const SANS: &str = "Resonance Sans";
    pub const DISPLAY: &str = "Resonance Display";
    /// Bold display titles with `tracking-[-0.03em]` baked in (artist page, cover banner).
    pub const DISPLAY_TIGHT: &str = "Resonance Display Tight";
    /// Roboto Flex cuts with the axes and tracking of the home headings. Weight BOLD is the accent word.
    pub const HEADING: &str = "Resonance Heading";
    pub const WAVE: &str = "Resonance Wave";
    pub const MIX_LABEL: &str = "Resonance Mix Label";
    pub const MIX_NUMBER: &str = "Resonance Mix Number";
    pub const MONO: &str = "Geist Mono";
    pub const PIXELIFY: &str = "Pixelify Sans";
    pub const PLAYFAIR: &str = "Playfair";
    pub const BARCODE: &str = "Libre Barcode 128 Text";
    pub const BROKEN_FAX: &str = "Rubik Broken Fax";
    pub const COMIC: &str = "Comic Neue";
}

/// Shell metrics from `AppFrame.tsx`.
pub mod layout {
    use super::{Pixels, px};
    pub const WINDOW_PADDING: Pixels = px(6.);
    pub const SIDEBAR: Pixels = px(56.);
    pub const HEADER: Pixels = px(28.);
    pub const RIGHT_DRAWER: Pixels = px(440.);
    pub const PAGE_RADIUS: Pixels = px(14.);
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
        Self {
            mode,
            is_dark,
            colors: if is_dark { Colors::dark() } else { Colors::light() },
        }
    }

    /// Always-dark surfaces (fullscreen player, overlay): the CSS `.dark` scope.
    pub fn dark_scope(&self) -> Colors {
        Colors::dark().with_accent(
            self.colors.accent_brand,
            self.colors.accent_brand_text,
            self.colors.btn_primary_text,
        )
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
