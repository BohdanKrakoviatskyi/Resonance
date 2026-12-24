//! The signed-in YouTube Music library: liked songs, playlists and their tracks, kept on disk.

use std::{
    collections::{HashMap, HashSet},
    time::{Duration, Instant},
};

use gpui::{App, Context, EventEmitter, Task};
use serde::{Deserialize, Serialize};

use super::{AccountLikes, Library, MusicService, YoutubeAuth, YoutubeStatus};
use crate::{
    innertube::{self, account, audio::to_video_id, auth, web_session},
    models::{CollectionDetails, Release, Track, TrackArtist},
    runtime, storage,
};

const STORAGE_KEY: &str = "resonance_youtube_library_v1";
const STALE: Duration = Duration::from_secs(5 * 60);
const MAX_PAGES: usize = 500;
const VERIFY_PAGES: usize = 5;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Cache {
    account: Option<String>,
    profile: Option<account::AccountInfo>,
    playlists: Vec<Release>,
    liked: Vec<Track>,
    playlist_tracks: HashMap<String, Vec<Track>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CacheRef<'a> {
    account: Option<&'a str>,
    profile: Option<&'a account::AccountInfo>,
    playlists: &'a [Release],
    liked: &'a [Track],
    playlist_tracks: &'a HashMap<String, Vec<Track>>,
}

/// What the views show as a toast.
#[derive(Clone, Debug, PartialEq)]
pub enum YoutubeLibraryEvent {
    LikeConfirmed { liked: bool },
    LikeUnverified,
    LikeFailed(innertube::Error),
    PlaylistTrackAdded { playlist_title: Option<String> },
    PlaylistTrackRemoved { playlist_title: Option<String> },
    PlaylistUnverified { add: bool },
    PlaylistFailed { add: bool, error: innertube::Error },
}

#[derive(Default)]
pub struct YoutubeLibrary {
    account: Option<String>,
    profile: Option<account::AccountInfo>,
    playlists: Vec<Release>,
    liked: Vec<Track>,
    playlist_tracks: HashMap<String, Vec<Track>>,
    loading: bool,
    error: Option<innertube::Error>,
    loaded_at: Option<Instant>,
    task: Option<Task<()>>,
    warm_task: Option<Task<()>>,
    warmed: HashSet<String>,
    playlist_tasks: HashMap<String, Task<()>>,
    playlist_errors: HashMap<String, innertube::Error>,
    like_tasks: HashMap<String, Task<()>>,
    edit_tasks: HashMap<String, Task<()>>,
    seen_signed_in: bool,
    generation: u64,
}

global_store!(YoutubeLibrary);

impl EventEmitter<YoutubeLibraryEvent> for YoutubeLibrary {}

fn account_key(info: &account::AccountInfo) -> String {
    format!("{:?}", (&info.name, &info.handle, &info.page_id))
}

fn stored_session() -> bool {
    web_session::is_signed_in() || auth::is_signed_in()
}

async fn fetch_liked() -> innertube::Result<Vec<Track>> {
    let mut tracks = Vec::new();
    let mut seen = HashSet::new();
    let mut next = None;
    for _ in 0..MAX_PAGES {
        let (page, token) = account::liked(next.take()).await?;
        tracks.extend(
            page.into_iter()
                .filter(|track| seen.insert(track.id.clone())),
        );
        next = token;
        if next.is_none() {
            break;
        }
    }
    Ok(tracks)
}

enum LikeVerification {
    Confirmed { page: Vec<Track> },
    Unverified,
}

async fn verify_liked_with<F, Fut>(
    video_id: &str,
    liked: bool,
    mut page: F,
) -> innertube::Result<LikeVerification>
where
    F: FnMut(Option<String>) -> Fut,
    Fut: std::future::Future<Output = innertube::Result<(Vec<Track>, Option<String>)>>,
{
    let mut next = None;
    for index in 0..VERIFY_PAGES {
        let (tracks, after) = page(next.take()).await?;
        let found = tracks.iter().any(|track| track.id == video_id);
        if liked {
            return Ok(if found {
                LikeVerification::Confirmed { page: tracks }
            } else {
                LikeVerification::Unverified
            });
        }
        if found {
            return Ok(LikeVerification::Unverified);
        }
        match after {
            Some(token) if index + 1 < VERIFY_PAGES => next = Some(token),
            Some(_) => return Ok(LikeVerification::Unverified),
            None => return Ok(LikeVerification::Confirmed { page: Vec::new() }),
        }
    }
    Ok(LikeVerification::Unverified)
}

async fn verify_liked(video_id: &str, liked: bool) -> innertube::Result<LikeVerification> {
    verify_liked_with(video_id, liked, account::liked).await
}

