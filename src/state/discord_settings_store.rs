//! Port of `discord/store/discordSettingsStore.ts`.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::{Notify, field, stored_map};
use crate::storage;

const STORAGE_KEY: &str = "resonance_discord_settings_v1";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StatusDisplayType {
    #[default]
    Artist,
    Title,
    ArtistTitle,
    TitleArtist,
    App,
}

/// The Rich Presence settings.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscordValues {
    pub enabled: bool,
    pub status_display_type: StatusDisplayType,
    pub show_artwork: bool,
    pub show_artist_small_image: bool,
    pub show_time: bool,
    pub show_paused: bool,
    pub show_button: bool,
    pub show_download_button: bool,
    pub show_profile_link: bool,
    pub show_idle: bool,
}

impl DiscordValues {
    fn from_stored(saved: &Map<String, Value>) -> Self {
        let flag = |name, default| field(saved, name).unwrap_or(default);
        let mut values = Self {
            enabled: flag("enabled", true),
            status_display_type: field(saved, "statusDisplayType").unwrap_or_default(),
            show_artwork: flag("showArtwork", true),
            show_artist_small_image: flag("showArtistSmallImage", true),
            show_time: flag("showTime", true),
            show_paused: flag("showPaused", true),
            show_button: flag("showButton", true),
            show_download_button: flag("showDownloadButton", true),
            show_profile_link: flag("showProfileLink", false),
            show_idle: flag("showIdle", true),
        };
        // Discord shows two buttons at most
        if values.show_button && values.show_profile_link && values.show_download_button {
            values.show_download_button = false;
        }
        values
    }
}

/// Discord Rich Presence settings.
pub struct DiscordSettings {
    values: DiscordValues,
}

global_store!(DiscordSettings);

impl DiscordSettings {
    pub(super) fn load() -> Self {
        Self {
            values: DiscordValues::from_stored(&stored_map(STORAGE_KEY)),
        }
    }

    pub fn values(&self) -> &DiscordValues {
        &self.values
    }

    /// Changes any of the values and saves.
    pub fn update_values(&mut self, change: impl FnOnce(&mut DiscordValues), cx: &mut impl Notify) {
        change(&mut self.values);
        storage::save(STORAGE_KEY, &self.values);
        cx.changed();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repairs_bad_values() {
        let saved = serde_json::json!({
            "enabled": "yes", "statusDisplayType": "nope", "showProfileLink": true
        });
        let values = DiscordValues::from_stored(saved.as_object().unwrap());
        assert!(values.enabled);
        assert_eq!(values.status_display_type, StatusDisplayType::Artist);
        assert!(!values.show_download_button);
    }
}
