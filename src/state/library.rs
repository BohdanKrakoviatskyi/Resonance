//! The local library: what `shared/api/endpoints/{library,playlists}.ts` kept on the Liner
//! server, with the rules of `library/hooks/*`.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use gpui::{AppContext as _, Context, EventEmitter};
use serde::{Deserialize, Serialize};

use super::{Notify, hidden_store::HiddenItem, list, now_rfc3339, stored_map, uuid_v4};
use crate::{models::Track, storage};

const STORAGE_KEY: &str = "liner_library_v1";
/// The longest title and description the importer sends.
pub const TITLE_MAX: usize = 200;
pub const DESCRIPTION_MAX: usize = 2000;
/// Entries a playlist holds.
pub const PLAYLIST_ITEM_LIMIT: usize = 10_000;
const COVER_SIDE: u32 = 1024;
const COVER_MAX_BYTES: u64 = 40 * 1024 * 1024;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct UserPlaylist {
    pub id: String,
    pub title: String,
    pub description: Option<String>,
    pub cover_path: Option<PathBuf>,
    pub tracks: Vec<Track>,
    /// RFC 3339.
    pub created_at: String,
    /// RFC 3339.
    pub updated_at: String,
}

impl UserPlaylist {
    pub fn duration_ms(&self) -> u64 {
        self.tracks.iter().map(|track| track.duration_ms).sum()
    }

    /// Up to four different track covers, for the collage.
    pub fn cover_urls(&self) -> Vec<&str> {
        let mut urls = Vec::new();
        for url in self.tracks.iter().map(Track::cover_url) {
            if !url.is_empty() && !urls.contains(&url) {
                urls.push(url);
                if urls.len() == 4 {
                    break;
                }
            }
        }
        urls
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SavedKind {
    #[default]
    Album,
    Artist,
    Playlist,
}

/// A saved album, artist or catalog playlist.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SavedItem {
    pub id: String,
    pub kind: SavedKind,
    pub title: String,
    pub subtitle: Option<String>,
    pub cover_url: String,
    pub track_count: Option<u32>,
    pub added_at: String,
}

/// What an append did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AddResult {
    pub added: usize,
    pub duplicates: usize,
    pub rejected: usize,
    pub over_limit: usize,
}

/// Why a picked playlist cover was refused; `key` is the i18n key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CoverError {
    Animated,
    Type,
    TooBig,
    Failed,
}

impl CoverError {
    pub fn key(self) -> &'static str {
        match self {
            Self::Animated => "playlist.cover.errors.image_animated",
            Self::Type => "playlist.cover.errors.image_type",
            Self::TooBig => "playlist.cover.errors.image_too_big",
            Self::Failed => "playlist.cover.errors.failed",
        }
    }
}

/// Answers to `set_playlist_cover`.
#[derive(Clone, Debug, PartialEq)]
pub enum LibraryEvent {
    CoverUpdated(String),
    CoverRemoved(String),
    CoverFailed(CoverError),
}

/// `LM`, `LL`, `WL`, `SE`, `SS`: playlists of a YouTube account, never saved.
pub fn is_personal_youtube_system_playlist(id: &str) -> bool {
    let id = id.trim().to_ascii_uppercase();
    let id = id.strip_prefix("VL").unwrap_or(&id);
    matches!(id, "LM" | "LL" | "WL" | "SE" | "SS")
}

#[derive(Default, Serialize)]
pub(super) struct LibraryData {
    pub(super) playlists: Vec<UserPlaylist>,
    liked: Vec<Track>,
    albums: Vec<SavedItem>,
    artists: Vec<SavedItem>,
    saved_playlists: Vec<SavedItem>,
    pub(super) hidden: Vec<HiddenItem>,
}

/// Likes, playlists, saved releases and hidden items.
#[derive(Default)]
pub struct Library {
    pub(super) data: LibraryData,
    liked_ids: HashSet<String>,
}

global_store!(Library);

impl EventEmitter<LibraryEvent> for Library {}

fn cut(text: &str, max: usize) -> String {
    text.trim().chars().take(max).collect()
}

fn description(text: Option<&str>) -> Option<String> {
    text.map(|text| cut(text, DESCRIPTION_MAX))
        .filter(|text| !text.is_empty())
}

