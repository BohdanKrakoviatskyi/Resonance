//! Port of `overlay/store/overlaySettingsStore.ts`.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::{Notify, field, shortcut_matching::normalize_shortcut_to_english, stored_map};
use crate::storage;

const STORAGE_KEY: &str = "resonance_overlay_settings_v1";
const DEFAULT_SHORTCUT: &str = "Alt+Shift+O";

// the `Top*` prefix is the shared corner family; renaming the public variants is not worth it
#[allow(clippy::enum_variant_names)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum OverlayPosition {
    TopLeft,
    #[default]
    TopCenter,
    TopRight,
}

/// The values of the store.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlayValues {
    pub enabled: bool,
    pub position: OverlayPosition,
    pub shortcut: String,
    pub auto_show_on_minimize: bool,
    pub always_on_top: bool,
    pub auto_show_on_blur: bool,
    pub remember_position: bool,
    /// The lyrics tray under the overlay card.
    pub show_lyrics: bool,
    pub open_main_on_double_click: bool,
    /// The pixel mascot easter egg.
    pub mascot: bool,
    pub mascot_unlocked: bool,
}

impl OverlayValues {
    fn from_stored(saved: &Map<String, Value>) -> Self {
        let flag = |name, default| field(saved, name).unwrap_or(default);
        let shortcut = field::<String>(saved, "shortcut")
            .map(|raw| normalize_shortcut_to_english(&raw))
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| DEFAULT_SHORTCUT.into());
        Self {
            enabled: flag("enabled", true),
            position: field(saved, "position").unwrap_or_default(),
            shortcut,
            auto_show_on_minimize: flag("autoShowOnMinimize", true),
            always_on_top: flag("alwaysOnTop", true),
            auto_show_on_blur: flag("autoShowOnBlur", false),
            remember_position: flag("rememberPosition", false),
            show_lyrics: flag("showLyrics", true),
            open_main_on_double_click: flag("openMainOnDoubleClick", true),
            mascot: flag("mascot", false),
            mascot_unlocked: flag("mascotUnlocked", false),
        }
    }
}

/// Settings of the miniplayer overlay.
pub struct OverlaySettings {
    values: OverlayValues,
}

global_store!(OverlaySettings);

impl OverlaySettings {
    pub(super) fn load() -> Self {
        Self {
            values: OverlayValues::from_stored(&stored_map(STORAGE_KEY)),
        }
    }

    pub fn values(&self) -> &OverlayValues {
        &self.values
    }

    /// Changes any of the values and saves; the shortcut is normalized.
    pub fn update_values(&mut self, change: impl FnOnce(&mut OverlayValues), cx: &mut impl Notify) {
        change(&mut self.values);
        let shortcut = normalize_shortcut_to_english(&self.values.shortcut);
        self.values.shortcut = if shortcut.is_empty() {
            DEFAULT_SHORTCUT.into()
        } else {
            shortcut
        };
        storage::save(STORAGE_KEY, &self.values);
        cx.changed();
    }

    pub fn unlock_mascot(&mut self, cx: &mut impl Notify) {
        self.update_values(|values| values.mascot_unlocked = true, cx);
    }

    pub(super) fn mirror_shortcut(&mut self, shortcut: &str, cx: &mut impl Notify) {
        if self.values.shortcut != shortcut {
            self.update_values(|values| values.shortcut = shortcut.into(), cx);
        }
    }
}
