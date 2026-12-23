//! Connects the player to the stores: where files are, what is hidden, and which plays count
//! (`PlaybackHistoryRecorder` of `playerEngine.ts`, kept in the local history).

use std::{collections::HashMap, path::PathBuf, sync::Arc, time::Duration};

use futures::{StreamExt as _, channel::mpsc};
use gpui::{App, AppContext as _, Context, Entity, Global, Task};
use parking_lot::RwLock;

use crate::{
    i18n::{t, t_with},
    models::Track,
    player::{self, Player, PlayerEvent, PlayerStatus, audio::buffer::CacheSink},
    state::{
        CachedTracks, History, Library, LocalTracks, SavedTracks, YoutubeLibrary,
        YoutubeLibraryEvent, audio_cache::ProgressiveWriter,
    },
    ui::{ToastOptions, ToastVariant, show_toast},
};

type Paths = Arc<RwLock<HashMap<String, PathBuf>>>;

struct ProgressiveSink(ProgressiveWriter);

impl CacheSink for ProgressiveSink {
    fn write(&self, offset: u64, bytes: &[u8]) {
        self.0.write(offset, bytes);
    }

    fn finish(self: Box<Self>, ok: bool) {
        let ProgressiveSink(writer) = *self;
        writer.finish(ok);
    }
}

const TICK: Duration = Duration::from_millis(500);
/// A play counts from this much listening on, as in the original.
const COUNTED_AFTER: Duration = Duration::from_secs(3);

/// How long the current track has been heard, until it is written to the history.
struct Recorder {
    track: Option<Track>,
    heard: Duration,
    _tick: Task<()>,
}

struct RecorderHandle(#[allow(dead_code)] Entity<Recorder>);
impl Global for RecorderHandle {}

impl Recorder {
    fn new(cx: &mut Context<Self>) -> Self {
        let tick = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(TICK).await;
                if this.update(cx, |this, cx| this.tick(cx)).is_err() {
                    break;
                }
            }
        });
        Self { track: None, heard: Duration::ZERO, _tick: tick }
    }

    fn start(&mut self, track: Track) {
        self.track = (!track.is_local()).then_some(track);
        self.heard = Duration::ZERO;
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
        if self.track.is_none() || Player::global(cx).read(cx).state().status != PlayerStatus::Playing {
            return;
        }
        self.heard += TICK;
        if self.heard >= COUNTED_AFTER {
            self.record(cx);
        }
    }

    /// Writes the play once; a track that ended early counts too.
    fn record(&mut self, cx: &mut Context<Self>) {
        if let Some(track) = self.track.take() {
            History::global(cx).update(cx, |history, cx| history.record(track, cx));
        }
    }
}

/// Call once, after `state::init` and `Player::init`.
pub fn init(cx: &mut App) {
    connect_files(cx);
    connect_hidden(cx);
    connect_youtube_library(cx);

    let recorder = cx.new(Recorder::new);
    let player = Player::global(cx);
    let listener = recorder.clone();
    cx.subscribe(&player, move |_, event, cx| match event {
        PlayerEvent::TrackStarted(track) => {
            let track = track.clone();
            if CachedTracks::global(cx).read(cx).is_cached(&track.id) {
                CachedTracks::global(cx).update(cx, |cache, cx| cache.touch(&track.id, cx));
            }
            listener.update(cx, |recorder, _| recorder.start(track));
        }
        PlayerEvent::TrackFinished => listener.update(cx, |recorder, cx| recorder.record(cx)),
        PlayerEvent::Error(_) => {}
    })
    .detach();
    cx.set_global(RecorderHandle(recorder));

    cx.observe(&player, |player, cx| {
        let state = player.read(cx).state();
        let busy = state.status == PlayerStatus::Loading;
        let playing = player.read(cx).current_track().map(|track| track.id.clone());
        SavedTracks::global(cx).update(cx, |saved, cx| {
            saved.set_player_busy(busy);
            saved.set_playing(playing, cx);
        });
    })
    .detach();
}

