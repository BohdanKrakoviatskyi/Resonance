//! App state: each zustand store is an `Entity`, reached through a GPUI global.

use gpui::{App, AppContext as _, Context, Entity, Global, WindowAppearance};
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::{
    storage,
    theme::{Theme, ThemeMode},
};

const THEME_KEY: &str = "theme";

struct Handle<T>(Entity<T>);

impl<T: 'static> Global for Handle<T> {}

fn install<T: 'static>(value: T, cx: &mut App) -> Entity<T> {
    let entity = cx.new(|_| value);
    cx.set_global(Handle(entity.clone()));
    entity
}

fn handle<T: 'static>(cx: &App) -> Entity<T> {
    cx.global::<Handle<T>>().0.clone()
}

macro_rules! global_store {
    ($name:ident) => {
        impl $name {
            /// The store, after `state::init`.
            pub fn global(cx: &gpui::App) -> gpui::Entity<$name> {
                crate::state::handle(cx)
            }
        }
    };
}

/// What a store mutator needs from its context; `()` stands in for it in tests.
pub trait Notify {
    fn changed(&mut self);
}

impl<T: 'static> Notify for Context<'_, T> {
    fn changed(&mut self) {
        self.notify();
    }
}

impl Notify for () {
    fn changed(&mut self) {}
}

/// The stored object under `key`, empty when missing or not an object.
fn stored_map(key: &str) -> Map<String, Value> {
    storage::load(key).unwrap_or_default()
}

/// One field of a stored object, `None` when missing or of the wrong type.
fn field<T: DeserializeOwned>(map: &Map<String, Value>, name: &str) -> Option<T> {
    map.get(name)
        .and_then(|value| serde_json::from_value(value.clone()).ok())
}

/// The readable entries of a stored array.
fn list<T: DeserializeOwned>(map: &Map<String, Value>, name: &str) -> Vec<T> {
    let Some(Value::Array(values)) = map.get(name) else {
        return Vec::new();
    };
    values
        .iter()
        .filter_map(|value| serde_json::from_value(value.clone()).ok())
        .collect()
}

/// Now, RFC 3339 with milliseconds.
fn now_rfc3339() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