fn playlist_verified(
    tracks: &[Track],
    video_id: &str,
    set_video_id: Option<&str>,
    add: bool,
) -> bool {
    let present = if add {
        tracks.iter().any(|track| track.id == video_id)
    } else {
        tracks
            .iter()
            .any(|track| track.id == video_id && track.set_video_id.as_deref() == set_video_id)
    };
    present == add
}

pub(super) fn init(cx: &mut App) {
    let cached: Option<Cache> = storage::load(STORAGE_KEY);
    let mut store = YoutubeLibrary::default();
    if stored_session()
        && let Some(cache) = cached
    {
        store.account = cache.account;
        store.profile = cache.profile;
        store.playlists = cache.playlists;
        store.liked = cache.liked;
        store.playlist_tracks = cache.playlist_tracks;
    }
    let liked = store.liked.clone();
    let entity = super::install(store, cx);
    if !liked.is_empty() {
        AccountLikes::global(cx).update(cx, |likes, cx| {
            likes.set_tracks(MusicService::Youtube, liked, cx);
        });
    }
    entity.update(cx, |this, cx| {
        cx.observe(
            &YoutubeAuth::global(cx),
            |this: &mut YoutubeLibrary, _, cx| this.on_auth(cx),
        )
        .detach();
        if stored_session() {
            this.sync(cx, false);
        }
    });
}

impl YoutubeLibrary {
    pub fn profile(&self) -> Option<&account::AccountInfo> {
        self.profile.as_ref()
    }

    pub fn playlists(&self) -> &[Release] {
        &self.playlists
    }

    pub fn liked(&self) -> &[Track] {
        &self.liked
    }

    pub fn is_loading(&self) -> bool {
        self.loading
    }

    pub fn error(&self) -> Option<&innertube::Error> {
        self.error.as_ref()
    }

    pub fn is_liked(&self, video_id: &str) -> bool {
        let id = to_video_id(video_id).unwrap_or(video_id);
        self.liked.iter().any(|track| track.id == id)
    }

    pub fn playlist(&self, id: &str) -> Option<&Release> {
        self.playlists.iter().find(|playlist| playlist.id == id)
    }

    pub fn is_account_playlist(&self, id: &str) -> bool {
        self.playlist(id).is_some()
    }

    pub fn tracks_for(&self, id: &str) -> Option<&[Track]> {
        self.playlist_tracks.get(id).map(Vec::as_slice)
    }

    pub fn playlist_error(&self, id: &str) -> Option<&innertube::Error> {
        self.playlist_errors.get(id)
    }

    pub fn is_playlist_loading(&self, id: &str) -> bool {
        self.playlist_tasks.contains_key(id)
    }

    pub fn is_liking(&self, video_id: &str) -> bool {
        to_video_id(video_id).is_some_and(|id| self.like_tasks.contains_key(id))
    }

    pub fn is_editing_playlist(&self, playlist_id: &str, video_id: &str) -> bool {
        let Some(video_id) = to_video_id(video_id) else {
            return false;
        };
        self.edit_tasks
            .contains_key(&format!("{playlist_id}:{video_id}"))
    }

    pub fn playlist_track(&self, playlist_id: &str, video_id: &str) -> Option<Track> {
        let id = to_video_id(video_id).unwrap_or(video_id);
        self.playlist_tracks
            .get(playlist_id)?
            .iter()
            .find(|track| track.id == id)
            .cloned()
    }

    /// Whether the playlist holds the video; `None` until its tracks are read.
    pub fn playlist_contains(&self, playlist_id: &str, video_id: &str) -> Option<bool> {
        let id = to_video_id(video_id).unwrap_or(video_id);
        self.playlist_tracks
            .get(playlist_id)
            .map(|tracks| tracks.iter().any(|track| track.id == id))
    }

    /// Whether the signed-in account can change its library (the web-cookie session).
    pub fn can_mutate() -> bool {
        web_session::is_signed_in()
    }

    pub fn ensure(&mut self, cx: &mut Context<Self>) {
        if self.loading || self.error.is_some() {
            return;
        }
        let fresh = self.loaded_at.is_some_and(|at| at.elapsed() < STALE);
        if !fresh && (stored_session() || YoutubeAuth::global(cx).read(cx).is_signed_in()) {
            self.sync(cx, false);
        }
    }

    pub fn reload(&mut self, cx: &mut Context<Self>) {
        self.error = None;
        self.warm_task = None;
        self.warmed.clear();
        self.sync(cx, true);
    }