/// The resolvers run on any thread, so they read a copy of the paths that follows the stores.
fn connect_files(cx: &mut App) {
    let local: Paths = Arc::default();
    let refresh = {
        let paths = local.clone();
        move |store: &LocalTracks| {
            *paths.write() = store
                .records()
                .iter()
                .filter_map(|record| Some((record.id.clone(), store.path_for(&record.id)?)))
                .collect();
        }
    };
    let store = LocalTracks::global(cx);
    refresh(store.read(cx));
    cx.observe(&store, move |store, cx| refresh(store.read(cx))).detach();
    player::set_local_resolver(move |id| local.read().get(id).cloned());

    let cached: Paths = Arc::default();
    let refresh = {
        let paths = cached.clone();
        move |store: &CachedTracks| {
            *paths.write() = store
                .items()
                .iter()
                .filter_map(|item| Some((item.track.id.clone(), store.path_for(&item.track.id)?)))
                .collect();
        }
    };
    let store = CachedTracks::global(cx);
    refresh(store.read(cx));
    cx.observe(&store, move |store, cx| refresh(store.read(cx))).detach();

    let saved: Paths = Arc::default();
    let refresh = {
        let paths = saved.clone();
        move |store: &SavedTracks| {
            *paths.write() = store
                .tracks()
                .iter()
                .filter_map(|track| Some((track.id.clone(), store.path_for(&track.id)?)))
                .collect();
        }
    };
    let store = SavedTracks::global(cx);
    refresh(store.read(cx));
    cx.observe(&store, move |store, cx| refresh(store.read(cx))).detach();

    // a download is used before the cache
    player::set_cache_resolver(move |id| {
        saved.read().get(id).or(cached.read().get(id)).cloned()
    });

    let (sender, mut downloads) = mpsc::unbounded::<(Track, Vec<u8>)>();
    player::set_cache_writer(move |track, bytes| {
        if sender.unbounded_send((track, bytes)).is_err() {
            log::debug!("the audio cache is closed");
        }
    });
    cx.spawn(async move |cx| {
        while let Some((track, bytes)) = downloads.next().await {
            cx.update(|cx| {
                CachedTracks::global(cx).update(cx, |cache, cx| cache.store(track, bytes, cx));
            });
        }
    })
    .detach();

    let progressive = CachedTracks::global(cx).read(cx).progressive_cache();
    let (finished_sender, mut finished) = mpsc::unbounded::<()>();
    let starter = progressive.clone();
    let sender = finished_sender.clone();
    player::audio::buffer::set_progressive_cache(move |track, content_length, itag| {
        let cache = starter.clone();
        let sender = sender.clone();
        cache
            .begin(track.clone(), content_length, itag, move || {
                let _ = sender.unbounded_send(());
            })
            .map(|writer| Box::new(ProgressiveSink(writer)) as Box<dyn CacheSink>)
    });
    let reader = progressive.clone();
    let writer = progressive;
    player::audio::buffer::set_head_cache(
        move |video_id, itag| reader.head_bytes(video_id, itag),
        move |video_id, itag, bytes, total| writer.store_head_bytes(video_id, itag, bytes, total),
    );
    cx.spawn(async move |cx| {
        while finished.next().await.is_some() {
            cx.update(|cx| {
                CachedTracks::global(cx).update(cx, |cache, cx| cache.refresh(cx));
            });
        }
    })
    .detach();
}

fn connect_youtube_library(cx: &mut App) {
    let library = YoutubeLibrary::global(cx);
    cx.subscribe(&library, |_, event, cx| match event {
        YoutubeLibraryEvent::LikeConfirmed { liked } => {
            let (key, variant) = if *liked {
                ("common.added_to_favorites", ToastVariant::Checkmark)
            } else {
                ("common.removed_from_favorites", ToastVariant::Info)
            };
            show_toast(cx, t(key), variant, ToastOptions::default());
        }
        YoutubeLibraryEvent::LikeUnverified => {
            show_toast(
                cx,
                t("common.youtube_mutation_unverified"),
                ToastVariant::Error,
                ToastOptions::default(),
            );
        }
        YoutubeLibraryEvent::LikeFailed(error) => {
            let message = error.to_string();
            show_toast(
                cx,
                t_with("common.youtube_mutation_failed", &[("error", &message)]),
                ToastVariant::Error,
                ToastOptions::default(),
            );
        }
        YoutubeLibraryEvent::PlaylistTrackAdded { playlist_title } => {
            let title = playlist_title
                .clone()
                .unwrap_or_else(|| t("common.youtube_playlist").to_string());
            show_toast(
                cx,
                t("common.added_to_playlist"),
                ToastVariant::Checkmark,
                ToastOptions::default().description(title),
            );
        }
        YoutubeLibraryEvent::PlaylistTrackRemoved { playlist_title } => {
            let title = playlist_title
                .clone()
                .unwrap_or_else(|| t("common.youtube_playlist").to_string());
            show_toast(
                cx,
                t("common.removed_from_playlist"),
                ToastVariant::Info,
                ToastOptions::default().description(title),
            );
        }
        YoutubeLibraryEvent::PlaylistUnverified { .. } => {
            show_toast(
                cx,
                t("common.youtube_mutation_unverified"),
                ToastVariant::Error,
                ToastOptions::default(),
            );
        }
        YoutubeLibraryEvent::PlaylistFailed { error, .. } => {
            let message = error.to_string();
            show_toast(
                cx,
                t_with("common.youtube_mutation_failed", &[("error", &message)]),
                ToastVariant::Error,
                ToastOptions::default(),
            );
        }
    })
    .detach();
}

fn connect_hidden(cx: &mut App) {
    let hidden = Arc::new(RwLock::new(Vec::new()));
    let library = Library::global(cx);
    *hidden.write() = library.read(cx).hidden().to_vec();
    let copy = hidden.clone();
    cx.observe(&library, move |library, cx| {
        let items = library.read(cx).hidden().to_vec();
        if *copy.read() != items {
            *copy.write() = items;
            Player::global(cx).update(cx, |player, cx| player.drop_hidden(cx));
        }
    })
    .detach();
    player::set_hidden_filter(move |track| {
        crate::state::hidden_store::is_hidden_track(track, &hidden.read())
    });
}
