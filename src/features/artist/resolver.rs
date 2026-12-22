//! `artistResolver.ts`: the channel of an artist known by name only.

use std::{
    collections::HashMap,
    sync::{Arc, LazyLock},
};

use parking_lot::Mutex;
use tokio::sync::OnceCell;

use crate::{
    innertube::catalog,
    models::{SearchResult, SearchType},
};

type Cell = Arc<OnceCell<Option<String>>>;

static RESOLVED: LazyLock<Mutex<HashMap<String, Cell>>> = LazyLock::new(Default::default);

fn normalized(name: &str) -> String {
    name.trim().to_lowercase()
}

/// An id YouTube can open.
pub fn is_artist_id(id: &str) -> bool {
    !id.is_empty() && id != "unknown"
}

/// What an earlier search found: `Some(None)` when there is no such artist.
pub fn cached_artist_id(name: &str) -> Option<Option<String>> {
    RESOLVED.lock().get(&normalized(name))?.get().cloned()
}

/// Searches for the artist, once per name; a failed search is tried again next time.
/// Runs on the network runtime.
pub async fn resolve_artist_id(name: String) -> Option<String> {
    let wanted = normalized(&name);
    if wanted.is_empty() {
        return None;
    }
    let cell = RESOLVED.lock().entry(wanted.clone()).or_default().clone();
    cell.get_or_try_init(|| async {
        let results = catalog::search(&name, SearchType::Artist).await?;
        let mut artists = results.into_iter().filter_map(|result| match result {
            SearchResult::Artist { id, name, .. } => Some((id, name)),
            _ => None,
        });
        let first = artists.next();
        let exact = first
            .iter()
            .cloned()
            .chain(artists)
            .find(|(_, name)| normalized(name) == wanted);
        Ok::<_, crate::innertube::Error>(
            exact
                .or(first)
                .map(|(id, _)| id)
                .filter(|id| is_artist_id(id)),
        )
    })
    .await
    .ok()
    .cloned()
    .flatten()
}