/// A random version 4 uuid.
pub fn uuid_v4() -> String {
    let mut bytes: [u8; 16] = rand::random();
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

/// Points storage at a temporary directory for the whole test run.
#[cfg(test)]
fn test_data_dir() -> std::path::PathBuf {
    static DIR: std::sync::LazyLock<std::path::PathBuf> = std::sync::LazyLock::new(|| {
        let dir = std::env::temp_dir().join(format!("resonance-state-test-{}", std::process::id()));
        // SAFETY: set once, before any test of this module reads it.
        unsafe { std::env::set_var("RESONANCE_DATA_DIR", &dir) };
        dir
    });
    DIR.clone()
}

pub mod accent_store;
pub mod account_likes;
pub mod audio_cache;
pub mod cached_tracks_store;
pub mod chosen_lyrics;
pub mod connectivity_store;
pub mod discord_link_store;
pub mod discord_settings_store;
pub mod friends_store;
pub mod hidden_store;
pub mod history;
pub mod import_match;
pub mod import_store;
pub mod library;
pub mod local;
pub mod local_library_store;
pub mod lyrics_library;
pub mod lyrics_store;
pub mod modal_store;
pub mod motion_prefs_store;
pub mod notifications_store;
pub mod overlay_settings_store;
pub mod page_backdrop;
pub mod profile;
pub mod saved;
pub mod saved_tracks_store;
pub mod search_history_store;
pub mod services;
pub mod share_store;
pub mod shortcut_matching;
pub mod shortcuts_store;
pub mod sidebar_prefs_store;
pub mod soundcloud_store;
pub mod updater_store;
pub mod wave_prefs_store;
pub mod youtube_library;
pub mod youtube_sign_in_store;

#[allow(unused_imports)]
pub use self::{
    accent_store::{Accent, accented},
    account_likes::AccountLikes,
    cached_tracks_store::{CachedTrack, CachedTracks},
    connectivity_store::{ConnectionIssue, Connectivity},
    discord_link_store::DiscordLink,
    discord_settings_store::DiscordSettings,
    friends_store::Friends,
    hidden_store::{HiddenItem, HiddenKind},
    history::{History, HistoryItem},
    import_store::Import,
    library::{Library, SavedItem, SavedKind, UserPlaylist},
    local_library_store::LocalTracks,
    lyrics_store::LyricsPrefs,
    modal_store::{Modal, Modals},
    motion_prefs_store::MotionPrefs,
    notifications_store::Notifications,
    overlay_settings_store::OverlaySettings,
    page_backdrop::PageBackdrop,
    profile::Profile,
    saved_tracks_store::SavedTracks,
    search_history_store::{SearchHistory, SearchHistoryItem},
    services::{MusicService, Services, is_liked, liked_songs},
    share_store::Share,
    shortcuts_store::Shortcuts,
    sidebar_prefs_store::SidebarPrefs,
    soundcloud_store::{SoundCloudAuth, SoundCloudStatus},
    updater_store::Updater,
    wave_prefs_store::WavePrefs,
    youtube_library::{YoutubeLibrary, YoutubeLibraryEvent},
    youtube_sign_in_store::{SignInReason, YoutubeAuth, YoutubeAuthEvent, YoutubeStatus},
};

pub fn stored_theme_mode() -> ThemeMode {
    storage::load(THEME_KEY).unwrap_or_default()
}

/// Creates every store. Call once, after the theme and the router.
pub fn init(cx: &mut App) {
    let accent = install(Accent::load(), cx);
    cx.observe(&accent, |_, cx| apply_theme(cx.window_appearance(), cx))
        .detach();
    apply_theme(cx.window_appearance(), cx);

    install(MotionPrefs::load(), cx);
    install(SidebarPrefs::load(), cx);
    install(SearchHistory::load(), cx);
    install(Modals::default(), cx);
    install(PageBackdrop::default(), cx);
    install(LyricsPrefs::load(), cx);
    install(DiscordSettings::load(), cx);
    install(DiscordLink::default(), cx);
    install(WavePrefs::load(), cx);
    install(Notifications::default(), cx);
    install(Friends::default(), cx);
    install(Share::default(), cx);
    install(Profile::load(), cx);
    install(History::load(), cx);
    install(Library::load(), cx);
    install(Import::default(), cx);

    let overlay = install(OverlaySettings::load(), cx);
    let shortcuts = install(Shortcuts::load(), cx);
    // the overlay store keeps its own copy of the toggle shortcut
    cx.observe(&shortcuts, move |shortcuts, cx| {
        let toggle = shortcuts.read(cx).toggle_overlay().to_owned();
        overlay.update(cx, |overlay, cx| overlay.mirror_shortcut(&toggle, cx));
    })
    .detach();

    connectivity_store::init(cx);
    updater_store::init(cx);
    youtube_sign_in_store::init(cx);
    soundcloud_store::init(cx);
    account_likes::init(cx);
    youtube_library::init(cx);
    services::init(cx);
    local_library_store::init(cx);
    cached_tracks_store::init(cx);
    saved_tracks_store::init(cx);
}

/// Resolves the theme again, after the system appearance or a setting changed.
pub fn apply_theme(appearance: WindowAppearance, cx: &mut App) {
    let mut theme = Theme::resolve(stored_theme_mode(), appearance);
    if let Some(accent) = cx.try_global::<Handle<Accent>>() {
        let accent = accent.0.read(cx).accent().to_owned();
        theme.colors = accented(theme.colors, &accent, theme.is_dark);
    }
    cx.set_global(theme);
    cx.refresh_windows();
}

pub fn set_theme_mode(mode: ThemeMode, appearance: WindowAppearance, cx: &mut App) {
    storage::save(THEME_KEY, &mode);
    apply_theme(appearance, cx);
}
