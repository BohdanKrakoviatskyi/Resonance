//! The tabs, their groups and what the sidebar search looks through (`SettingsModal.tsx`).

use super::controls::matches_search;

/// A page of the settings window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabId {
    Account,
    Playback,
    Lyrics,
    Shortcuts,
    Overlay,
    Discord,
    Youtube,
    Appearance,
    Storage,
    About,
}

/// The sidebar groups: the key under `settings.groups` and its tabs.
pub const TAB_GROUPS: [(&str, &[TabId]); 5] = [
    ("settings.groups.account", &[TabId::Account]),
    (
        "settings.groups.player",
        &[TabId::Playback, TabId::Lyrics, TabId::Shortcuts],
    ),
    (
        "settings.groups.interface",
        &[TabId::Appearance, TabId::Overlay],
    ),
    (
        "settings.groups.integrations",
        &[TabId::Youtube, TabId::Discord],
    ),
    (
        "settings.groups.application",
        &[TabId::Storage, TabId::About],
    ),
];

impl TabId {
    /// The key of the name in the sidebar and the page header.
    pub fn label_key(self) -> &'static str {
        match self {
            Self::Account => "settings.tabs.account",
            Self::Playback => "settings.tabs.playback",
            Self::Lyrics => "player.lyrics",
            Self::Shortcuts => "settings.tabs.shortcuts",
            Self::Overlay => "settings.tabs.overlay",
            Self::Discord => "settings.tabs.discord",
            Self::Youtube => "settings.tabs.youtube",
            Self::Appearance => "settings.tabs.appearance",
            Self::Storage => "settings.tabs.storage",
            Self::About => "settings.tabs.about",
        }
    }

    /// The key of the line under the page title.
    pub fn description_key(self) -> &'static str {
        match self {
            Self::Account => "settings.account.description",
            Self::Playback => "settings.playback.description",
            Self::Lyrics => "recognition.description",
            Self::Shortcuts => "settings.shortcuts.description",
            Self::Overlay => "settings.overlay.description",
            Self::Discord => "settings.discord.description",
            Self::Youtube => "settings.youtube.description",
            Self::Appearance => "settings.theme.description",
            Self::Storage => "settings.storage.description",
            Self::About => "settings.about.tagline",
        }
    }

    /// The sidebar icon.
    pub fn icon(self) -> &'static str {
        match self {
            Self::Account => "icons/mingcute/user3-fill.svg",
            Self::Playback => "icons/solar/play.svg",
            Self::Lyrics => "icons/mingcute/mic-line.svg",
            Self::Shortcuts => "icons/mingcute/keyboard-fill.svg",
            Self::Overlay => "icons/solar/widget5.svg",
            Self::Discord => "icons/mingcute/discord-fill.svg",
            Self::Youtube => "icons/mingcute/youtube-fill.svg",
            Self::Appearance => "icons/solar/palette.svg",
            Self::Storage => "icons/solar/database.svg",
            Self::About => "icons/solar/info-circle.svg",
        }
    }

    /// Whether the tab or one of its settings answers the search, in any language.
    pub fn matches(self, query: &str) -> bool {
        // the sidebar searches Appearance by the title of its theme setting
        let label = match self {
            Self::Appearance => "settings.theme.title",
            other => other.label_key(),
        };
        matches_search(query, &[], &[label, self.description_key()])
            || SETTING_ITEMS
                .iter()
                .filter(|item| item.0 == self)
                .any(|item| matches_search(query, &[], item.1))
    }
}

