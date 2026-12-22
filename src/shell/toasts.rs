//! The toasts of store and player events (`playerEngine.ts`, `useLocalImport.ts`,
//! `usePlaylistCover.tsx`, `importPendingTrack.ts` and the `ImportToastBridge` of `Toast.tsx`).

use std::time::Duration;

use gpui::{App, Context, SharedString, Subscription, WeakEntity};

use super::AppFrame;
use crate::{
    features::library::local::text::counted,
    i18n::{t, t_with},
    player::{Failure, Player, PlayerEvent},
    router::{Route, navigate},
    state::{
        Connectivity, Import, Library, LocalTracks, Modal, Modals,
        import_store::{ImportEvent, ImportJob, ImportStatus},
        library::LibraryEvent,
        local::LocalImportResult,
        local_library_store::LocalImported,
    },
    ui::{ToastAction, ToastOptions, ToastVariant, dismiss_toast, show_toast},
};

const IMPORT_TOAST: &str = "import-job-card";

/// What the import card has been told, so a dismissed card is not posted again.
#[derive(Default)]
pub(super) struct ImportCard {
    posted: Option<(SharedString, SharedString)>,
    dismissed_queued: Option<String>,
    dismissed_progress: Option<String>,
}

/// Turns the events into toasts for as long as the frame lives.
pub(super) fn subscribe(cx: &mut Context<AppFrame>) -> Vec<Subscription> {
    let player = Player::global(cx);
    let library = Library::global(cx);
    let local = LocalTracks::global(cx);
    let import = Import::global(cx);
    let modals = Modals::global(cx);
    vec![
        cx.subscribe(&player, |_, _, event, cx| {
            if let PlayerEvent::Error(failure) = event {
                playback_error(failure, cx);
            }
        }),
        cx.subscribe(&library, |_, _, event, cx| {
            let (key, variant) = match event {
                LibraryEvent::CoverUpdated(_) => ("playlist.cover.updated", ToastVariant::Success),
                LibraryEvent::CoverRemoved(_) => ("playlist.cover.removed", ToastVariant::Success),
                LibraryEvent::CoverFailed(error) => (error.key(), ToastVariant::Error),
            };
            show_toast(cx, t(key), variant, ToastOptions::default());
        }),
        cx.subscribe(&local, |_, _, event: &LocalImported, cx| {
            local_imported(&event.0, cx)
        }),
        cx.subscribe(&import, |_, _, event, cx| {
            if let ImportEvent::PendingTrackAdded { title, added } = event {
                if *added {
                    let mut options = ToastOptions::default();
                    if !title.is_empty() {
                        options = options.description(title.clone());
                    }
                    show_toast(
                        cx,
                        t("common.added_to_playlist"),
                        ToastVariant::Checkmark,
                        options,
                    );
                } else {
                    show_toast(
                        cx,
                        t("common.failed_add_playlist"),
                        ToastVariant::Error,
                        ToastOptions::default(),
                    );
                }
            }
        }),
        cx.observe(&import, |this, _, cx| this.sync_import_toast(cx)),
        cx.observe(&modals, |this, _, cx| this.sync_import_toast(cx)),
    ]
}

fn playback_error(failure: &Failure, cx: &mut App) {
    let title = t(failure.title_key);
    let description = failure
        .description_key
        .map(t)
        .or_else(|| failure.description.clone().map(Into::into));
    let mut options = ToastOptions::default();
    if let Some(description) = description {
        options = options.description(description);
    }
    let variant = if failure.title_key == "connectivity.playback_blocked_toast_title" {
        options = options.id("playback-blocked").action(ToastAction::new(
            t("connectivity.degraded_toast_action"),
            |_, cx| {
                Connectivity::global(cx).update(cx, |this, cx| this.open_modal(cx));
            },
        ));
        ToastVariant::Info
    } else {
        if failure.title_key == "player.youtube_refused_title" {
            // the tracks skipped after it fail the same way: one toast for all of them
            options = options.id("youtube-refused");
        }
        ToastVariant::Error
    };
    show_toast(cx, title, variant, options);
}

fn local_imported(result: &LocalImportResult, cx: &mut App) {
    let (added, duplicates, failed) = (&result.added, result.duplicates, &result.failed);
    if !added.is_empty() {
        let mut options = ToastOptions::default();
        if duplicates > 0 {
            options = options.description(counted("library.local.skipped_duplicates", duplicates));
        } else if let [only] = added.as_slice() {
            options = options.description(only.title.clone());
        }
        show_toast(
            cx,
            counted("library.local.imported", added.len()),
            ToastVariant::Checkmark,
            options,
        );
    } else if duplicates > 0 && failed.is_empty() {
        show_toast(
            cx,
            t("library.local.already_added"),
            ToastVariant::Info,
            ToastOptions::default(),
        );
    }
    if !failed.is_empty() {
        let names: Vec<&str> = failed.iter().take(3).map(String::as_str).collect();
        show_toast(
            cx,
            counted("library.local.import_failed", failed.len()),
            ToastVariant::Error,
            ToastOptions::default().description(names.join(", ")),
        );
    }
}

