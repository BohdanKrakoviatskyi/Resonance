//! The collection half of `useCollection.ts`: pages are kept for five minutes and concurrent
//! requests for one page share the answer.

use std::{
    collections::{HashMap, VecDeque},
    sync::{Arc, LazyLock},
    time::{Duration, Instant},
};

use parking_lot::Mutex;
use tokio::sync::OnceCell;

use crate::{
    innertube::{self, account, auth, catalog},
    models::CollectionDetails,
    router::CollectionKind,
    runtime, soundcloud,
};

const STALE: Duration = Duration::from_secs(5 * 60);
const KEPT: usize = 40;
const MAX_TRACKS: usize = 4000;

type Slot = (bool, String);
type Key = (CollectionKind, String);

#[derive(Default)]
struct Entry {
    cell: Arc<OnceCell<(Instant, Arc<CollectionDetails>)>>,
    /// The last answer, shown while a stale page is fetched again.
    last: Option<Arc<CollectionDetails>>,
    tracks: usize,
}

impl Entry {
    fn tracks(&self) -> usize {
        self.cell
            .get()
            .map_or_else(|| self.last.as_ref().map_or(0, |data| data.tracks.len()), |_| self.tracks)
    }
}

#[derive(Default)]
struct Cache {
    entries: HashMap<Slot, Entry>,
    order: VecDeque<Slot>,
    tracks: usize,
}

impl Cache {
    fn touch(&mut self, key: &Slot) {
        if let Some(at) = self.order.iter().position(|slot| slot == key)
            && let Some(slot) = self.order.remove(at)
        {
            self.order.push_back(slot);
        }
    }

    fn evict_lru(&mut self, keep: &Slot) {
        while let Some(oldest) = self.order.front().cloned() {
            if self.entries.len() <= KEPT && self.tracks <= MAX_TRACKS {
                break;
            }
            if &oldest == keep {
                self.order.rotate_left(1);
                if self.order.front() == Some(&oldest) {
                    break;
                }
                continue;
            }
            self.order.pop_front();
            if let Some(entry) = self.entries.remove(&oldest) {
                self.tracks = self.tracks.saturating_sub(entry.tracks());
            }
        }
    }
}

static CACHE: LazyLock<Mutex<Cache>> = LazyLock::new(Default::default);

fn slot((kind, id): &Key) -> Slot {
    (*kind == CollectionKind::Album, id.clone())
}

/// The page as last seen, however old.
pub fn cached(kind: CollectionKind, id: &str) -> Option<Arc<CollectionDetails>> {
    let key = slot(&(kind, id.to_owned()));
    let mut cache = CACHE.lock();
    let entry = cache.entries.get(&key)?;
    let found = entry
        .cell
        .get()
        .map(|(_, data)| data.clone())
        .or_else(|| entry.last.clone());
    cache.touch(&key);
    found
}

async fn load(kind: CollectionKind, id: &str) -> innertube::Result<CollectionDetails> {
    match kind {
        CollectionKind::Album => catalog::album(id).await,
        CollectionKind::Playlist if soundcloud::account::is_soundcloud_id(id) => {
            let id = soundcloud::account::native_playlist_id(id);
            soundcloud::account::playlist(id.ok_or(innertube::Error::NotFound)?).await
        }
        CollectionKind::Playlist => match catalog::playlist(id).await {
            // the user's own playlists have no public page
            Err(_) if auth::is_signed_in() => account::playlist(id).await,
            answer => answer,
        },
    }
}

/// The page, from the cache when it is fresh. Runs on the network runtime.
pub async fn fetch(kind: CollectionKind, id: String) -> innertube::Result<Arc<CollectionDetails>> {
    let key = (kind, id);
    let slot_key = slot(&key);
    let cell = {
        let mut cache = CACHE.lock();
        cache.evict_lru(&slot_key);
        let entry = cache.entries.entry(slot_key.clone()).or_default();
        if let Some((at, data)) = entry.cell.get()
            && at.elapsed() > STALE
        {
            entry.last = Some(data.clone());
            entry.cell = Arc::default();
        }
        let cell = entry.cell.clone();
        cache.touch(&slot_key);
        cell
    };
    let answer = cell
        .get_or_try_init(|| async {
            let data = load(key.0, &key.1).await?;
            Ok((Instant::now(), Arc::new(data)))
        })
        .await;
    match answer {
        Ok((_, data)) => {
            let data = data.clone();
            let mut cache = CACHE.lock();
            let previous = if let Some(entry) = cache.entries.get_mut(&slot_key)
                && Arc::ptr_eq(&entry.cell, &cell)
            {
                // the fresh page replaces the copy shown while it was loading
                let previous = entry.tracks;
                entry.last = None;
                entry.tracks = data.tracks.len();
                Some(previous)
            } else {
                None
            };
            if let Some(previous) = previous {
                cache.tracks = cache.tracks.saturating_sub(previous) + data.tracks.len();
            }
            cache.evict_lru(&slot_key);
            Ok(data)
        }
        Err(error) => Err(error),
    }
}

/// Starts loading a page the pointer is pressing on.
pub fn prefetch(kind: CollectionKind, id: &str) {
    let id = id.to_owned();
    runtime::detach(async move {
        if let Err(error) = fetch(kind, id).await {
            log::debug!("prefetch: {error}");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(tracks: usize) -> Entry {
        let mut data = CollectionDetails::default();
        data.tracks = vec![Default::default(); tracks];
        Entry {
            cell: {
                let cell = OnceCell::new();
                let _ = cell.set((Instant::now(), Arc::new(data)));
                Arc::new(cell)
            },
            last: None,
            tracks,
        }
    }

    #[test]
    fn trims_old_pages_when_the_count_or_tracks_grow() {
        let mut cache = Cache::default();
        for index in 0..KEPT + 1 {
            let key = (false, format!("page-{index}"));
            cache.entries.insert(key.clone(), entry(100));
            cache.order.push_back(key);
        }
        cache.tracks = (KEPT + 1) * 100;
        let newest = (false, format!("page-{KEPT}"));
        cache.evict_lru(&newest);
        assert_eq!(cache.entries.len(), KEPT);
        assert!(!cache.entries.contains_key(&(false, "page-0".to_string())));
        assert!(cache.entries.contains_key(&newest));

        cache.tracks = MAX_TRACKS + 1;
        cache.evict_lru(&newest);
        assert!(cache.tracks <= MAX_TRACKS);
    }
}
