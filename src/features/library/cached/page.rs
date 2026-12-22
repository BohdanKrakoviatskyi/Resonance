//! `CachedTracksPage.tsx`, `CachedTrackList.tsx` and `CachedSongsCard.tsx`.

use gpui::{AnyElement, App, Context, IntoElement, Subscription, Window};

use crate::{
    features::library::local::{
        text::storage_bytes,
        track_page::{PageKind, TrackPage, empty_state, set_backdrop, square_button},
    },
    i18n::t,
    models::Track,
    state::{CachedTracks, page_backdrop::BackdropOptions},
    ui::LibraryCoverKind,
};

/// The songs kept while listening.
pub type CachedTracksPage = TrackPage<Cached>;

/// The cached songs page has no state of its own.
pub struct Cached;

impl PageKind for Cached {
    const TITLE: &'static str = "library.cached.title";
    const SUBTITLE: &'static str = "library.cached.subtitle";
    const COVER: LibraryCoverKind = LibraryCoverKind::Cached;

    fn create(_: &mut Window, cx: &mut Context<TrackPage<Self>>) -> (Self, Vec<Subscription>) {
        let store = CachedTracks::global(cx);
        let observed = cx.observe(&store, |this, _, cx| this.recompute(false, cx));
        let backdrop = set_backdrop(
            LibraryCoverKind::Cached.asset(),
            BackdropOptions::default(),
            cx,
        );
        (Self, vec![observed, backdrop])
    }

    fn tracks(cx: &App) -> Vec<Track> {
        let store = CachedTracks::global(cx).read(cx);
        store
            .items()
            .iter()
            .map(|item| item.track.clone())
            .collect()
    }

    fn extra_meta(_: &[Track], cx: &App) -> Option<String> {
        Some(storage_bytes(
            CachedTracks::global(cx).read(cx).total_bytes(),
        ))
    }

    fn trailing(_: &TrackPage<Self>, cx: &mut Context<TrackPage<Self>>) -> Vec<AnyElement> {
        if CachedTracks::global(cx).read(cx).items().is_empty() {
            return Vec::new();
        }
        vec![
            square_button("clear-cached", "icons/lu/lu-trash2.svg", 17., cx)
                .tooltip(t("library.cached.clear_all"))
                .on_click(|_, _, cx| {
                    CachedTracks::global(cx).update(cx, |store, cx| store.clear(cx));
                })
                .into_any_element(),
        ]
    }

    fn empty(window: &mut Window, cx: &mut Context<TrackPage<Self>>) -> AnyElement {
        empty_state(
            "icons/mingcute/refresh2-line.svg",
            "library.cached.empty_title",
            "library.cached.empty_subtitle",
            None,
            window,
            cx,
        )
    }
}
