//! Renaming, describing and the cover of a playlist (`usePlaylistCover.tsx`).

use std::path::PathBuf;

use gpui::{
    AppContext as _, Context, Entity, PathPromptOptions, Styled as _, Subscription, Window, px,
};

use super::PlaylistPage;
use crate::{
    i18n::t,
    state::{
        Library, Modals, SavedKind,
        library::LibraryEvent,
        modal_store::{Modal, RemoveLibraryDetail},
    },
    ui::{TextInput, TextInputEvent, ToastOptions, ToastVariant, show_toast},
    util::cover,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Field {
    Title,
    Description,
}

pub(super) struct Editing {
    pub field: Field,
    pub input: Entity<TextInput>,
    _subscription: Subscription,
}

fn toast(key: &str, variant: ToastVariant, cx: &mut gpui::App) {
    show_toast(cx, t(key), variant, ToastOptions::default());
}

impl PlaylistPage {
    pub(super) fn edit(&mut self, field: Field, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = &self.view else {
            return;
        };
        let text = match field {
            Field::Title => view.title.to_string(),
            Field::Description => view.description.clone(),
        };
        // the field takes its size from itself, the face and weight from around it
        let size = match field {
            Field::Title => px(48.),
            Field::Description => crate::theme::text::HEADING,
        };
        let input = cx.new(|cx| TextInput::new(cx).with_text(text).bare().text_size(size));
        let subscription = cx.subscribe(&input, |this: &mut Self, _, event, cx| match event {
            TextInputEvent::Submit | TextInputEvent::Blur => this.commit_edit(cx),
            TextInputEvent::Escape => {
                this.editing = None;
                cx.notify();
            }
            _ => {}
        });
        input.update(cx, |input, cx| input.focus(window, cx));
        self.editing = Some(Editing {
            field,
            input,
            _subscription: subscription,
        });
        cx.notify();
    }

    fn commit_edit(&mut self, cx: &mut Context<Self>) {
        let Some(editing) = self.editing.take() else {
            return;
        };
        let value = editing.input.read(cx).text().trim().to_owned();
        let Some(view) = &self.view else {
            return;
        };
        let (title, description) = match editing.field {
            Field::Title if value.is_empty() || value == view.title.as_ref() => {
                return cx.notify();
            }
            Field::Title => (value, view.description.clone()),
            Field::Description if value == view.description => return cx.notify(),
            // an empty title keeps the old one
            Field::Description => (String::new(), value),
        };
        let id = self.id.clone();
        Library::global(cx).update(cx, |library, cx| {
            library.update_playlist(&id, &title, Some(&description), cx);
        });
        cx.notify();
    }

    pub(super) fn pick_cover(&mut self, cx: &mut Context<Self>) {
        if self.cover_busy {
            return;
        }
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        self.picker = Some(cx.spawn(async move |this, cx| {
            let picked = match paths.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                Ok(Err(error)) => {
                    log::warn!("cover picker: {error}");
                    None
                }
                _ => None,
            };
            if let Some(path) = picked {
                let _ = this.update(cx, |this, cx| this.accept_cover(path, cx));
            }
        }));
    }

    /// A picked or dropped file.
    pub(super) fn accept_cover(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if self.cover_busy {
            return;
        }
        if let Err(key) = cover::check_picked_file(&path) {
            return toast(key, ToastVariant::Error, cx);
        }
        self.cover_busy = true;
        let id = self.id.clone();
        Library::global(cx).update(cx, |library, cx| {
            library.set_playlist_cover(&id, Some(path), cx);
        });
        cx.notify();
    }

    pub(super) fn remove_cover(&mut self, cx: &mut Context<Self>) {
        let id = self.id.clone();
        Library::global(cx).update(cx, |library, cx| {
            library.set_playlist_cover(&id, None, cx);
        });
    }

    pub(super) fn on_cover_event(&mut self, event: &LibraryEvent, cx: &mut Context<Self>) {
        match event {
            LibraryEvent::CoverUpdated(id) if *id == self.id.as_ref() => {
                self.cover_busy = false;
                toast("playlist.cover.updated", ToastVariant::Success, cx);
            }
            LibraryEvent::CoverRemoved(id) if *id == self.id.as_ref() => {
                toast("playlist.cover.removed", ToastVariant::Success, cx);
            }
            LibraryEvent::CoverFailed(error) if self.cover_busy => {
                self.cover_busy = false;
                toast(error.key(), ToastVariant::Error, cx);
            }
            _ => return,
        }
        cx.notify();
    }

    /// Asks before deleting.
    pub(super) fn confirm_delete(&mut self, cx: &mut Context<Self>) {
        let Some(view) = &self.view else {
            return;
        };
        let detail = RemoveLibraryDetail {
            id: self.id.to_string(),
            title: view.title.to_string(),
            cover_url: self
                .cover_url()
                .map(|url| url.to_string())
                .unwrap_or_default(),
            kind: SavedKind::Playlist,
            subtitle: None,
            is_owned: Some(true),
        };
        Modals::global(cx).update(cx, |modals, cx| {
            modals.show(Modal::RemoveFromLibrary(detail), cx);
        });
    }
}
