//! Port of `settings/store/accentStore.ts` and `settings/lib/accentTone.ts`.

use gpui::rgb;

use super::{Notify, field, stored_map};
use crate::{storage, theme::Colors};

const STORAGE_KEY: &str = "tuner_accent_v1";

/// Lamp colors that read on both fronts. The first is the light of the dial.
pub const ACCENT_COLORS: [&str; 7] = [
    "#8CC8FF", "#7FE3C8", "#A8DE6B", "#F2C14E", "#FF9A5C", "#FF8FA8", "#C3A6FF",
];
pub const MONO_ACCENT: &str = "mono";
pub const DIAL_ACCENT: &str = ACCENT_COLORS[0];
pub const DEFAULT_ACCENT: &str = DIAL_ACCENT;
pub const DARK_INK: u32 = 0x10140d;

const DEEP_LIGHTNESS: f64 = 0.62;
const BRIGHT_LIGHTNESS: f64 = 0.76;
const LIGHT_MIN_CHROMA: f64 = 0.16;

/// `#rrggbb`, any case.
pub fn is_hex_color(value: &str) -> bool {
    value.len() == 7
        && value.starts_with('#')
        && value[1..].bytes().all(|byte| byte.is_ascii_hexdigit())
}

pub fn is_preset_accent(value: &str) -> bool {
    ACCENT_COLORS.contains(&value)
}

pub fn is_custom_accent(value: &str) -> bool {
    is_hex_color(value) && !is_preset_accent(value)
}

fn is_accent(value: &str) -> bool {
    value == MONO_ACCENT || is_hex_color(value)
}

/// `0xrrggbb` of the three colors an accent turns into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tones {
    pub fill: u32,
    pub text: u32,
    pub ink: u32,
}

pub fn accent_tones(accent: &str, dark: bool) -> Tones {
    let tones = |fill, text, ink| Tones { fill, text, ink };
    let value = accent
        .strip_prefix('#')
        .and_then(|hex| u32::from_str_radix(hex, 16).ok());
    let Some(value) = value.filter(|_| accent != MONO_ACCENT) else {
        return if dark {
            tones(0xffffff, 0xffffff, 0x0a0a0a)
        } else {
            tones(0x111111, 0x111111, 0xffffff)
        };
    };
    if dark {
        return tones(value, value, DARK_INK);
    }
    if accent == DIAL_ACCENT {
        return tones(0x1b5c96, 0x174f82, 0xffffff);
    }
    let (color, ink) = deep_tone(value);
    tones(color, color, ink)
}

/// The theme colors with the chosen accent in the brand slots.
pub fn accented(colors: Colors, accent: &str, is_dark: bool) -> Colors {
    let tones = accent_tones(accent, is_dark);
    colors.with_accent(
        rgb(tones.fill).into(),
        rgb(tones.text).into(),
        rgb(tones.ink).into(),
    )
}

