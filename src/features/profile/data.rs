//! The contents of the module cards, read from the local stores (`api/profileModules.ts`).

use chrono::Utc;
use gpui::{App, SharedString};

use super::stats::{self, ArtistStat};
use crate::{
    models::Track,
    state::{
        History, Library, Profile,
        history::HistoryItem,
        library::{SavedItem, SavedKind, UserPlaylist},
        profile::{MAX_PINNED_PLAYLISTS, MAX_SAVED_ALBUMS, ProfileRange},
    },
};

pub const NOW_PLAYING: &str = "now_playing";
pub const TOP_ARTISTS: &str = "top_artists";
pub const TOP_TRACKS: &str = "top_tracks";
pub const PINNED: &str = "pinned_playlists";
pub const RECENT: &str = "recent_tracks";
pub const SAVED: &str = "saved";

/// Every module, in the order a new profile deals them into its two columns.
pub const MODULES: [&str; 6] = [NOW_PLAYING, TOP_ARTISTS, TOP_TRACKS, PINNED, RECENT, SAVED];

/// Modules the person fills by hand in a picker.
pub fn is_configurable(key: &str) -> bool {
    key == PINNED || key == SAVED
}

/// Modules with a time range.
pub fn is_ranged(key: &str) -> bool {
    key == TOP_TRACKS || key == TOP_ARTISTS
}

/// The card title of a module, as an i18n key.
pub fn title_key(key: &str) -> &'static str {
    match key {
        TOP_TRACKS => "profile.top_tracks",
        TOP_ARTISTS => "profile.top_artists",
        RECENT => "profile.recent",
        PINNED => "profile.pinned_title",
        SAVED => "profile.saved_albums_title",
        _ => "profile.now_playing_title",
    }
}

/// A playlist of the pinned card or of its picker.
#[derive(Clone, Debug)]
pub struct PlaylistTile {
    pub id: String,
    pub title: SharedString,
    pub cover_url: String,
    pub tracks: usize,
    pub duration_ms: u64,
}

impl PlaylistTile {
    pub fn of(playlist: &UserPlaylist) -> Self {
        let cover_url = match &playlist.cover_path {
            Some(path) => format!("file://{}", path.display()),
            None => playlist
                .cover_urls()
                .first()
                .map_or_else(String::new, |url| (*url).to_owned()),
        };
        Self {
            id: playlist.id.clone(),
            title: playlist.title.clone().into(),
            cover_url,
            tracks: playlist.tracks.len(),
            duration_ms: playlist.duration_ms(),
        }
    }
}

/// What the cards show now.
#[derive(Clone, Default)]
pub struct Data {
    pub range: ProfileRange,
    pub top_tracks: Vec<Track>,
    pub listened_ms: u64,
    pub artists: Vec<ArtistStat>,
    pub recent: Vec<HistoryItem>,
    pub pinned: Vec<PlaylistTile>,
    pub albums: Vec<SavedItem>,
}

impl Data {
    pub fn read(cx: &App) -> Self {
        let profile = Profile::global(cx).read(cx);
        let history = History::global(cx).read(cx).items();
        let library = Library::global(cx).read(cx);
        let since = stats::range_start(profile.range, Utc::now());
        Self {
            range: profile.range,
            top_tracks: stats::top_tracks(history, since, 5),
            listened_ms: stats::listened_ms(history, since),
            artists: stats::top_artists(history, since, 5),
            recent: stats::recent(history, 5),
            pinned: profile
                .pinned_playlist_ids
                .iter()
                .filter_map(|id| library.playlist(id))
                .take(MAX_PINNED_PLAYLISTS)
                .map(PlaylistTile::of)
                .collect(),
            albums: profile
                .saved_album_ids
                .iter()
                .filter_map(|id| {
                    library
                        .saved(SavedKind::Album)
                        .iter()
                        .find(|album| &album.id == id)
                })
                .take(MAX_SAVED_ALBUMS)
                .cloned()
                .collect(),
        }
    }

    /// A card with nothing to show.
    pub fn is_empty(&self, key: &str) -> bool {
        match key {
            TOP_TRACKS => self.top_tracks.is_empty(),
            TOP_ARTISTS => self.artists.is_empty(),
            RECENT => self.recent.is_empty(),
            PINNED => self.pinned.is_empty(),
            SAVED => self.albums.is_empty(),
            _ => false,
        }
    }
}