    pub fn forgive(&mut self, cx: &mut Context<Self>) {
        if self.error.take().is_some() {
            cx.notify();
        }
    }

    fn on_auth(&mut self, cx: &mut Context<Self>) {
        let status = YoutubeAuth::global(cx).read(cx).status.clone();
        match status {
            YoutubeStatus::SignedIn(info) => {
                self.seen_signed_in = true;
                let key = account_key(&info);
                if self.account.as_deref() != Some(key.as_str()) {
                    self.clear(cx);
                    self.account = Some(key);
                    self.sync(cx, false);
                } else {
                    self.ensure(cx);
                }
            }
            YoutubeStatus::SignedOut if (self.seen_signed_in || !stored_session()) => {
                self.clear(cx);
            }
            _ => {}
        }
    }

    fn reset(&mut self) {
        self.generation += 1;
        self.account = None;
        self.profile = None;
        self.playlists.clear();
        self.liked.clear();
        self.playlist_tracks.clear();
        self.loading = false;
        self.error = None;
        self.loaded_at = None;
        self.task = None;
        self.warm_task = None;
        self.warmed.clear();
        self.playlist_tasks.clear();
        self.playlist_errors.clear();
        self.like_tasks.clear();
        self.edit_tasks.clear();
    }

    fn clear(&mut self, cx: &mut Context<Self>) {
        self.reset();
        storage::remove(STORAGE_KEY);
        AccountLikes::global(cx).update(cx, |likes, cx| {
            likes.set_tracks(MusicService::Youtube, Vec::new(), cx);
        });
        cx.notify();
    }

    fn persist(&self) {
        storage::save(
            STORAGE_KEY,
            &CacheRef {
                account: self.account.as_deref(),
                profile: self.profile.as_ref(),
                playlists: &self.playlists,
                liked: &self.liked,
                playlist_tracks: &self.playlist_tracks,
            },
        );
    }

    fn apply_sync_lists(
        &mut self,
        playlists: innertube::Result<Vec<Release>>,
        liked: innertube::Result<Vec<Track>>,
    ) -> (bool, bool, Option<innertube::Error>) {
        let mut failure = None;
        let mut any_ok = false;
        let mut liked_ok = false;
        match playlists {
            Ok(list) => {
                any_ok = true;
                self.playlists = list;
            }
            Err(error) => failure = Some(error),
        }
        match liked {
            Ok(list) => {
                any_ok = true;
                liked_ok = true;
                self.liked = list;
            }
            Err(error) => {
                if failure.is_none() {
                    failure = Some(error);
                }
            }
        }
        (any_ok, liked_ok, failure)
    }

