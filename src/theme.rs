//! Design tokens of the "Tuner" look: the front panel of a hi-fi receiver. Silver or black metal,
//! raised keys, and one lit tuning dial that stays the same in both themes.
//! docs/DESIGN.md describes how the parts are meant to be used.

use gpui::{
    App, Background, BoxShadow, Global, Hsla, Pixels, WindowAppearance, hsla, linear_color_stop,
    linear_gradient, point, px, rgb, rgba,
};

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
    /// The silver front.
    pub fn light() -> Self {
        Self {
            login_backdrop: hex(0x15181a),
            login_glow: hex(0x1d3a55),
            login_glow_secondary: hex(0x16293b),
            bg_canvas: hex(0xb9bfc2),
            bg_surface: hex(0xf1f3f3),
            bg_primary: hex(0xdde0e1),
            bg_elevated: hex(0xcfd4d6),
            bg_panel: hex(0xe9ebec),
            bg_overlay: rgba(0xdde0e1f5).into(),
            bg_toolbox: black(0.05),
            bg_toolbox_active: black(0.1),
            bg_glass: white(0.55),
            border_toolbox_divider: black(0.14),
            border_primary: hex(0xb4babd),
            border_secondary: hex(0xa8afb2),
            border_tertiary: hex(0x8b9396),
            border_alpha_14: black(0.08),
            border_alpha_33: black(0.17),
            text_primary: hex(0x15181a),
            text_secondary: black(0.72),
            text_tertiary: black(0.6),
            accent_primary: hex(0xa8260f),
            accent_secondary: hex(0xc23a20),
            accent_tertiary: hex(0xe36a54),
            accent_warning: hex(0x8f5600),
            accent_brand: hex(0x1b5c96),
            accent_brand_text: hex(0x174f82),
            btn_primary_bg: hex(0x1b5c96),
            btn_primary_text: hex(0xffffff),
            fill_subtle: white(0.28),
            fill: black(0.06),
            fill_hover: black(0.1),
            fill_strong: black(0.16),
            surface_glass: rgba(0xe4e7e8f2).into(),
        }
    }

    /// The black front.
    pub fn dark() -> Self {
        Self {
            login_backdrop: hex(0x15181a),
            login_glow: hex(0x1d3a55),
            login_glow_secondary: hex(0x16293b),
            bg_canvas: hex(0x111315),
            bg_surface: hex(0x1d2022),
            bg_primary: hex(0x1d2022),
            bg_elevated: hex(0x272b2e),
            bg_panel: hex(0x2a2e31),
            bg_overlay: rgba(0x1d2022f5).into(),
            bg_toolbox: white(0.05),
            bg_toolbox_active: white(0.11),
            bg_glass: rgba(0x4a50544d).into(),
            border_toolbox_divider: white(0.13),
            border_primary: hex(0x363b3f),
            border_secondary: hex(0x3d4347),
            border_tertiary: hex(0x4a5156),
            border_alpha_14: white(0.08),
            border_alpha_33: white(0.17),
            text_primary: hex(0xeceae4),
            text_secondary: rgba(0xeceae4bf).into(),
            text_tertiary: rgba(0xeceae48c).into(),
            accent_primary: hex(0xff6c50),
            accent_secondary: hex(0xff8168),
            accent_tertiary: hex(0xffa08c),
            accent_warning: hex(0xf2b84b),
            accent_brand: hex(0x8cc8ff),
            accent_brand_text: hex(0x8cc8ff),
            btn_primary_bg: hex(0x8cc8ff),
            btn_primary_text: hex(0x07121d),
            fill_subtle: black(0.16),
            fill: white(0.07),
            fill_hover: white(0.11),
            fill_strong: white(0.17),
            surface_glass: rgba(0x24282bf0).into(),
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

/// Corners. Pressed metal has a small bend, so all of them stay between 2 and 6px;
/// `FULL` is only for what is round on a real panel: lamps, knobs and faces.
pub mod radius {
    use super::{Pixels, px};
    pub const XS: Pixels = px(2.);
    pub const CONTROL: Pixels = px(3.);
    pub const LG: Pixels = px(3.);
    pub const ITEM: Pixels = px(4.);
    pub const XL2: Pixels = px(5.);
    pub const XL3: Pixels = px(5.);
    pub const PANEL: Pixels = px(6.);
    pub const FULL: Pixels = px(9999.);
}

/// Text sizes. Sofia Sans is narrow and small on the body, so each step is a pixel or two above
/// the sizes Liner used with SF Pro.
pub mod text {
    use super::{Pixels, px};
    pub const CAPTION: Pixels = px(13.);
    pub const BODY: Pixels = px(14.);
    pub const LABEL: Pixels = px(15.);
    pub const TITLE: Pixels = px(16.);
    pub const HEADING: Pixels = px(20.);
}

/// Bundled font families. `SANS` is for reading, the extra condensed cut is the lettering of the
/// panel: names of pages and shelves, set large.
pub mod font {
    pub const SANS: &str = "Sofia Sans";
    pub const DISPLAY: &str = "Sofia Sans Extra Condensed";
    /// Digits that change in place: times and values on the dial.
    pub const MONO: &str = "Geist Mono";
    pub const PIXELIFY: &str = "Pixelify Sans";
    pub const PLAYFAIR: &str = "Playfair";
    pub const BARCODE: &str = "Libre Barcode 128 Text";
    pub const BROKEN_FAX: &str = "Rubik Broken Fax";
    pub const COMIC: &str = "Comic Neue";
}

/// The lit dial. It is a lamp behind glass, so neither the theme nor the accent changes it.
pub mod dial {
    use super::{Hsla, hex};
    pub fn glass_top() -> Hsla {
        hex(0x07111b)
    }
    pub fn glass_bottom() -> Hsla {
        hex(0x10263a)
    }
    /// Engraved marks and lettering the lamp shines through.
    pub fn mark() -> Hsla {
        hex(0x9ed2ff)
    }
    /// The large lettering and what is under the needle.
    pub fn bright() -> Hsla {
        hex(0xe6f4ff)
    }
    pub fn needle() -> Hsla {
        hex(0xff5a3c)
    }
}

/// Shell metrics from `AppFrame.tsx`.
pub mod layout {
    use super::{Pixels, px};
    pub const WINDOW_PADDING: Pixels = px(6.);
    pub const SIDEBAR: Pixels = px(204.);
    pub const HEADER: Pixels = px(28.);
    pub const RIGHT_DRAWER: Pixels = px(440.);
    pub const PAGE_RADIUS: Pixels = px(5.);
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

/// The face of a raised key, lit from above.
pub fn key_face(is_dark: bool) -> Background {
    let (top, bottom) = if is_dark { (0x3a3f43, 0x2c3033) } else { (0xfafbfb, 0xdfe3e4) };
    linear_gradient(
        180.,
        linear_color_stop(hex(top), 0.),
        linear_color_stop(hex(bottom), 1.),
    )
}

/// The same key under the pointer.
pub fn key_face_hover(is_dark: bool) -> Background {
    let (top, bottom) = if is_dark { (0x464c51, 0x363b3f) } else { (0xffffff, 0xebeeef) };
    linear_gradient(
        180.,
        linear_color_stop(hex(top), 0.),
        linear_color_stop(hex(bottom), 1.),
    )
}

/// The edge of a raised key: light along its top, a short shadow under it.
pub fn key_shadow(is_dark: bool) -> Vec<BoxShadow> {
    let edge = |color, y: f32, blur: f32, inset| BoxShadow {
        color,
        offset: point(px(0.), px(y)),
        blur_radius: px(blur),
        spread_radius: px(0.),
        inset,
    };
    if is_dark {
        vec![edge(black(0.55), 1., 2., false), edge(white(0.1), 1., 0., true)]
    } else {
        vec![edge(black(0.28), 1., 2., false), edge(white(0.9), 1., 0., true)]
    }
}

/// The light a panel catches along its top edge.
pub fn panel_edge(is_dark: bool) -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: white(if is_dark { 0.07 } else { 0.75 }),
        offset: point(px(0.), px(1.)),
        blur_radius: px(0.),
        spread_radius: px(0.),
        inset: true,
    }]
}