fn import_title(status: ImportStatus) -> SharedString {
    t(match status {
        ImportStatus::Queued => "import.status_queued",
        ImportStatus::Running => "import.status_running",
        ImportStatus::AwaitingDecision => "import.status_awaiting_decision",
        ImportStatus::Finalizing => "import.status_finalizing",
        ImportStatus::Completed => "import.status_completed",
        ImportStatus::Failed => "import.status_failed",
    })
}

fn import_subtitle(job: &ImportJob) -> SharedString {
    let result = job.result;
    match job.status {
        ImportStatus::Failed => match &job.error {
            Some(error) if error.code == "NO_MATCHES" => t("import.error_no_matches"),
            Some(error) if !error.message.is_empty() => error.message.clone().into(),
            _ => t("import.status_failed_sub"),
        },
        ImportStatus::Queued => t("import.status_queued_sub"),
        ImportStatus::Running if result.total > 0 => t_with(
            "import.status_running_progress",
            &[
                ("count", &result.imported.to_string()),
                ("total", &result.total.to_string()),
            ],
        ),
        ImportStatus::Running => t("import.status_searching_sub"),
        ImportStatus::AwaitingDecision => t("import.status_awaiting_sub"),
        ImportStatus::Finalizing => t("import.status_finalizing_sub"),
        ImportStatus::Completed if result.over_limit > 0 => t_with(
            "import.status_completed_over_limit",
            &[
                ("added", &result.imported.to_string()),
                ("left", &result.over_limit.to_string()),
            ],
        ),
        ImportStatus::Completed if result.imported > 0 => {
            let total = if result.total > 0 {
                result.total
            } else {
                result.imported
            };
            t_with(
                "import.status_completed_sub",
                &[
                    ("count", &result.imported.to_string()),
                    ("total", &total.to_string()),
                ],
            )
        }
        ImportStatus::Completed => t("import.status_completed_sub_empty"),
    }
}

fn reset_import(cx: &mut App) {
    Import::global(cx).update(cx, |import, cx| import.reset(cx));
}

impl AppFrame {
    /// Keeps the one import card in step with the job.
    fn sync_import_toast(&mut self, cx: &mut Context<Self>) {
        let job = Import::global(cx).read(cx).job.clone();
        let reviewing = matches!(
            Modals::global(cx).read(cx).open,
            Some(Modal::ImportReview { .. })
        );
        let card = &mut self.import_card;
        let shown = job.filter(|job| match job.status {
            ImportStatus::Queued => card.dismissed_queued.as_ref() != Some(&job.id),
            ImportStatus::Running => card.dismissed_progress.as_ref() != Some(&job.id),
            ImportStatus::AwaitingDecision => !reviewing,
            _ => true,
        });
        let Some(job) = shown else {
            if card.posted.take().is_some() {
                dismiss_toast(cx, IMPORT_TOAST);
            }
            return;
        };
        let title = import_title(job.status);
        let subtitle = import_subtitle(&job);
        let content = (title.clone(), subtitle.clone());
        if card.posted.as_ref() == Some(&content) {
            return;
        }
        card.posted = Some(content);

        let frame: WeakEntity<Self> = cx.weak_entity();
        let options = ToastOptions::default()
            .id(IMPORT_TOAST)
            .description(subtitle);
        let id = job.id.clone();
        let (variant, options) = match job.status {
            ImportStatus::Queued => (
                ToastVariant::Loader,
                options.persistent().on_dismiss(move |cx| {
                    let _ = frame.update(cx, |this, _| {
                        this.import_card.dismissed_queued = Some(id.clone());
                    });
                }),
            ),
            ImportStatus::Running | ImportStatus::Finalizing => (
                ToastVariant::Loader,
                options.persistent().on_dismiss(move |cx| {
                    let _ = frame.update(cx, |this, _| {
                        this.import_card.dismissed_progress = Some(id.clone());
                    });
                }),
            ),
            ImportStatus::AwaitingDecision => (
                ToastVariant::Info,
                options.persistent().action(ToastAction::new(
                    t("import.review_action"),
                    |_, cx| {
                        Import::global(cx).update(cx, |import, cx| import.open_review(cx));
                    },
                )),
            ),
            ImportStatus::Completed => {
                let mut options = options
                    .duration(Duration::from_secs(5))
                    .on_dismiss(reset_import);
                if let Some(playlist) = job.playlist_id.clone() {
                    options = options.action(ToastAction::new(
                        t("import.view_playlist"),
                        move |_, cx| {
                            navigate(
                                Route::Playlist {
                                    id: playlist.clone().into(),
                                },
                                cx,
                            );
                            reset_import(cx);
                        },
                    ));
                }
                (ToastVariant::Checkmark, options)
            }
            ImportStatus::Failed => (
                ToastVariant::Error,
                options
                    .duration(Duration::from_secs(7))
                    .on_dismiss(reset_import),
            ),
        };
        show_toast(cx, title, variant, options);
    }
}
