//! What a chosen result does (`handlePlayFromSearch`, `handleNavigateItem`, `openRelease.ts`).

use std::time::Duration;

use gpui::Context;

use super::{
    SearchPanel,
    model::{Hit, HitKind},
};
use crate::{
    innertube::catalog,
    player::Player,
    router::{CollectionKind, Preview, Route, navigate},
    runtime,
    state::{Modals, SearchHistory},
};

/// How long a release is looked up before its page opens anyway.
const QUICK_LOOK: Duration = Duration::from_millis(350);

pub(super) fn close_search(cx: &mut gpui::App) {
    Modals::global(cx).update(cx, |modals, cx| modals.close_search(cx));
}

impl SearchPanel {
    fn remember(hit: &Hit, cx: &mut Context<Self>) {
        let item = hit.history_item();
        SearchHistory::global(cx).update(cx, |history, cx| history.add_item(item, cx));
    }

    /// The row itself: songs play, everything else opens.
    pub(super) fn activate(&mut self, hit: Hit, cx: &mut Context<Self>) {
        self.release = None;
        if hit.kind != HitKind::Track {
            self.open_hit(hit, cx);
            return;
        }
        Self::remember(&hit, cx);
        let track = hit.track;
        let context = format!("{} Radio", track.title);
        let cover = Some(track.cover_url().to_owned()).filter(|url| !url.is_empty());
        Player::global(cx).update(cx, |player, cx| {
            player.play_track(
                track.clone(),
                vec![track],
                Some(context.into()),
                cover.map(Into::into),
                cx,
            );
        });
    }

    /// Goes to the page of an artist, album or playlist.
    pub(super) fn open_hit(&mut self, hit: Hit, cx: &mut Context<Self>) {
        close_search(cx);
        let (kind, track) = (hit.kind, &hit.track);
        // a song's own page does not exist, and there are no profiles to open
        if matches!(kind, HitKind::Track | HitKind::Profile) {
            return;
        }
        Self::remember(&hit, cx);
        let id = track.id.clone();
        if kind == HitKind::Artist {
            navigate(Route::Artist { id: id.into() }, cx);
            return;
        }
        let subtitle = Some(track.artists_line()).filter(|line| !line.is_empty());
        let preview = Preview {
            title: Some(track.title.clone().into()),
            subtitle: subtitle.map(Into::into),
            cover_url: Some(track.cover_url().to_owned())
                .filter(|url| !url.is_empty())
                .map(Into::into),
        };
        let collection = if kind == HitKind::Album {
            CollectionKind::Album
        } else {
            CollectionKind::Playlist
        };
        let route = Route::Collection {
            kind: collection,
            id: id.clone().into(),
            preview,
        };
        if collection == CollectionKind::Playlist {
            navigate(route, cx);
            return;
        }
        // YouTube calls many releases a "Single": only one that really holds one track is played
        let album = id.clone();
        self.release = None;
        self.release = Some(cx.spawn(async move |_, cx| {
            let lookup = runtime::io(async move {
                tokio::time::timeout(QUICK_LOOK, catalog::album(&album)).await
            })
            .await;
            cx.update(|cx| match lookup {
                Ok(Ok(Ok(release))) if release.tracks.len() == 1 => {
                    let cover = release.cover.map(|cover| cover.url.into());
                    Player::global(cx).update(cx, |player, cx| {
                        player.clear_queue(cx);
                        player.play_queue(
                            release.tracks,
                            0,
                            Some(format!("album:{id}").into()),
                            cover,
                            cx,
                        );
                    });
                }
                _ => navigate(route, cx),
            });
        }));
    }
}
