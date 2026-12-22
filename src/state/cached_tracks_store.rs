//! Port of `library/cached/store/cachedTracksStore.ts` and the limit of `audioCache.ts`.

use std::{collections::HashMap, path::PathBuf, sync::Arc};

use gpui::{App, AppContext as _, Context};
use parking_lot::Mutex;

use super::audio_cache::{AudioCache, DEFAULT_LIMIT_BYTES, clamp_limit};
use crate::{models::Track, storage};

pub const LIMIT_KEY: &str = "liner_audio_cache_limit_bytes";
pub const VISIBLE_ONLINE_KEY: &str = "liner_cached_songs_online";

/// One song in the cache.
#[derive(Clone, Debug, PartialEq)]
pub struct CachedTrack {
    pub track: Track,
    pub bytes: u64,
    /// Unix milliseconds.
    pub last_played_at: i64,
}

type Snapshot = (Vec<CachedTrack>, HashMap<String, PathBuf>);

fn snapshot(cache: &AudioCache) -> Snapshot {
    let mut items: Vec<_> = cache
        .entries
        .iter()
        .map(|entry| CachedTrack {
            track: entry.track.clone(),
            bytes: entry.bytes,
            last_played_at: entry.last_played_at,
        })
        .collect();
    items.sort_by_key(|item| std::cmp::Reverse(item.last_played_at));
    let paths = cache
        .entries
        .iter()
        .map(|entry| (entry.track.id.clone(), cache.path_of(entry)))
        .collect();
    (items, paths)
}

/// The audio cache, most recently played first.
pub struct CachedTracks {
    cache: Arc<Mutex<AudioCache>>,
    items: Vec<CachedTrack>,
    paths: HashMap<String, PathBuf>,
    limit_bytes: u64,
    visible_online: bool,
    /// Bumped by a clear: writes started before it are dropped.
    generation: Arc<Mutex<u64>>,
}

global_store!(CachedTracks);

pub(super) fn init(cx: &mut App) {
    let cache = AudioCache::open(storage::data_dir().join("audio-cache"));
    let (items, paths) = snapshot(&cache);
    let store = CachedTracks {
        cache: Arc::new(Mutex::new(cache)),
        items,
        paths,
        limit_bytes: storage::load(LIMIT_KEY).map_or(DEFAULT_LIMIT_BYTES, clamp_limit),
        visible_online: storage::load(VISIBLE_ONLINE_KEY).unwrap_or(true),
        generation: Arc::default(),
    };
    super::install(store, cx);
}

impl CachedTracks {
    pub fn items(&self) -> &[CachedTrack] {
        &self.items
    }

    pub fn total_bytes(&self) -> u64 {
        self.items.iter().map(|item| item.bytes).sum()
    }

    /// `0` is unlimited.
    pub fn limit_bytes(&self) -> u64 {
        self.limit_bytes
    }

    pub fn visible_online(&self) -> bool {
        self.visible_online
    }

    pub fn is_cached(&self, video_id: &str) -> bool {
        self.paths.contains_key(video_id)
    }

    /// The cached file of a video; call `touch` when it is played.
    pub fn path_for(&self, video_id: &str) -> Option<PathBuf> {
        self.paths.get(video_id).cloned()
    }

    fn run(&mut self, work: impl FnOnce(&mut AudioCache) + Send + 'static, cx: &mut Context<Self>) {
        let cache = self.cache.clone();
        let work = cx.background_spawn(async move {
            let mut cache = cache.lock();
            work(&mut cache);
            snapshot(&cache)
        });
        cx.spawn(async move |this, cx| {
            let (items, paths) = work.await;
            let _ = this.update(cx, |this, cx| {
                this.items = items;
                this.paths = paths;
                cx.notify();
            });
        })
        .detach();
    }

    /// Writes a fully downloaded audio file and evicts what no longer fits.
    pub fn store(&mut self, track: Track, bytes: Vec<u8>, cx: &mut Context<Self>) {
        if track.id.is_empty() || track.is_local() {
            return;
        }
        let generation = self.generation.clone();
        let started = *generation.lock();
        let limit = self.limit_bytes;
        self.run(
            move |cache| {
                if *generation.lock() != started {
                    return;
                }
                if let Err(error) = cache.store(track, &bytes) {
                    log::warn!("audio cache: {error}");
                }
                cache.enforce_limit(limit);
            },
            cx,
        );
    }

    pub fn touch(&mut self, video_id: &str, cx: &mut Context<Self>) {
        let id = video_id.to_owned();
        self.run(move |cache| cache.touch(&id), cx);
    }

    pub fn remove(&mut self, video_id: &str, cx: &mut Context<Self>) {
        self.items.retain(|item| item.track.id != video_id);
        self.paths.remove(video_id);
        cx.notify();
        let id = video_id.to_owned();
        self.run(move |cache| cache.remove(&id), cx);
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        *self.generation.lock() += 1;
        self.items.clear();
        self.paths.clear();
        cx.notify();
        self.run(AudioCache::clear, cx);
    }

    pub fn set_limit_bytes(&mut self, bytes: u64, cx: &mut Context<Self>) {
        self.limit_bytes = clamp_limit(bytes);
        storage::save(LIMIT_KEY, &self.limit_bytes);
        let limit = self.limit_bytes;
        cx.notify();
        self.run(
            move |cache| {
                cache.enforce_limit(limit);
            },
            cx,
        );
    }

    pub fn set_visible_online(&mut self, visible: bool, cx: &mut Context<Self>) {
        self.visible_online = visible;
        storage::save(VISIBLE_ONLINE_KEY, &visible);
        cx.notify();
    }
}
