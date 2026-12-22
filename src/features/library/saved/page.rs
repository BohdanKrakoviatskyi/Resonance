//! `SavedLikesPage.tsx`: the liked songs downloaded to this device.

use gpui::{AnyElement, App, Context, Subscription, Window};

use crate::{
    features::library::local::track_page::{PageKind, TrackPage, empty_state, set_backdrop},
    models::Track,
    state::{SavedTracks, page_backdrop::BackdropOptions},
    ui::LibraryCoverKind,
};

/// The downloaded liked songs.
pub type SavedLikesPage = TrackPage<Saved>;

/// The downloaded likes page has no state of its own.
pub struct Saved;

impl PageKind for Saved {
    const TITLE: &'static str = "library.liked_songs";
    const SUBTITLE: &'static str = "library.saved.subtitle";
    const COVER: LibraryCoverKind = LibraryCoverKind::Likes;

    fn create(_: &mut Window, cx: &mut Context<TrackPage<Self>>) -> (Self, Vec<Subscription>) {
        let store = SavedTracks::global(cx);
        let mut revision = store.read(cx).records().to_vec();
        // the store also notifies for sync progress, which this page does not show
        let observed = cx.observe(&store, move |this, store, cx| {
            let records = store.read(cx).records();
            if records != revision {
                revision = records.to_vec();
                this.recompute(false, cx);
            }
        });
        let options = BackdropOptions {
            blur: Some(56.),
            dim: Some(0.22),
        };
        let backdrop = set_backdrop(LibraryCoverKind::Likes.asset(), options, cx);
        (Self, vec![observed, backdrop])
    }

    fn tracks(cx: &App) -> Vec<Track> {
        SavedTracks::global(cx).read(cx).tracks().to_vec()
    }

    fn empty(window: &mut Window, cx: &mut Context<TrackPage<Self>>) -> AnyElement {
        empty_state(
            "icons/mingcute/heart-line.svg",
            "library.saved.empty_title",
            "library.saved.empty_subtitle",
            None,
            window,
            cx,
        )
    }
}
