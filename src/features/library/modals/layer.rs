//! Draws the library dialog named by `Modals::open`.

use gpui::{
    AnyElement, AnyView, AppContext as _, Context, IntoElement, Render, Subscription, Window, div,
    prelude::*,
};

use super::{
    add_to_playlist::AddToPlaylist,
    confirm,
    create_playlist::CreatePlaylist,
    import_likes::{self, ImportLikes},
    import_review::ImportReviewDialog,
};
use crate::state::{Library, Modal, Modals};

/// The library's dialogs; mounted once by the shell.
pub struct LibraryModals {
    /// The dialog `view` was built for.
    current: Option<Modal>,
    view: Option<AnyView>,
    likes: gpui::Entity<ImportLikes>,
    _subscriptions: Vec<Subscription>,
}

impl LibraryModals {
    pub fn new(_: &mut Window, cx: &mut Context<Self>) -> Self {
        let modals = Modals::global(cx);
        let likes = import_likes::state(cx);
        let subscriptions = vec![
            cx.observe(&modals, |this, _, cx| this.sync(cx)),
            cx.observe(&likes, |_, _, cx| cx.notify()),
            cx.observe(&Library::global(cx), |_, _, cx| cx.notify()),
        ];
        let mut this = Self {
            current: None,
            view: None,
            likes,
            _subscriptions: subscriptions,
        };
        this.sync(cx);
        this
    }

    /// Builds the form of a newly opened dialog, with fresh fields.
    fn sync(&mut self, cx: &mut Context<Self>) {
        let open = Modals::global(cx).read(cx).open.clone();
        if open == self.current {
            return;
        }
        self.current = open.clone();
        self.view = match open {
            Some(Modal::AddToPlaylist { track, album }) => {
                Some(cx.new(|cx| AddToPlaylist::new(track, album, cx)).into())
            }
            Some(Modal::CreatePlaylist {
                initial_url,
                pending_track,
                pending_album,
            }) => Some(
                cx.new(|cx| CreatePlaylist::new(initial_url, pending_track, pending_album, cx))
                    .into(),
            ),
            Some(Modal::ImportReview { job_id }) => {
                Some(cx.new(|cx| ImportReviewDialog::new(job_id, cx)).into())
            }
            _ => None,
        };
        cx.notify();
    }
}

impl Render for LibraryModals {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let confirmation: Option<AnyElement> = match &self.current {
            Some(Modal::AddToLibrary(item)) => Some(confirm::add_to_library(item, cx)),
            Some(Modal::RemoveFromLibrary(detail)) => {
                Some(confirm::remove_from_library(detail, cx))
            }
            Some(Modal::RemoveFromPlaylist(detail)) => {
                Some(confirm::remove_from_playlist(detail, cx))
            }
            _ => None,
        };
        let likes = self.likes.read(cx).is_open().then(|| self.likes.clone());
        div()
            .children(confirmation)
            .children(self.view.clone())
            .children(likes)
    }
}