fn write_cover(source: &Path) -> Result<PathBuf, CoverError> {
    let extension = source
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    match extension.as_str() {
        "gif" => return Err(CoverError::Animated),
        "png" | "jpg" | "jpeg" | "webp" => {}
        _ => return Err(CoverError::Type),
    }
    let meta = std::fs::metadata(source).map_err(|_| CoverError::Failed)?;
    if meta.len() > COVER_MAX_BYTES {
        return Err(CoverError::TooBig);
    }
    let bytes = std::fs::read(source).map_err(|_| CoverError::Failed)?;
    let image = image::load_from_memory(&bytes).map_err(|_| CoverError::Type)?;
    let side = image.width().min(image.height());
    let square = image
        .crop_imm(
            (image.width() - side) / 2,
            (image.height() - side) / 2,
            side,
            side,
        )
        .thumbnail(COVER_SIDE, COVER_SIDE)
        .to_rgb8();
    let dir = storage::data_dir().join("covers");
    std::fs::create_dir_all(&dir).map_err(|_| CoverError::Failed)?;
    let path = dir.join(format!("{}.jpg", uuid_v4()));
    square.save(&path).map_err(|_| CoverError::Failed)?;
    Ok(path)
}

fn delete_cover(path: Option<PathBuf>) {
    if let Some(path) = path
        && let Err(error) = std::fs::remove_file(&path)
    {
        log::warn!("playlist cover: {error}");
    }
}

impl Library {
    pub(super) fn load() -> Self {
        let saved = stored_map(STORAGE_KEY);
        let data = LibraryData {
            playlists: list(&saved, "playlists"),
            liked: list(&saved, "liked"),
            albums: list(&saved, "albums"),
            artists: list(&saved, "artists"),
            saved_playlists: list(&saved, "saved_playlists"),
            hidden: list(&saved, "hidden"),
        };
        let liked_ids = data.liked.iter().map(|track| track.id.clone()).collect();
        Self { data, liked_ids }
    }

    pub(super) fn save(&self, cx: &mut impl Notify) {
        storage::save(STORAGE_KEY, &self.data);
        cx.changed();
    }

    pub fn playlists(&self) -> &[UserPlaylist] {
        &self.data.playlists
    }

    pub fn playlist(&self, id: &str) -> Option<&UserPlaylist> {
        self.data
            .playlists
            .iter()
            .find(|playlist| playlist.id == id)
    }

    /// Newest first.
    pub fn liked(&self) -> &[Track] {
        &self.data.liked
    }

    pub fn is_liked(&self, id: &str) -> bool {
        self.liked_ids.contains(id)
    }

    /// Returns whether the track is liked now. Files on this device cannot be liked.
    pub fn toggle_like(&mut self, track: Track, cx: &mut impl Notify) -> bool {
        let id = track.id.clone();
        self.set_liked(track, !self.is_liked(&id), cx);
        self.is_liked(&id)
    }

    pub fn set_liked(&mut self, mut track: Track, liked: bool, cx: &mut impl Notify) {
        if track.is_local() || track.id.is_empty() || self.is_liked(&track.id) == liked {
            return;
        }
        if liked {
            track.playlist_item_id = None;
            track.added_at = Some(now_rfc3339());
            self.liked_ids.insert(track.id.clone());
            self.data.liked.insert(0, track);
        } else {
            self.liked_ids.remove(&track.id);
            self.data.liked.retain(|other| other.id != track.id);
        }
        self.save(cx);
    }

    /// Likes many tracks with one save; the last one ends up on top. Returns how many were new.
    pub fn like_all(&mut self, tracks: &[Track], cx: &mut impl Notify) -> usize {
        let now = now_rfc3339();
        let mut fresh = Vec::new();
        for track in tracks {
            if track.is_local() || track.id.is_empty() || !self.liked_ids.insert(track.id.clone()) {
                continue;
            }
            fresh.push(Track {
                playlist_item_id: None,
                added_at: Some(now.clone()),
                ..track.clone()
            });
        }
        let count = fresh.len();
        if count > 0 {
            self.data.liked.splice(0..0, fresh.into_iter().rev());
            self.save(cx);
        }
        count
    }

