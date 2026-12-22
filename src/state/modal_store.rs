//! Port of `library/store/modalStore.ts`, plus the other app-wide dialogs.

use super::{Notify, library::SavedKind, share_store::SharedItem};
use crate::models::Track;

#[derive(Clone, Debug, PartialEq)]
pub struct LibraryItemDetail {
    pub id: String,
    pub title: String,
    pub cover_url: String,
    pub kind: SavedKind,
    pub subtitle: Option<String>,
    pub total_tracks: Option<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AlbumDetail {
    pub id: String,
    pub title: String,
    pub artists: String,
    pub cover_url: String,
    pub tracks: Vec<Track>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RemoveLibraryDetail {
    pub id: String,
    pub title: String,
    pub cover_url: String,
    pub kind: SavedKind,
    pub subtitle: Option<String>,
    pub is_owned: Option<bool>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RemovePlaylistDetail {
    pub track_id: String,
    pub playlist_item_id: Option<String>,
    pub track_title: String,
    pub track_artists: String,
    pub track_cover_url: String,
    pub playlist_id: Option<String>,
    pub playlist_title: Option<String>,
}

/// The one dialog on screen. Search and settings are separate flags.
#[derive(Clone, Debug, PartialEq)]
pub enum Modal {
    AddToLibrary(LibraryItemDetail),
    /// Exactly one of `track` and `album` is set.
    AddToPlaylist {
        track: Option<Track>,
        album: Option<AlbumDetail>,
    },
    CreatePlaylist {
        initial_url: String,
        pending_track: Option<Track>,
        pending_album: Option<AlbumDetail>,
    },
    RemoveFromLibrary(RemoveLibraryDetail),
    RemoveFromPlaylist(RemovePlaylistDetail),
    /// The review items live in the `Import` store.
    ImportReview {
        job_id: String,
    },
    WaveSettings,
    Friends,
    Share(SharedItem),
    Update,
    Stats,
    LyricsReport(Track),
    LyricsSearch(Track),
}

/// Which dialogs and drawers are open.
#[derive(Default)]
pub struct Modals {
    pub open: Option<Modal>,
    pub search_open: bool,
    pub settings_open: bool,
    pub right_drawer_open: bool,
    pub profile_open: bool,
}

global_store!(Modals);

impl Modals {
    pub fn show(&mut self, modal: Modal, cx: &mut impl Notify) {
        self.open = Some(modal);
        cx.changed();
    }

    /// Closes the dialog of `open`.
    pub fn close(&mut self, cx: &mut impl Notify) {
        self.open = None;
        cx.changed();
    }

    pub fn open_add_to_library(&mut self, item: LibraryItemDetail, cx: &mut impl Notify) {
        self.show(Modal::AddToLibrary(item), cx);
    }

    pub fn open_add_to_playlist(&mut self, track: Track, cx: &mut impl Notify) {
        self.show(
            Modal::AddToPlaylist {
                track: Some(track),
                album: None,
            },
            cx,
        );
    }

    pub fn open_add_album_to_playlist(&mut self, album: AlbumDetail, cx: &mut impl Notify) {
        self.show(
            Modal::AddToPlaylist {
                track: None,
                album: Some(album),
            },
            cx,
        );
    }

    pub fn open_create_playlist(
        &mut self,
        initial_url: impl Into<String>,
        pending_track: Option<Track>,
        pending_album: Option<AlbumDetail>,
        cx: &mut impl Notify,
    ) {
        let initial_url = initial_url.into();
        self.show(
            Modal::CreatePlaylist {
                initial_url,
                pending_track,
                pending_album,
            },
            cx,
        );
    }

    pub fn open_search(&mut self, cx: &mut impl Notify) {
        self.set_search_open(true, cx);
    }

    pub fn close_search(&mut self, cx: &mut impl Notify) {
        self.set_search_open(false, cx);
    }

    pub fn toggle_search(&mut self, cx: &mut impl Notify) {
        self.set_search_open(!self.search_open, cx);
    }

    fn set_search_open(&mut self, open: bool, cx: &mut impl Notify) {
        self.search_open = open;
        cx.changed();
    }

    pub fn open_settings(&mut self, cx: &mut impl Notify) {
        self.set_settings_open(true, cx);
    }

    pub fn close_settings(&mut self, cx: &mut impl Notify) {
        self.set_settings_open(false, cx);
    }

    pub fn toggle_settings(&mut self, cx: &mut impl Notify) {
        self.set_settings_open(!self.settings_open, cx);
    }

    fn set_settings_open(&mut self, open: bool, cx: &mut impl Notify) {
        self.settings_open = open;
        cx.changed();
    }

    pub fn set_right_drawer_open(&mut self, open: bool, cx: &mut impl Notify) {
        self.right_drawer_open = open;
        cx.changed();
    }

    pub fn toggle_right_drawer(&mut self, cx: &mut impl Notify) {
        self.set_right_drawer_open(!self.right_drawer_open, cx);
    }

    pub fn set_profile_open(&mut self, open: bool, cx: &mut impl Notify) {
        self.profile_open = open;
        cx.changed();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn album() -> AlbumDetail {
        AlbumDetail {
            id: "MPREb_x".into(),
            title: "Album".into(),
            artists: "Artist".into(),
            cover_url: "https://example.test/cover.jpg".into(),
            tracks: Vec::new(),
        }
    }

    #[test]
    fn opens_the_playlist_picker_for_a_whole_album_and_clears_it() {
        let mut modals = Modals::default();
        modals.open_add_album_to_playlist(album(), &mut ());
        assert_eq!(
            modals.open,
            Some(Modal::AddToPlaylist {
                track: None,
                album: Some(album())
            })
        );
        modals.close(&mut ());
        assert_eq!(modals.open, None);
    }

    #[test]
    fn carries_the_album_into_the_new_playlist_dialog() {
        let mut modals = Modals::default();
        modals.open_create_playlist("", None, Some(album()), &mut ());
        assert!(matches!(
            modals.open,
            Some(Modal::CreatePlaylist {
                pending_album: Some(_),
                ..
            })
        ));
    }
}
