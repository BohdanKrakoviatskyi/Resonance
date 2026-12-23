//! What other layers plug into the player without it depending on them.

use std::{path::PathBuf, sync::Arc};

use parking_lot::RwLock;

use super::audio::buffer::CacheSink;
use crate::models::Track;

type Resolver = Arc<dyn Fn(&str) -> Option<PathBuf> + Send + Sync>;
type CacheWriter = Arc<dyn Fn(Track, Vec<u8>) + Send + Sync>;
type HiddenFilter = Arc<dyn Fn(&Track) -> bool + Send + Sync>;
type ProgressiveStarter = Arc<dyn Fn(&Track, u64, u32) -> Option<Box<dyn CacheSink>> + Send + Sync>;
type HeadReader = Arc<dyn Fn(&str, u32) -> Option<(Vec<u8>, u64)> + Send + Sync>;
type HeadWriter = Arc<dyn Fn(&str, u32, &[u8], u64) + Send + Sync>;

static LOCAL: RwLock<Option<Resolver>> = RwLock::new(None);
static CACHE: RwLock<Option<Resolver>> = RwLock::new(None);
static WRITER: RwLock<Option<CacheWriter>> = RwLock::new(None);
static HIDDEN: RwLock<Option<HiddenFilter>> = RwLock::new(None);
static PROGRESSIVE: RwLock<Option<ProgressiveStarter>> = RwLock::new(None);
static HEAD_READER: RwLock<Option<HeadReader>> = RwLock::new(None);
static HEAD_WRITER: RwLock<Option<HeadWriter>> = RwLock::new(None);

const LONGEST_CACHED_MS: u64 = 20 * 60 * 1000;

/// The file of a `local:<hash>` track id. Called on the UI thread.
pub fn set_local_resolver(resolver: impl Fn(&str) -> Option<PathBuf> + Send + Sync + 'static) {
    *LOCAL.write() = Some(Arc::new(resolver));
}

/// The cached audio file of a video id. Called on the UI thread.
pub fn set_cache_resolver(resolver: impl Fn(&str) -> Option<PathBuf> + Send + Sync + 'static) {
    *CACHE.write() = Some(Arc::new(resolver));
}

/// Receives the whole m4a of a streamed track (up to 20 minutes long) on a background thread.
pub fn set_cache_writer(writer: impl Fn(Track, Vec<u8>) + Send + Sync + 'static) {
    *WRITER.write() = Some(Arc::new(writer));
}

/// Which tracks radio, mixes and autoplay must leave out.
pub fn set_hidden_filter(filter: impl Fn(&Track) -> bool + Send + Sync + 'static) {
    *HIDDEN.write() = Some(Arc::new(filter));
}

pub fn set_progressive_cache(
    starter: impl Fn(&Track, u64, u32) -> Option<Box<dyn CacheSink>> + Send + Sync + 'static,
) {
    *PROGRESSIVE.write() = Some(Arc::new(starter));
}

pub fn set_head_cache(
    reader: impl Fn(&str, u32) -> Option<(Vec<u8>, u64)> + Send + Sync + 'static,
    writer: impl Fn(&str, u32, &[u8], u64) + Send + Sync + 'static,
) {
    *HEAD_READER.write() = Some(Arc::new(reader));
    *HEAD_WRITER.write() = Some(Arc::new(writer));
}

#[cfg(test)]
pub(super) fn clear_cache_hooks() {
    *PROGRESSIVE.write() = None;
    *HEAD_READER.write() = None;
    *HEAD_WRITER.write() = None;
}

pub(super) fn local_file(id: &str) -> Option<PathBuf> {
    let resolver = LOCAL.read().clone()?;
    resolver(id)
}

pub(super) fn cached_file(id: &str) -> Option<PathBuf> {
    let resolver = CACHE.read().clone()?;
    resolver(id).filter(|path| path.is_file())
}

pub(super) fn cache_writer(track: &Track) -> Option<super::audio::buffer::OnComplete> {
    let writer = WRITER.read().clone()?;
    if track.duration_ms > LONGEST_CACHED_MS {
        return None;
    }
    let track = track.clone();
    Some(Box::new(move |bytes| writer(track, bytes)))
}

pub(super) fn progressive_cache(
    track: &Track,
    content_length: u64,
    itag: u32,
) -> Option<Box<dyn CacheSink>> {
    if track.duration_ms > LONGEST_CACHED_MS {
        return None;
    }
    let starter = PROGRESSIVE.read().clone()?;
    starter(track, content_length, itag)
}

pub(super) fn head_bytes(video_id: &str, itag: u32) -> Option<(Vec<u8>, u64)> {
    let reader = HEAD_READER.read().clone()?;
    reader(video_id, itag)
}

pub(super) fn store_head_bytes(video_id: &str, itag: u32, bytes: &[u8], total: u64) {
    let writer = HEAD_WRITER.read().clone();
    if let Some(writer) = writer {
        writer(video_id, itag, bytes, total);
    }
}

pub(super) fn is_hidden(track: &Track) -> bool {
    let filter = HIDDEN.read().clone();
    filter.is_some_and(|hidden| hidden(track))
}
