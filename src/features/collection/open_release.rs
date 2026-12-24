//! `openRelease.ts`: a release that holds one track plays; the rest open as a page.

use std::{
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use futures::future::{Either, select};
use gpui::{App, SharedString};

use super::cache;
use crate::{
    models::{CollectionDetails, ReleaseType},
    player::Player,
    router::{self, CollectionKind, Preview, Route},
    runtime,
};

/// How long a release of unknown size may delay opening its page.
const QUICK_LOOK: Duration = Duration::from_millis(350);
/// The newest release click; a lookup that finishes later must not navigate.
static GENERATION: AtomicU64 = AtomicU64::new(0);

/// What a list knows about a release.
#[derive(Clone, Copy, Debug, Default)]
pub struct ReleaseHint {
    pub release_type: Option<ReleaseType>,
    pub track_count: Option<u32>,
}

/// `None` when only the page can tell.
pub fn is_single_release(hint: ReleaseHint) -> Option<bool> {
    if hint.release_type == Some(ReleaseType::Single) || hint.track_count == Some(1) {
        return Some(true);
    }
    if hint.release_type == Some(ReleaseType::Ep) || hint.track_count.is_some_and(|n| n > 1) {
        return Some(false);
    }
    None
}

/// Plays `data` from its first track that can play.
pub fn play_release(id: &str, data: &CollectionDetails, cx: &mut App) {
    let Some(first) = data.tracks.iter().find(|track| !track.unavailable).cloned() else {
        return;
    };
    let context = SharedString::from(format!("album:{id}"));
    let cover = data
        .cover
        .as_ref()
        .map(|cover| SharedString::from(cover.url.clone()));
    let tracks = data.tracks.clone();
    Player::global(cx).update(cx, |player, cx| {
        player.clear_queue(cx);
        player.play_track(first, tracks, Some(context), cover, cx);
    });
}

/// Opens the album page of `id`, or plays it when it is a one track single.
pub fn open_release(id: SharedString, preview: Preview, hint: ReleaseHint, cx: &mut App) {
    let generation = GENERATION.fetch_add(1, Ordering::Relaxed) + 1;
    let route = Route::Collection {
        kind: CollectionKind::Album,
        id: id.clone(),
        preview,
    };
    let single = is_single_release(hint);
    if single == Some(false) {
        router::navigate(route, cx);
        return;
    }
    let lookup = runtime::io(cache::fetch(CollectionKind::Album, id.to_string()));
    cx.spawn(async move |cx| {
        let data: Option<Arc<CollectionDetails>> = if single == Some(true) {
            lookup.await.ok().and_then(Result::ok)
        } else {
            let timer = cx.background_executor().timer(QUICK_LOOK);
            match select(lookup, timer).await {
                Either::Left((answer, _)) => answer.ok().and_then(Result::ok),
                Either::Right((_, lookup)) => {
                    // the page that opens now takes the answer from the cache
                    cx.background_executor()
                        .spawn(async move { lookup.await.ok() })
                        .detach();
                    None
                }
            }
        };
        cx.update(|cx| {
            if GENERATION.load(Ordering::Relaxed) != generation {
                return;
            }
            match data {
                // youtube calls many multi-track releases a "Single", so only one real track plays
                Some(data) if data.tracks.len() == 1 => play_release(&id, &data, cx),
                _ => router::navigate(route, cx),
            }
        });
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hints() {
        let hint = |release_type, track_count| ReleaseHint {
            release_type,
            track_count,
        };
        assert_eq!(is_single_release(hint(None, None)), None);
        assert_eq!(
            is_single_release(hint(Some(ReleaseType::Single), Some(3))),
            Some(true)
        );
        assert_eq!(
            is_single_release(hint(Some(ReleaseType::Ep), None)),
            Some(false)
        );
        assert_eq!(
            is_single_release(hint(Some(ReleaseType::Album), Some(1))),
            Some(true)
        );
        assert_eq!(is_single_release(hint(None, Some(8))), Some(false));
    }
}