    fn sync(&mut self, cx: &mut Context<Self>, force: bool) {
        if self.task.is_some() && !force {
            return;
        }
        if !stored_session() && !YoutubeAuth::global(cx).read(cx).is_signed_in() {
            return;
        }
        self.loading = true;
        self.error = None;
        let generation = self.generation;
        cx.notify();
        let task = cx.spawn(async move |this, cx| {
            let answer = runtime::io(async {
                tokio::join!(account::info(), account::playlists(), fetch_liked())
            })
            .await;
            let _ = this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                this.task = None;
                this.loading = false;
                let (info, playlists, liked) = match answer {
                    Ok(answer) => answer,
                    Err(error) => {
                        this.error = Some(error.into());
                        cx.notify();
                        return;
                    }
                };
                if matches!(info, Err(innertube::Error::SignInRequired)) {
                    this.clear(cx);
                    return;
                }
                let mut failure = None;
                let mut any_ok = false;
                match &info {
                    Ok(info) => {
                        any_ok = true;
                        this.account = Some(account_key(info));
                        this.profile = Some(info.clone());
                    }
                    Err(error) => failure = Some(error.clone()),
                }
                let (lists_ok, liked_ok, list_failure) = this.apply_sync_lists(playlists, liked);
                any_ok |= lists_ok;
                if failure.is_none() {
                    failure = list_failure;
                }
                if liked_ok {
                    let tracks = this.liked.clone();
                    AccountLikes::global(cx).update(cx, |likes, cx| {
                        likes.set_tracks(MusicService::Youtube, tracks, cx);
                    });
                }
                if any_ok {
                    this.error = None;
                    this.loaded_at = Some(Instant::now());
                    this.persist();
                    this.warm(cx);
                } else {
                    this.error = failure;
                }
                cx.notify();
            });
        });
        self.task = Some(task);
    }

    fn warm(&mut self, cx: &mut Context<Self>) {
        if self.warm_task.is_some() {
            return;
        }
        let pending: Vec<String> = self
            .playlists
            .iter()
            .map(|playlist| playlist.id.clone())
            .filter(|id| !self.playlist_tracks.contains_key(id) && !self.warmed.contains(id))
            .collect();
        if pending.is_empty() {
            return;
        }
        let generation = self.generation;
        self.warm_task = Some(cx.spawn(async move |this, cx| {
            for id in pending {
                let request = id.clone();
                let answer = runtime::io(async move { account::playlist(&request).await }).await;
                let _ = this.update(cx, |this, cx| {
                    if this.generation != generation {
                        return;
                    }
                    this.warmed.insert(id.clone());
                    match answer {
                        Ok(Ok(details)) => {
                            this.apply_playlist(&id, details);
                            cx.notify();
                        }
                        Ok(Err(error)) => log::warn!("youtube playlist {id}: {error}"),
                        Err(error) => log::warn!("youtube playlist {id}: {error}"),
                    }
                });
            }
            let _ = this.update(cx, |this, cx| {
                if this.generation == generation {
                    // one write for the whole batch instead of one per playlist
                    this.persist();
                    this.warm_task = None;
                    cx.notify();
                }
            });
        }));
    }

    fn apply_playlist(&mut self, id: &str, details: CollectionDetails) {
        let tracks = details.tracks.clone();
        let count = u32::try_from(tracks.len()).ok();
        self.playlist_tracks.insert(id.to_owned(), tracks);
        self.trim_track_cache(id);
        if let Some(playlist) = self.playlists.iter_mut().find(|p| p.id == id) {
            if !details.title.is_empty() {
                playlist.title = details.title.clone();
            }
            if details.cover.is_some() {
                playlist.cover = details.cover.clone();
            }
            if let Some(author) = details.author.clone() {
                playlist.artists = vec![TrackArtist {
                    id: None,
                    name: author,
                }];
            } else if !details.artists.is_empty() {
                playlist.artists = details.artists.clone();
            }
            playlist.track_count = count.or(details.track_count);
        } else {
            self.playlists.push(Release {
                id: id.to_owned(),
                title: details.title.clone(),
                artists: details.artists.clone(),
                cover: details.cover.clone(),
                track_count: count.or(details.track_count),
                ..Release::default()
            });
        }
    }

    /// Keeps the warmed track lists from growing without bound.
    fn trim_track_cache(&mut self, keep: &str) {
        const MAX_CACHED_TRACKS: usize = 5000;
        let total: usize = self.playlist_tracks.values().map(Vec::len).sum();
        if total <= MAX_CACHED_TRACKS {
            return;
        }
        let mut excess = total - MAX_CACHED_TRACKS;
        let ids: Vec<String> = self
            .playlist_tracks
            .keys()
            .filter(|id| id.as_str() != keep)
            .cloned()
            .collect();
        for id in ids {
            if excess == 0 {
                break;
            }
            if let Some(tracks) = self.playlist_tracks.remove(&id) {
                excess = excess.saturating_sub(tracks.len());
            }
        }
    }

    pub fn ensure_playlist_tracks(&mut self, id: &str, force: bool, cx: &mut Context<Self>) {
        if !force && self.playlist_tracks.contains_key(id) {
            return;
        }
        if !force && self.playlist_tasks.contains_key(id) {
            return;
        }
        if !force && self.playlist_errors.contains_key(id) {
            return;
        }
        if force {
            self.playlist_tasks.remove(id);
        }
        self.playlist_errors.remove(id);
        let key = id.to_owned();
        let request = key.clone();
        let generation = self.generation;
        let task = cx.spawn(async move |this, cx| {
            let answer = runtime::io(async move { account::playlist(&request).await }).await;
            let _ = this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                this.playlist_tasks.remove(&key);
                match answer {
                    Ok(Ok(details)) => {
                        this.apply_playlist(&key, details);
                        this.persist();
                        cx.notify();
                    }
                    Ok(Err(error)) => {
                        this.playlist_errors.insert(key.clone(), error);
                        cx.notify();
                    }
                    Err(error) => {
                        this.playlist_errors.insert(key.clone(), error.into());
                        cx.notify();
                    }
                }
            });
        });
        self.playlist_tasks.insert(id.to_owned(), task);
        cx.notify();
    }

    pub fn toggle_like(&mut self, track: Track, cx: &mut Context<Self>) {
        let liked = !self.is_liked(&track.id);
        self.set_liked(track, liked, cx);
    }

    pub fn set_liked(&mut self, track: Track, liked: bool, cx: &mut Context<Self>) {
        if track.is_local() || track.is_soundcloud() {
            return;
        }
        let Some(video_id) = to_video_id(&track.id).map(str::to_owned) else {
            return;
        };
        if self.like_tasks.contains_key(&video_id) {
            return;
        }
        let generation = self.generation;
        let request = video_id.clone();
        let task_video_id = video_id.clone();
        let local_track = track.clone();
        let task = cx.spawn(async move |this, cx| {
            let answer = runtime::io(async move {
                account::set_song_liked(&request, liked).await?;
                verify_liked(&request, liked).await
            })
            .await;
            let _ = this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                this.like_tasks.remove(&task_video_id);
                match answer {
                    Ok(Ok(LikeVerification::Confirmed { page })) => {
                        if liked {
                            let added = page
                                .into_iter()
                                .find(|track| track.id == task_video_id)
                                .unwrap_or_else(|| local_track.clone());
                            this.liked.retain(|track| track.id != task_video_id);
                            this.liked.insert(0, added);
                        } else {
                            this.liked.retain(|track| track.id != task_video_id);
                            Library::global(cx).update(cx, |library, cx| {
                                library.set_liked(local_track, false, cx);
                            });
                        }
                        this.loaded_at = Some(Instant::now());
                        this.persist();
                        let liked_tracks = this.liked.clone();
                        AccountLikes::global(cx).update(cx, |likes, cx| {
                            likes.set_tracks(MusicService::Youtube, liked_tracks, cx);
                        });
                        cx.emit(YoutubeLibraryEvent::LikeConfirmed { liked });
                    }
                    Ok(Ok(LikeVerification::Unverified)) => {
                        cx.emit(YoutubeLibraryEvent::LikeUnverified);
                    }
                    Ok(Err(error)) => cx.emit(YoutubeLibraryEvent::LikeFailed(error)),
                    Err(error) => cx.emit(YoutubeLibraryEvent::LikeFailed(error.into())),
                }
                cx.notify();
            });
        });
        self.like_tasks.insert(video_id, task);
        cx.notify();
    }

    fn record_playlist_add(&mut self, playlist_id: &str, track: Track) {
        if let Some(tracks) = self.playlist_tracks.get_mut(playlist_id) {
            tracks.insert(0, track);
            let count = u32::try_from(tracks.len()).ok();
            if let Some(playlist) = self.playlists.iter_mut().find(|p| p.id == playlist_id) {
                playlist.track_count = count;
            }
        }
    }

    fn record_playlist_added_row(&mut self, playlist_id: &str, track: Track) {
        if let Some(tracks) = self.playlist_tracks.get_mut(playlist_id) {
            if let Some(first) = tracks.first_mut() {
                *first = track;
            } else {
                tracks.push(track);
            }
            let count = u32::try_from(tracks.len()).ok();
            if let Some(playlist) = self.playlists.iter_mut().find(|p| p.id == playlist_id) {
                playlist.track_count = count;
            }
        }
    }

    fn record_playlist_restore(&mut self, playlist_id: &str, index: usize, track: Track) {
        if let Some(tracks) = self.playlist_tracks.get_mut(playlist_id) {
            let index = index.min(tracks.len());
            tracks.insert(index, track);
            let count = u32::try_from(tracks.len()).ok();
            if let Some(playlist) = self.playlists.iter_mut().find(|p| p.id == playlist_id) {
                playlist.track_count = count;
            }
        }
    }

    fn record_playlist_remove(
        &mut self,
        playlist_id: &str,
        video_id: &str,
        set_video_id: Option<&str>,
    ) {
        if let Some(tracks) = self.playlist_tracks.get_mut(playlist_id) {
            if let Some(index) = tracks.iter().position(|track| {
                track.id == video_id && track.set_video_id.as_deref() == set_video_id
            }) {
                tracks.remove(index);
            }
            let count = u32::try_from(tracks.len()).ok();
            if let Some(playlist) = self.playlists.iter_mut().find(|p| p.id == playlist_id) {
                playlist.track_count = count;
            }
        }
    }

    pub fn edit_playlist_track(
        &mut self,
        playlist_id: &str,
        track: Track,
        add: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(video_id) = to_video_id(&track.id).map(str::to_owned) else {
            cx.emit(YoutubeLibraryEvent::PlaylistFailed {
                add,
                error: innertube::Error::Parse("not a YouTube video".into()),
            });
            return;
        };
        let key = format!("{playlist_id}:{video_id}");
        if self.edit_tasks.contains_key(&key) {
            return;
        }
        let playlist_id = playlist_id.to_owned();
        let set_video_id = if add {
            None
        } else {
            track.set_video_id.clone()
        };
        let generation = self.generation;
        let request_playlist = playlist_id.clone();
        let request_video = video_id.clone();
        let task_key = key.clone();
        let task = cx.spawn(async move |this, cx| {
            let mutation_playlist = request_playlist.clone();
            let mutation_video = request_video.clone();
            let mutation = runtime::io(async move {
                account::edit_playlist(
                    &mutation_playlist,
                    &mutation_video,
                    set_video_id.as_deref(),
                    add,
                )
                .await
            })
            .await;
            match mutation {
                Ok(Ok(())) => {}
                Ok(Err(error)) => {
                    let _ = this.update(cx, |this, cx| {
                        if this.generation != generation {
                            return;
                        }
                        this.edit_tasks.remove(&task_key);
                        cx.emit(YoutubeLibraryEvent::PlaylistFailed { add, error });
                        cx.notify();
                    });
                    return;
                }
                Err(error) => {
                    let _ = this.update(cx, |this, cx| {
                        if this.generation != generation {
                            return;
                        }
                        this.edit_tasks.remove(&task_key);
                        cx.emit(YoutubeLibraryEvent::PlaylistFailed {
                            add,
                            error: error.into(),
                        });
                        cx.notify();
                    });
                    return;
                }
            }
            let apply_track = track.clone();
            let applied = this.update(cx, |this, cx| {
                if this.generation != generation {
                    return None;
                }
                let had_tracks = this.playlist_tracks.contains_key(&playlist_id);
                let removed = if add {
                    this.record_playlist_add(&playlist_id, apply_track);
                    None
                } else {
                    let removed = this.playlist_tracks.get(&playlist_id).and_then(|tracks| {
                        tracks
                            .iter()
                            .position(|track| {
                                track.id == video_id
                                    && track.set_video_id.as_deref()
                                        == apply_track.set_video_id.as_deref()
                            })
                            .map(|index| (index, tracks[index].clone()))
                    });
                    this.record_playlist_remove(
                        &playlist_id,
                        &video_id,
                        apply_track.set_video_id.as_deref(),
                    );
                    removed
                };
                this.persist();
                if !had_tracks {
                    this.ensure_playlist_tracks(&playlist_id, true, cx);
                }
                cx.notify();
                Some((had_tracks, removed))
            });
            let Ok(Some((had_tracks, removed))) = applied else {
                return;
            };
            let verification = runtime::io(async move {
                if add {
                    account::playlist_page(&request_playlist)
                        .await
                        .map(|page| (page, false))
                } else {
                    account::playlist_pages(&request_playlist, VERIFY_PAGES).await
                }
            })
            .await;
            let verify_set_video_id = track.set_video_id.clone();
            let _ = this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                this.edit_tasks.remove(&task_key);
                let title = this
                    .playlists
                    .iter()
                    .find(|playlist| playlist.id == playlist_id)
                    .map(|playlist| playlist.title.clone())
                    .filter(|title| !title.is_empty());
                match verification {
                    Ok(Ok((details, _))) => {
                        if add {
                            if let Some(found) = details
                                .tracks
                                .iter()
                                .find(|track| track.id == video_id)
                                .cloned()
                            {
                                this.record_playlist_added_row(&playlist_id, found);
                                this.persist();
                            } else if had_tracks {
                                this.ensure_playlist_tracks(&playlist_id, true, cx);
                            }
                            cx.emit(YoutubeLibraryEvent::PlaylistTrackAdded {
                                playlist_title: title,
                            });
                        } else {
                            let still_present = !playlist_verified(
                                &details.tracks,
                                &video_id,
                                verify_set_video_id.as_deref(),
                                false,
                            );
                            if still_present {
                                if let Some((index, removed_track)) = removed {
                                    this.record_playlist_restore(
                                        &playlist_id,
                                        index,
                                        removed_track,
                                    );
                                    this.persist();
                                }
                                cx.emit(YoutubeLibraryEvent::PlaylistUnverified { add });
                            } else {
                                cx.emit(YoutubeLibraryEvent::PlaylistTrackRemoved {
                                    playlist_title: title,
                                });
                            }
                        }
                    }
                    Ok(Err(_)) | Err(_) => {
                        if add && had_tracks {
                            this.ensure_playlist_tracks(&playlist_id, true, cx);
                        }
                        if add {
                            cx.emit(YoutubeLibraryEvent::PlaylistTrackAdded {
                                playlist_title: title,
                            });
                        } else {
                            cx.emit(YoutubeLibraryEvent::PlaylistTrackRemoved {
                                playlist_title: title,
                            });
                        }
                    }
                }
                cx.notify();
            });
        });
        self.edit_tasks.insert(key, task);
        cx.notify();
    }
}