/// The settings of each tab the search can find: title and description keys.
const SETTING_ITEMS: &[(TabId, &[&str])] = &[
    (TabId::Account, &["settings.account.email.title"]),
    (
        TabId::Account,
        &[
            "sign_in_window.service_title",
            "sign_in_window.service_description",
        ],
    ),
    (TabId::Account, &["settings.account.password.title"]),
    (TabId::Account, &["settings.account.devices.title"]),
    (TabId::Appearance, &["settings.sidebar.title"]),
    (
        TabId::Appearance,
        &[
            "settings.sidebar.show_cached.title",
            "settings.sidebar.show_cached.description",
        ],
    ),
    (
        TabId::Appearance,
        &[
            "settings.sidebar.show_local.title",
            "settings.sidebar.show_local.description",
        ],
    ),
    (
        TabId::Appearance,
        &[
            "settings.sidebar.pinned_only.title",
            "settings.sidebar.pinned_only.description",
        ],
    ),
    (TabId::Account, &["settings.account.methods.title"]),
    (TabId::Account, &["settings.account.delete.title"]),
    (
        TabId::Playback,
        &[
            "settings.autoplay_similar.title",
            "settings.autoplay_similar.description",
        ],
    ),
    (
        TabId::Playback,
        &[
            "settings.track_double_click.title",
            "settings.track_double_click.description",
        ],
    ),
    (
        TabId::Playback,
        &[
            "settings.default_playback_context.title",
            "settings.default_playback_context.description",
        ],
    ),
    (
        TabId::Playback,
        &[
            "settings.audio.pause_on_device_change.title",
            "settings.audio.pause_on_device_change.description",
        ],
    ),
    (TabId::Lyrics, &["recognition.title"]),
    (
        TabId::Lyrics,
        &["recognition.auto", "recognition.auto_hint"],
    ),
    (TabId::Lyrics, &["recognition.load"]),
    (
        TabId::Lyrics,
        &["recognition.language", "recognition.language_hint"],
    ),
    (TabId::Lyrics, &["recognition.model", "recognition.models"]),
    (
        TabId::Shortcuts,
        &[
            "settings.shortcuts.main_app_section",
            "settings.shortcuts.main_app_desc",
        ],
    ),
    (
        TabId::Shortcuts,
        &[
            "settings.shortcuts.miniplayer_section",
            "settings.shortcuts.miniplayer_desc",
        ],
    ),
    (
        TabId::Shortcuts,
        &[
            "settings.shortcuts.play_pause",
            "settings.shortcuts.play_pause_desc",
        ],
    ),
    (
        TabId::Shortcuts,
        &[
            "settings.shortcuts.next_track",
            "settings.shortcuts.next_track_desc",
        ],
    ),
    (
        TabId::Shortcuts,
        &[
            "settings.shortcuts.prev_track",
            "settings.shortcuts.prev_track_desc",
        ],
    ),
    (
        TabId::Shortcuts,
        &[
            "settings.shortcuts.like_track",
            "settings.shortcuts.like_track_desc",
        ],
    ),
    (
        TabId::Overlay,
        &[
            "settings.overlay.position.title",
            "settings.overlay.position.description",
        ],
    ),
    (
        TabId::Overlay,
        &[
            "settings.overlay.show_lyrics.title",
            "settings.overlay.show_lyrics.description",
        ],
    ),
    (
        TabId::Overlay,
        &[
            "settings.overlay.auto_show_on_minimize.title",
            "settings.overlay.auto_show_on_minimize.description",
        ],
    ),
    (
        TabId::Overlay,
        &[
            "settings.overlay.always_on_top.title",
            "settings.overlay.always_on_top.description",
        ],
    ),
    (
        TabId::Discord,
        &[
            "settings.discord.enable.title",
            "settings.discord.enable.description",
        ],
    ),
    (
        TabId::Discord,
        &[
            "settings.discord.show_timeline.title",
            "settings.discord.show_timeline.description",
        ],
    ),
    (
        TabId::Discord,
        &[
            "settings.discord.show_artwork.title",
            "settings.discord.show_artwork.description",
        ],
    ),
    (
        TabId::Discord,
        &[
            "settings.discord.show_artist_image.title",
            "settings.discord.show_artist_image.description",
        ],
    ),
    (
        TabId::Discord,
        &[
            "settings.discord.show_paused.title",
            "settings.discord.show_paused.description",
        ],
    ),
    (
        TabId::Discord,
        &[
            "settings.discord.show_button.title",
            "settings.discord.show_button.description",
        ],
    ),
    (
        TabId::Discord,
        &[
            "settings.discord.show_download_button.title",
            "settings.discord.show_download_button.description",
        ],
    ),
    (
        TabId::Youtube,
        &[
            "settings.youtube.account_playback.title",
            "settings.youtube.account_playback.description",
        ],
    ),
    (
        TabId::Youtube,
        &[
            "settings.youtube.prompt_sign_in.title",
            "settings.youtube.prompt_sign_in.description",
        ],
    ),
    (
        TabId::Youtube,
        &[
            "settings.youtube.sync_library.title",
            "settings.youtube.sync_library.description",
        ],
    ),
    (
        TabId::Youtube,
        &[
            "settings.youtube.sign_out_with_resonance.title",
            "settings.youtube.sign_out_with_resonance.description",
        ],
    ),
    (
        TabId::Appearance,
        &["settings.language.label", "settings.language.description"],
    ),
    (
        TabId::Appearance,
        &["settings.theme.title", "settings.theme.description"],
    ),
    (
        TabId::Storage,
        &["settings.storage.title", "settings.storage.description"],
    ),
    (TabId::Storage, &["settings.storage.usage_title"]),
    (
        TabId::Storage,
        &[
            "settings.storage.open_folder",
            "settings.storage.open_folder_description",
        ],
    ),
    (
        TabId::Storage,
        &[
            "settings.storage.sign_out_choice",
            "settings.storage.sign_out_choice_ask",
        ],
    ),
    (TabId::Storage, &["settings.storage.downloads_title"]),
    (TabId::Storage, &["settings.storage.categories.liked"]),
    (TabId::Storage, &["settings.storage.categories.local"]),
    (TabId::Storage, &["settings.storage.categories.shared"]),
    (TabId::Storage, &["settings.storage.downloads_limit"]),
    (
        TabId::Storage,
        &[
            "settings.storage.cache_row_title",
            "settings.storage.cache_row_desc",
        ],
    ),
    (TabId::Storage, &["settings.storage.cache_limit"]),
    (
        TabId::Storage,
        &[
            "settings.storage.cached_in_library",
            "settings.storage.cached_in_library_desc",
        ],
    ),
    (
        TabId::About,
        &["settings.about.app", "common.app.version"],
    ),
    (TabId::About, &["settings.notifications.test_button"]),
];

#[cfg(test)]
mod tests {
    use super::TabId;

    #[test]
    fn finds_tabs_in_any_language() {
        assert!(TabId::Appearance.matches("язык"));
        assert!(TabId::Appearance.matches("language"));
        assert!(!TabId::About.matches("zzzz"));
    }
}