    /// Returns the new playlist's id.
    pub fn create_playlist(
        &mut self,
        title: &str,
        text: Option<&str>,
        cx: &mut impl Notify,
    ) -> String {
        let id = uuid_v4();
        let now = now_rfc3339();
        let title = cut(title, TITLE_MAX);
        self.data.playlists.insert(
            0,
            UserPlaylist {
                id: id.clone(),
                title: if title.is_empty() {
                    crate::i18n::t("common.playlist_name").to_string()
                } else {
                    title
                },
                description: description(text),
                cover_path: None,
                tracks: Vec::new(),
                created_at: now.clone(),
                updated_at: now,
            },
        );
        self.save(cx);
        id
    }

    fn change(
        &mut self,
        id: &str,
        cx: &mut impl Notify,
        change: impl FnOnce(&mut UserPlaylist) -> bool,
    ) {
        let Some(playlist) = self.data.playlists.iter_mut().find(|p| p.id == id) else {
            return;
        };
        if change(playlist) {
            playlist.updated_at = now_rfc3339();
            self.save(cx);
        }
    }

    /// An empty title keeps the old one.
    pub fn update_playlist(
        &mut self,
        id: &str,
        title: &str,
        text: Option<&str>,
        cx: &mut impl Notify,
    ) {
        self.change(id, cx, |playlist| {
            let title = cut(title, TITLE_MAX);
            if !title.is_empty() {
                playlist.title = title;
            }
            playlist.description = description(text);
            true
        });
    }