#[cfg(test)]
impl YoutubeLibrary {
    /// The account a signed-in person would have, without the network.
    pub fn with_account_for_tests(
        &mut self,
        profile: account::AccountInfo,
        playlists: Vec<Release>,
        liked: Vec<Track>,
    ) {
        self.profile = Some(profile);
        self.playlists = playlists;
        self.liked = liked;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: &str, set_video_id: Option<&str>) -> Track {
        Track {
            id: id.into(),
            title: id.into(),
            set_video_id: set_video_id.map(str::to_owned),
            ..Default::default()
        }
    }

    #[test]
    fn cache_round_trips_through_json() {
        let mut playlist_tracks = HashMap::new();
        playlist_tracks.insert("PL1".to_owned(), vec![track("a", Some("item-1"))]);
        let cache = Cache {
            account: Some("Listener".into()),
            profile: Some(account::AccountInfo {
                name: "Listener".into(),
                ..Default::default()
            }),
            playlists: vec![Release {
                id: "PL1".into(),
                title: "Mix".into(),
                track_count: Some(1),
                ..Default::default()
            }],
            liked: vec![track("b", None)],
            playlist_tracks,
        };
        let raw = serde_json::to_string(&cache).unwrap();
        let parsed: Cache = serde_json::from_str(&raw).unwrap();
        assert_eq!(parsed, cache);
        assert_eq!(
            parsed.playlist_tracks["PL1"][0].set_video_id.as_deref(),
            Some("item-1")
        );
    }

