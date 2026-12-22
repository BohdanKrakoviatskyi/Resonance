//! `ImportLikesModal.tsx`, importing the signed-in YouTube account's likes.

use std::time::Duration;

use gpui::{
    App, AppContext as _, Context, Entity, Global, IntoElement, Render, Task, Window, div,
    prelude::*, px,
};

use super::toast;
use crate::{
    features::library::local::text::counted,
    i18n::{t, t_with},
    innertube::{self, account},
    models::Track,
    runtime,
    state::{Library, YoutubeAuth, youtube_sign_in_store::SignInReason},
    theme::{ActiveTheme as _, text},
    ui::{Dialog, DialogActions, DialogButton, DialogHeader, ToastVariant},
};

const MAX_PAGES: usize = 500;
/// Likes added per turn: each one rewrites the library, so the window gets a turn in between.
const BATCH: usize = 20;

#[derive(Clone, Copy, PartialEq)]
enum Step {
    Ready,
    Reading,
    Adding { done: usize, total: usize },
}

/// The dialog's state; it outlives the dialog so a running import finishes.
pub(super) struct ImportLikes {
    open: bool,
    step: Step,
    error: Option<&'static str>,
    task: Option<Task<()>>,
}

struct Handle(Entity<ImportLikes>);

impl Global for Handle {}

/// The shared state, created on first use.
pub(super) fn state(cx: &mut App) -> Entity<ImportLikes> {
    if let Some(handle) = cx.try_global::<Handle>() {
        return handle.0.clone();
    }
    let entity = cx.new(|_| ImportLikes {
        open: false,
        step: Step::Ready,
        error: None,
        task: None,
    });
    cx.set_global(Handle(entity.clone()));
    entity
}

/// Opens the dialog; signed out, the YouTube sign-in opens instead.
pub fn open_import_likes(cx: &mut App) {
    let auth = YoutubeAuth::global(cx);
    if !auth.read(cx).is_signed_in() {
        auth.update(cx, |auth, cx| auth.show(SignInReason::Manual, cx));
        return;
    }
    state(cx).update(cx, |this, cx| {
        this.open = true;
        this.error = None;
        cx.notify();
    });
}

async fn all_likes() -> innertube::Result<Vec<Track>> {
    let mut tracks = Vec::new();
    let mut continuation = None;
    for _ in 0..MAX_PAGES {
        let (page, next) = account::liked(continuation).await?;
        tracks.extend(page);
        continuation = next;
        if continuation.is_none() {
            break;
        }
    }
    Ok(tracks)
}

impl ImportLikes {
    fn close(&mut self, cx: &mut Context<Self>) {
        self.open = false;
        // reading can be cancelled; what is being added is finished
        if self.step == Step::Reading {
            self.task = None;
            self.step = Step::Ready;
        }
        cx.notify();
    }

    fn start(&mut self, cx: &mut Context<Self>) {
        if self.step != Step::Ready {
            return;
        }
        self.step = Step::Reading;
        self.error = None;
        self.task = Some(cx.spawn(async move |this, cx| {
            let answer = runtime::io(all_likes()).await;
            let tracks = match answer {
                Ok(Ok(tracks)) => tracks,
                failed => {
                    let _ = this.update(cx, |this, cx| {
                        this.step = Step::Ready;
                        this.error = Some(match failed {
                            Ok(Err(error)) => error.message_key(),
                            _ => "common.failed_import_playlist",
                        });
                        cx.notify();
                    });
                    return;
                }
            };
            // oldest first: each like goes to the top of the list
            let fresh: Vec<Track> = cx.update(|cx| {
                let library = Library::global(cx).read(cx);
                tracks
                    .into_iter()
                    .rev()
                    .filter(|track| !track.id.is_empty() && !library.is_liked(&track.id))
                    .collect()
            });
            let total = fresh.len();
            let mut done = 0;
            for batch in fresh.chunks(BATCH) {
                cx.update(|cx| {
                    Library::global(cx).update(cx, |library, cx| {
                        library.like_all(batch, cx);
                    });
                });
                done += batch.len();
                if this
                    .update(cx, |this, cx| {
                        this.step = Step::Adding { done, total };
                        cx.notify();
                    })
                    .is_err()
                {
                    return;
                }
                cx.background_executor()
                    .timer(Duration::from_millis(16))
                    .await;
            }
            let _ = this.update(cx, |this, cx| {
                this.step = Step::Ready;
                this.open = false;
                let message = t_with("common.imported_likes", &[("count", &total.to_string())]);
                toast(cx, message, ToastVariant::Checkmark, None);
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(super) fn is_open(&self) -> bool {
        self.open
    }
}

impl Render for ImportLikes {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let busy = self.step != Step::Ready;
        let label = if busy {
            t("common.importing")
        } else {
            t("common.import_likes")
        };
        let account = match &YoutubeAuth::global(cx).read(cx).status {
            crate::state::YoutubeStatus::SignedIn(info) => info.name.clone(),
            _ => String::new(),
        };
        let progress = match self.step {
            Step::Adding { done, total } => Some(t_with(
                "common.importing_likes",
                &[("done", &done.to_string()), ("total", &total.to_string())],
            )),
            _ => None,
        };
        let this = cx.weak_entity();
        let liked = Library::global(cx).read(cx).liked().len();
        Dialog::new("import-likes")
            .open(self.open)
            .max_width(px(360.))
            .on_close(move |_, cx| {
                let _ = this.update(cx, |this, cx| this.close(cx));
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(14.))
                    .px(px(20.))
                    .pb(px(20.))
                    .child(DialogHeader::new(t("common.import_likes")).description(account))
                    .child(
                        div()
                            .text_size(text::CAPTION)
                            .text_color(cx.colors().text_tertiary)
                            .child(progress.unwrap_or_else(|| {
                                format!(
                                    "{} · {}",
                                    t("library.liked_songs"),
                                    counted("common.songs", liked)
                                )
                                .into()
                            })),
                    )
                    .children(self.error.map(|key| {
                        div()
                            .text_size(text::CAPTION)
                            .text_color(cx.colors().accent_secondary)
                            .child(t(key))
                    }))
                    .child(
                        DialogActions::new().child(
                            DialogButton::new("import-likes-start")
                                .primary()
                                .label(label)
                                .loading(busy)
                                .on_click(cx.listener(|this, _, _, cx| this.start(cx))),
                        ),
                    ),
            )
    }
}
