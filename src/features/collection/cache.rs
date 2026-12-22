//! The collection half of `useCollection.ts`: pages are kept for five minutes and concurrent
//! requests for one page share the answer.

use std::{
    collections::HashMap,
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

#[derive(Default)]
struct Entry {
    cell: Arc<OnceCell<(Instant, Arc<CollectionDetails>)>>,
    /// The last answer, shown while a stale page is fetched again.
    last: Option<Arc<CollectionDetails>>,
}

type Key = (CollectionKind, String);

static CACHE: LazyLock<Mutex<HashMap<(bool, String), Entry>>> = LazyLock::new(Default::default);

fn slot((kind, id): &Key) -> (bool, String) {
    (*kind == CollectionKind::Album, id.clone())
}

/// The page as last seen, however old.
pub fn cached(kind: CollectionKind, id: &str) -> Option<Arc<CollectionDetails>> {
    let cache = CACHE.lock();
    let entry = cache.get(&slot(&(kind, id.to_owned())))?;
    entry
        .cell
        .get()
        .map(|(_, data)| data.clone())
        .or_else(|| entry.last.clone())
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
    let cell = {
        let mut cache = CACHE.lock();
        if cache.len() >= KEPT && !cache.contains_key(&slot(&key)) {
            cache.clear();
        }
        let entry = cache.entry(slot(&key)).or_default();
        if let Some((at, data)) = entry.cell.get()
            && at.elapsed() > STALE
        {
            entry.last = Some(data.clone());
            entry.cell = Arc::default();
        }
        entry.cell.clone()
    };
    cell.get_or_try_init(|| async {
        let data = load(key.0, &key.1).await?;
        Ok((Instant::now(), Arc::new(data)))
    })
    .await
    .map(|(_, data)| data.clone())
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
