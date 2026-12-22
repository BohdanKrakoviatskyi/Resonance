//! What other layers plug into the player without it depending on them.

use std::{path::PathBuf, sync::Arc};

use parking_lot::RwLock;

use crate::models::Track;

type Resolver = Arc<dyn Fn(&str) -> Option<PathBuf> + Send + Sync>;
type CacheWriter = Arc<dyn Fn(Track, Vec<u8>) + Send + Sync>;
type HiddenFilter = Arc<dyn Fn(&Track) -> bool + Send + Sync>;

static LOCAL: RwLock<Option<Resolver>> = RwLock::new(None);
static CACHE: RwLock<Option<Resolver>> = RwLock::new(None);
static WRITER: RwLock<Option<CacheWriter>> = RwLock::new(None);
static HIDDEN: RwLock<Option<HiddenFilter>> = RwLock::new(None);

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

pub(super) fn local_file(id: &str) -> Option<PathBuf> {
    let resolver = LOCAL.read().clone()?;
    resolver(id)
}

pub(super) fn cached_file(id: &str) -> Option<PathBuf> {
    let resolver = CACHE.read().clone()?;
    resolver(id).filter(|path| path.is_file())
}

pub(super) fn cache_writer(track: &Track) -> Option<super::audio::buffer::OnComplete> {
    const LONGEST_CACHED_MS: u64 = 20 * 60 * 1000;
    let writer = WRITER.read().clone()?;
    if track.duration_ms > LONGEST_CACHED_MS {
        return None;
    }
    let track = track.clone();
    Some(Box::new(move |bytes| writer(track, bytes)))
}

pub(super) fn is_hidden(track: &Track) -> bool {
    let filter = HIDDEN.read().clone();
    filter.is_some_and(|hidden| hidden(track))
}