fn to_linear(channel: u32) -> f64 {
    let c = f64::from(channel) / 255.;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn from_linear(channel: f64) -> u32 {
    let c = channel.clamp(0., 1.);
    let v = if c <= 0.0031308 {
        12.92 * c
    } else {
        1.055 * c.powf(1. / 2.4) - 0.055
    };
    (v * 255.).round() as u32
}

/// Chroma and hue (radians) in OKLCH.
fn oklch(value: u32) -> (f64, f64) {
    let r = to_linear((value >> 16) & 255);
    let g = to_linear((value >> 8) & 255);
    let b = to_linear(value & 255);
    let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
    let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
    let a = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s;
    let bb = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s;
    (a.hypot(bb), bb.atan2(a))
}

fn oklch_to_linear(lightness: f64, chroma: f64, hue: f64) -> [f64; 3] {
    let a = chroma * hue.cos();
    let b = chroma * hue.sin();
    let l = (lightness + 0.3963377774 * a + 0.2158037573 * b).powi(3);
    let m = (lightness - 0.1055613458 * a - 0.0638541728 * b).powi(3);
    let s = (lightness - 0.0894841775 * a - 1.291485548 * b).powi(3);
    [
        4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
        -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
        -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s,
    ]
}

/// The accent darkened for the light theme, and the ink that reads on it.
fn deep_tone(value: u32) -> (u32, u32) {
    let (c, hue) = oklch(value);
    let degrees = (hue.to_degrees() + 360.) % 360.;
    let bright = (85. ..=185.).contains(&degrees);
    let lightness = if bright {
        BRIGHT_LIGHTNESS
    } else {
        DEEP_LIGHTNESS
    };
    let mut chroma = c.max(LIGHT_MIN_CHROMA);
    let mut linear = oklch_to_linear(lightness, chroma, hue);
    while !linear.iter().all(|v| (-0.0005..=1.0005).contains(v)) && chroma > 0.01 {
        chroma -= 0.004;
        linear = oklch_to_linear(lightness, chroma, hue);
    }
    let [r, g, b] = linear.map(from_linear);
    (
        r << 16 | g << 8 | b,
        if bright { DARK_INK } else { 0xffffff },
    )
}

/// The accent color picked in settings.
pub struct Accent {
    accent: String,
}

global_store!(Accent);

impl Default for Accent {
    fn default() -> Self {
        Self {
            accent: DEFAULT_ACCENT.into(),
        }
    }
}

impl Accent {
    pub(super) fn load() -> Self {
        field::<String>(&stored_map(STORAGE_KEY), "accent")
            .filter(|accent| is_accent(accent))
            .map_or_else(Self::default, |accent| Self { accent })
    }

    /// `"mono"` or `#rrggbb`.
    pub fn accent(&self) -> &str {
        &self.accent
    }

    pub fn set_accent(&mut self, accent: &str, cx: &mut impl Notify) {
        self.accent = if is_accent(accent) {
            accent
        } else {
            DEFAULT_ACCENT
        }
        .into();
        storage::save(STORAGE_KEY, &serde_json::json!({ "accent": self.accent }));
        cx.changed();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_with_the_light_of_the_dial() {
        for dark in [true, false] {
            let colors = if dark {
                Colors::dark()
            } else {
                Colors::light()
            };
            let tones = accent_tones(DEFAULT_ACCENT, dark);
            assert_eq!(colors.accent_brand, rgb(tones.fill).into());
            assert_eq!(colors.accent_brand_text, rgb(tones.text).into());
        }
    }

    #[test]
    fn mono_is_white_on_dark_and_black_on_light() {
        assert_eq!(accent_tones(MONO_ACCENT, true).fill, 0xffffff);
        assert_eq!(accent_tones(MONO_ACCENT, false).fill, 0x111111);
        let dark = accent_tones(MONO_ACCENT, true);
        assert_ne!(dark.ink, dark.fill);
    }

    #[test]
    fn tells_a_custom_color_from_the_presets() {
        assert!(is_custom_accent("#123456"));
        assert!(!is_custom_accent("#8CC8FF"));
        assert!(!is_custom_accent("mono"));
    }

    #[test]
    fn keeps_a_custom_color_on_dark_and_deepens_it_on_light() {
        assert_eq!(accent_tones("#123456", true).fill, 0x123456);
        assert_ne!(accent_tones("#123456", false).fill, 0x123456);
        assert_eq!(accent_tones("#FF4545", true).ink, DARK_INK);
        assert_eq!(accent_tones("#223344", true).ink, DARK_INK);
    }

    #[test]
    fn falls_back_to_the_default_for_a_value_that_is_not_a_color() {
        super::super::test_data_dir();
        let mut store = Accent::default();
        store.set_accent("#ABCDEF", &mut ());
        assert_eq!(store.accent(), "#ABCDEF");
        store.set_accent("banana", &mut ());
        assert_eq!(store.accent(), DEFAULT_ACCENT);
    }
}
