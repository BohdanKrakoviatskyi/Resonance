//! The contents of the module cards, read from the local stores (`api/profileModules.ts`).

use chrono::Utc;
use gpui::{App, SharedString};

use super::stats::{self, ArtistStat};
use crate::{
    innertube::account::AccountInfo,
    models::{Release, Track},
    state::{
        History, Library, Profile, Services, YoutubeLibrary,
        history::HistoryItem,
        library::{SavedItem, SavedKind, UserPlaylist, is_personal_youtube_system_playlist},
        profile::{MAX_PINNED_PLAYLISTS, MAX_SAVED_ALBUMS, ProfileRange},
        services::MusicService,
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

/// Whose profile the card shows: the signed-in YouTube Music account, or the one kept here.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Identity {
    pub name: String,
    pub username: String,
    pub avatar: Option<String>,
    pub on_youtube: bool,
}

impl Identity {
    /// The account's own name, handle and picture; the stored profile when there is no account.
    pub fn resolve(account: Option<&AccountInfo>, profile: &Profile) -> Self {
        match account.filter(|account| !account.name.trim().is_empty()) {
            Some(account) => Self {
                name: account.name.trim().to_owned(),
                username: account
                    .handle
                    .as_deref()
                    .map(|handle| handle.trim().trim_start_matches('@').to_owned())
                    .unwrap_or_default(),
                avatar: account.avatar_url.clone(),
                on_youtube: true,
            },
            None => Self {
                name: profile.display_name.clone(),
                username: profile.username.clone(),
                avatar: profile
                    .avatar_path
                    .as_deref()
                    .map(|path| format!("file://{}", path.display())),
                on_youtube: false,
            },
        }
    }
}

/// The signed-in YouTube Music account, when that is the service the app shows. Somebody who
/// listens on SoundCloud keeps the profile this computer has.
pub fn account<'a>(youtube: &'a YoutubeLibrary, service: MusicService) -> Option<&'a AccountInfo> {
    (service == MusicService::Youtube)
        .then(|| youtube.profile())
        .flatten()
}

/// The playlists of an account, without the ones YouTube keeps for every listener.
pub fn account_playlists(playlists: &[Release]) -> usize {
    playlists
        .iter()
        .filter(|playlist| !is_personal_youtube_system_playlist(&playlist.id))
        .count()
}

/// What the cards show now.
#[derive(Clone, Default)]
pub struct Data {
    pub range: ProfileRange,
    pub top_tracks: Vec<Track>,
    pub listened_ms: u64,
    pub plays: usize,
    pub artists: Vec<ArtistStat>,
    pub recent: Vec<HistoryItem>,
    pub pinned: Vec<PlaylistTile>,
    pub albums: Vec<SavedItem>,
    /// Liked songs and playlists of the account, or of the library kept here.
    pub liked: usize,
    pub playlists: usize,
    pub saved_albums: usize,
}

impl Data {
    pub fn read(cx: &App) -> Self {
        let profile = Profile::global(cx).read(cx);
        let history = History::global(cx).read(cx).items();
        let library = Library::global(cx).read(cx);
        let youtube = YoutubeLibrary::global(cx).read(cx);
        let since = stats::range_start(profile.range, Utc::now());
        let account = account(&youtube, Services::global(cx).read(cx).current(cx));
        let (liked, playlists) = match account {
            Some(_) => (
                youtube.liked().len(),
                account_playlists(youtube.playlists()),
            ),
            None => (library.liked().len(), library.playlists().len()),
        };
        Self {
            range: profile.range,
            top_tracks: stats::top_tracks(history, since, 5),
            listened_ms: stats::listened_ms(history, since),
            plays: stats::plays(history, since),
            artists: stats::top_artists(history, since, 5),
            recent: stats::recent(history, 5),
            liked,
            playlists,
            saved_albums: library.saved(SavedKind::Album).len(),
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

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn person(name: &str, handle: Option<&str>) -> AccountInfo {
        AccountInfo {
            name: name.into(),
            handle: handle.map(str::to_owned),
            avatar_url: Some("https://example.com/avatar.jpg".into()),
            ..Default::default()
        }
    }

    fn playlist(id: &str) -> Release {
        Release {
            id: id.into(),
            title: id.into(),
            ..Default::default()
        }
    }

    fn kept_here() -> Profile {
        Profile {
            display_name: "Local".into(),
            username: "local".into(),
            avatar_path: Some(PathBuf::from("/tmp/me.png")),
            ..Default::default()
        }
    }

    #[test]
    fn shows_the_account_of_the_person_signed_in() {
        let identity = Identity::resolve(Some(&person("Mira", Some("@mira_k"))), &kept_here());
        assert_eq!(identity.name, "Mira");
        assert_eq!(identity.username, "mira_k");
        assert_eq!(
            identity.avatar.as_deref(),
            Some("https://example.com/avatar.jpg")
        );
        assert!(identity.on_youtube);
    }

    #[test]
    fn an_account_without_a_handle_keeps_its_name_and_picture() {
        let identity = Identity::resolve(Some(&person("Mira", None)), &kept_here());
        assert_eq!(identity.name, "Mira");
        assert_eq!(identity.username, "");
        assert!(identity.avatar.is_some());
        assert!(identity.on_youtube);
    }

    #[test]
    fn keeps_the_profile_kept_here_without_an_account() {
        let identity = Identity::resolve(None, &kept_here());
        assert_eq!(identity.name, "Local");
        assert_eq!(identity.username, "local");
        assert_eq!(identity.avatar.as_deref(), Some("file:///tmp/me.png"));
        assert!(!identity.on_youtube);
    }

    #[test]
    fn the_account_counts_only_while_youtube_is_shown() {
        let mut youtube = YoutubeLibrary::default();
        youtube.with_account_for_tests(person("Mira", Some("@mira_k")), Vec::new(), Vec::new());
        assert!(account(&youtube, MusicService::Youtube).is_some());
        assert!(account(&youtube, MusicService::SoundCloud).is_none());
    }

    #[test]
    fn counts_only_the_playlists_of_the_person() {
        let playlists = [
            playlist("PL1"),
            playlist("LM"),
            playlist("VLSE"),
            playlist("WL"),
            playlist("PL2"),
        ];
        assert_eq!(account_playlists(&playlists), 2);
    }
}
