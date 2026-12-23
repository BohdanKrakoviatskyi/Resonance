//! The color setting: the window takes its inks from the playing cover, or keeps a picked color.

use super::{Notify, field, stored_map};
use crate::{inks::Print, storage};

const STORAGE_KEY: &str = "print_color_v1";

/// The window changes with every song.
pub const FROM_COVER: &str = "cover";
pub const MONO_ACCENT: &str = "mono";
/// Colors that stay whatever plays.
pub const ACCENT_COLORS: [&str; 7] = [
    "#C8362B", "#E08A1E", "#3F8F4F", "#1F8A8A", "#2F62C9", "#7A4FC4", "#C23C84",
];
pub const DEFAULT_ACCENT: &str = FROM_COVER;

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
    value == FROM_COVER || value == MONO_ACCENT || is_hex_color(value)
}

/// The inks of a picked color.
pub fn print_of(accent: &str) -> Print {
    if accent == MONO_ACCENT {
        Print::mono()
    } else {
        Print::of_hex(accent)
    }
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

    /// `"cover"`, `"mono"` or `#rrggbb`.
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
    fn tells_a_custom_color_from_the_presets() {
        assert!(is_custom_accent("#123456"));
        assert!(!is_custom_accent("#C8362B"));
        assert!(!is_custom_accent("mono"));
        assert!(!is_custom_accent("cover"));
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