    #[test]
    fn duplicate_videos_keep_their_own_entry_ids() {
        let tracks = vec![track("same", Some("item-1")), track("same", Some("item-2"))];
        assert!(!playlist_verified(&tracks, "same", Some("item-1"), false));
        assert!(!playlist_verified(&tracks, "same", Some("item-2"), false));
        assert!(playlist_verified(&tracks, "same", Some("item-3"), false));
        assert!(playlist_verified(&tracks, "same", None, true));
        assert!(!playlist_verified(&tracks, "other", None, true));
    }

    #[tokio::test]
    async fn liked_verification_reads_one_page_for_a_like() {
        let calls = std::cell::Cell::new(0);
        let result = verify_liked_with("a", true, |_| {
            calls.set(calls.get() + 1);
            async { Ok::<_, innertube::Error>((vec![track("a", None)], Some("next".into()))) }
        })
        .await
        .unwrap();
        assert!(matches!(result, LikeVerification::Confirmed { .. }));
        assert_eq!(calls.get(), 1);

        let calls = std::cell::Cell::new(0);
        let result = verify_liked_with("a", true, |_| {
            calls.set(calls.get() + 1);
            async { Ok::<_, innertube::Error>((vec![track("b", None)], None)) }
        })
        .await
        .unwrap();
        assert!(matches!(result, LikeVerification::Unverified));
        assert_eq!(calls.get(), 1);
    }