    /// Crops the picked image to a square off the UI thread; answers with a `LibraryEvent`.
    pub fn set_playlist_cover(
        &mut self,
        id: &str,
        source: Option<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        let id = id.to_owned();
        let Some(source) = source else {
            self.change(&id, cx, |playlist| {
                delete_cover(playlist.cover_path.take());
                true
            });
            cx.emit(LibraryEvent::CoverRemoved(id));
            return;
        };
        let work = cx.background_spawn(async move { write_cover(&source) });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(path) if this.playlist(&id).is_some() => {
                    this.change(&id, cx, |playlist| {
                        delete_cover(playlist.cover_path.replace(path));
                        true
                    });
                    cx.emit(LibraryEvent::CoverUpdated(id));
                }
                Ok(path) => delete_cover(Some(path)),
                Err(error) => cx.emit(LibraryEvent::CoverFailed(error)),
            });
        })
        .detach();
    }

    pub fn delete_playlist(&mut self, id: &str, cx: &mut impl Notify) {
        if let Some(ix) = self.data.playlists.iter().position(|p| p.id == id) {
            delete_cover(self.data.playlists.remove(ix).cover_path);
            self.save(cx);
        }
    }

    /// Appends in order, skipping songs already there, device files and what exceeds the limit.
    pub fn add_tracks(&mut self, id: &str, tracks: Vec<Track>, cx: &mut impl Notify) -> AddResult {
        let mut result = AddResult::default();
        self.change(id, cx, |playlist| {
            let mut present: HashSet<String> = playlist
                .tracks
                .iter()
                .map(|track| track.id.clone())
                .collect();
            let now = now_rfc3339();
            for mut track in tracks {
                if track.is_local() || track.id.is_empty() {
                    result.rejected += 1;
                } else if present.contains(&track.id) {
                    result.duplicates += 1;
                } else if playlist.tracks.len() >= PLAYLIST_ITEM_LIMIT {
                    result.over_limit += 1;
                } else {
                    present.insert(track.id.clone());
                    track.playlist_item_id = Some(uuid_v4());
                    track.added_at = Some(now.clone());
                    playlist.tracks.push(track);
                    result.added += 1;
                }
            }
            result.added > 0
        });
        result
    }

    /// `add_tracks`, answering how many were added.
    pub fn add_to_playlist(&mut self, id: &str, tracks: Vec<Track>, cx: &mut impl Notify) -> usize {
        self.add_tracks(id, tracks, cx).added
    }

    pub fn remove_from_playlist(&mut self, id: &str, item_id: &str, cx: &mut impl Notify) {
        self.change(id, cx, |playlist| {
            let before = playlist.tracks.len();
            playlist
                .tracks
                .retain(|track| track.playlist_item_id.as_deref() != Some(item_id));
            playlist.tracks.len() != before
        });
    }

    /// Moves the entry at `from` so that it ends up at `to`.
    pub fn move_playlist_item(&mut self, id: &str, from: usize, to: usize, cx: &mut impl Notify) {
        self.change(id, cx, |playlist| {
            if from >= playlist.tracks.len() || to >= playlist.tracks.len() || from == to {
                return false;
            }
            let track = playlist.tracks.remove(from);
            playlist.tracks.insert(to, track);
            true
        });
    }

    fn saved_mut(&mut self, kind: SavedKind) -> &mut Vec<SavedItem> {
        match kind {
            SavedKind::Album => &mut self.data.albums,
            SavedKind::Artist => &mut self.data.artists,
            SavedKind::Playlist => &mut self.data.saved_playlists,
        }
    }

    /// Newest first.
    pub fn saved(&self, kind: SavedKind) -> &[SavedItem] {
        match kind {
            SavedKind::Album => &self.data.albums,
            SavedKind::Artist => &self.data.artists,
            SavedKind::Playlist => &self.data.saved_playlists,
        }
    }

    pub fn is_saved(&self, kind: SavedKind, id: &str) -> bool {
        self.saved(kind).iter().any(|item| item.id == id)
    }

    /// Saves or removes; returns whether the item is saved now.
    pub fn toggle_saved(&mut self, mut item: SavedItem, cx: &mut impl Notify) -> bool {
        let kind = item.kind;
        if self.is_saved(kind, &item.id) {
            self.saved_mut(kind).retain(|other| other.id != item.id);
            self.save(cx);
            return false;
        }
        if kind != SavedKind::Artist && is_personal_youtube_system_playlist(&item.id) {
            return false;
        }
        item.added_at = now_rfc3339();
        self.saved_mut(kind).insert(0, item);
        self.save(cx);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: &str) -> Track {
        Track {
            id: id.into(),
            title: id.into(),
            ..Default::default()
        }
    }

    fn library() -> Library {
        super::super::test_data_dir();
        Library::default()
    }

    #[test]
    fn many_likes_keep_their_order_and_skip_known_ones() {
        let mut library = library();
        library.set_liked(track("b"), true, &mut ());
        let count = library.like_all(&[track("a"), track("b"), track("c"), track("c")], &mut ());
        let ids: Vec<_> = library.liked().iter().map(|t| t.id.to_string()).collect();
        assert_eq!((count, ids), (2, vec!["c".into(), "a".into(), "b".into()]));
    }

    #[test]
    fn likes_toggle_and_device_files_stay_out() {
        let mut library = library();
        assert!(library.toggle_like(track("a"), &mut ()));
        assert!(library.is_liked("a") && library.liked()[0].added_at.is_some());
        assert!(!library.toggle_like(track("a"), &mut ()));
        assert!(!library.toggle_like(track("local:1"), &mut ()));
        assert!(library.liked().is_empty());
    }

    #[test]
    fn playlists_skip_duplicates_and_device_files() {
        let mut library = library();
        let id = library.create_playlist("  Mix  ", Some(" "), &mut ());
        assert_eq!(library.playlist(&id).unwrap().title, "Mix");
        assert_eq!(library.playlist(&id).unwrap().description, None);
        let tracks = vec![track("a"), track("b"), track("a"), track("local:x")];
        let result = library.add_tracks(&id, tracks, &mut ());
        assert_eq!(
            (result.added, result.duplicates, result.rejected),
            (2, 1, 1)
        );
        assert_eq!(library.add_to_playlist(&id, vec![track("b")], &mut ()), 0);
        library.move_playlist_item(&id, 1, 0, &mut ());
        assert_eq!(library.playlist(&id).unwrap().tracks[0].id, "b");
        let item = library.playlist(&id).unwrap().tracks[0]
            .playlist_item_id
            .clone()
            .unwrap();
        library.remove_from_playlist(&id, &item, &mut ());
        assert_eq!(library.playlist(&id).unwrap().tracks.len(), 1);
        library.delete_playlist(&id, &mut ());
        assert!(library.playlists().is_empty());
    }

    #[test]
    fn personal_system_playlists_are_not_saved() {
        let mut library = library();
        let item = SavedItem {
            id: "VLLM".into(),
            kind: SavedKind::Playlist,
            ..Default::default()
        };
        assert!(!library.toggle_saved(item, &mut ()));
        let album = SavedItem {
            id: "MPREb".into(),
            ..Default::default()
        };
        assert!(library.toggle_saved(album.clone(), &mut ()));
        assert!(library.is_saved(SavedKind::Album, "MPREb"));
        assert!(!library.toggle_saved(album, &mut ()));
    }
}