    #[tokio::test]
    async fn liked_verification_pages_until_removal_is_confirmed_or_bounded() {
        let calls = std::cell::Cell::new(0);
        let result = verify_liked_with("a", false, |_| {
            let index = calls.get();
            calls.set(index + 1);
            async move {
                if index == 0 {
                    Ok::<_, innertube::Error>((vec![track("b", None)], Some("next".into())))
                } else {
                    Ok((vec![track("a", None)], None))
                }
            }
        })
        .await
        .unwrap();
        assert!(matches!(result, LikeVerification::Unverified));
        assert_eq!(calls.get(), 2);

        let calls = std::cell::Cell::new(0);
        let result = verify_liked_with("a", false, |_| {
            let index = calls.get();
            calls.set(index + 1);
            async move {
                if index == 0 {
                    Ok::<_, innertube::Error>((vec![track("b", None)], Some("next".into())))
                } else {
                    Ok((vec![track("c", None)], None))
                }
            }
        })
        .await
        .unwrap();
        assert!(matches!(result, LikeVerification::Confirmed { .. }));
        assert_eq!(calls.get(), 2);

        let calls = std::cell::Cell::new(0);
        let result = verify_liked_with("a", false, |_| {
            calls.set(calls.get() + 1);
            async { Ok::<_, innertube::Error>((vec![track("b", None)], Some("next".into()))) }
        })
        .await
        .unwrap();
        assert!(matches!(result, LikeVerification::Unverified));
        assert_eq!(calls.get(), VERIFY_PAGES);
    }

    #[test]
    fn sync_applies_an_empty_library_and_keeps_lists_on_error() {
        let mut library = YoutubeLibrary::default();
        library.playlists.push(Release {
            id: "PL1".into(),
            ..Default::default()
        });
        library.liked.push(track("a", None));
        let (any_ok, liked_ok, failure) = library.apply_sync_lists(Ok(Vec::new()), Ok(Vec::new()));
        assert!(any_ok && liked_ok && failure.is_none());
        assert!(library.playlists.is_empty() && library.liked.is_empty());

        library.playlists.push(Release {
            id: "PL1".into(),
            ..Default::default()
        });
        library.liked.push(track("a", None));
        let error = || innertube::Error::Network("offline".into());
        let (any_ok, liked_ok, failure) = library.apply_sync_lists(Err(error()), Err(error()));
        assert!(!any_ok && !liked_ok && failure.is_some());
        assert_eq!(library.playlists.len(), 1);
        assert_eq!(library.liked.len(), 1);

        let (any_ok, liked_ok, failure) = library.apply_sync_lists(Ok(Vec::new()), Err(error()));
        assert!(any_ok && !liked_ok && failure.is_some());
        assert!(library.playlists.is_empty());
        assert_eq!(library.liked.len(), 1);
    }

    #[test]
    fn playlist_edits_update_cached_tracks_and_counts() {
        let mut library = YoutubeLibrary::default();
        library.playlists.push(Release {
            id: "PL1".into(),
            track_count: Some(1),
            ..Default::default()
        });
        library
            .playlist_tracks
            .insert("PL1".into(), vec![track("a", Some("item-1"))]);
        library.record_playlist_add("PL1", track("b", None));
        assert_eq!(library.tracks_for("PL1").unwrap().len(), 2);
        assert_eq!(library.playlist("PL1").unwrap().track_count, Some(2));
        library.record_playlist_added_row("PL1", track("b", Some("item-2")));
        assert_eq!(
            library
                .playlist_track("PL1", "b")
                .unwrap()
                .set_video_id
                .as_deref(),
            Some("item-2")
        );
        library.record_playlist_remove("PL1", "a", Some("item-1"));
        assert_eq!(library.tracks_for("PL1").unwrap().len(), 1);
        assert_eq!(library.playlist("PL1").unwrap().track_count, Some(1));
        assert_eq!(library.playlist_contains("PL1", "a"), Some(false));
        library.record_playlist_restore("PL1", 0, track("a", Some("item-1")));
        assert_eq!(library.tracks_for("PL1").unwrap().len(), 2);
        assert_eq!(library.playlist("PL1").unwrap().track_count, Some(2));
        assert_eq!(library.playlist_contains("PL1", "a"), Some(true));
    }

    #[test]
    fn applies_playlist_tracks_and_updates_metadata() {
        let mut library = YoutubeLibrary::default();
        library.playlists.push(Release {
            id: "PL1".into(),
            title: "Old".into(),
            ..Default::default()
        });
        library.apply_playlist(
            "PL1",
            CollectionDetails {
                id: "PL1".into(),
                title: "New".into(),
                author: Some("Listener".into()),
                cover: Some(crate::models::Cover {
                    url: "https://example.test/cover.jpg".into(),
                    ..Default::default()
                }),
                tracks: vec![track("a", Some("item-1")), track("a", Some("item-2"))],
                ..Default::default()
            },
        );
        let playlist = library.playlist("PL1").unwrap();
        assert_eq!(playlist.title, "New");
        assert_eq!(playlist.track_count, Some(2));
        assert_eq!(playlist.artists[0].name, "Listener");
        assert_eq!(library.tracks_for("PL1").unwrap().len(), 2);
        assert_eq!(library.playlist_contains("PL1", "a"), Some(true));
        assert_eq!(library.playlist_contains("PL2", "a"), None);
        assert_eq!(
            library
                .playlist_track("PL1", "a")
                .unwrap()
                .set_video_id
                .as_deref(),
            Some("item-1")
        );
    }

    #[test]
    fn applies_an_empty_playlist_and_adds_missing_metadata() {
        let mut library = YoutubeLibrary::default();
        library.apply_playlist(
            "PL0",
            CollectionDetails {
                id: "PL0".into(),
                title: "Empty".into(),
                ..Default::default()
            },
        );
        assert_eq!(library.playlist("PL0").unwrap().title, "Empty");
        assert_eq!(library.tracks_for("PL0"), Some(&[][..]));
        assert_eq!(library.playlist_contains("PL0", "a"), Some(false));
    }

    #[test]
    fn liked_lookup_accepts_prefixed_ids() {
        let mut library = YoutubeLibrary::default();
        library.liked.push(track("dQw4w9WgXcQ", None));
        assert!(library.is_liked("dQw4w9WgXcQ"));
        assert!(library.is_liked("yt:dQw4w9WgXcQ"));
        assert!(!library.is_liked("other"));
    }
}
