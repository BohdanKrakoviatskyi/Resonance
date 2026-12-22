//! Recognition as the views show it: the block of the lyrics dialog, the notch button and the
//! button of a playlist.

use std::rc::Rc;

use gpui::{
    AnyElement, App, FontWeight, IntoElement, ParentElement as _, SharedString, Styled as _, div,
    prelude::FluentBuilder as _, px, relative,
};

use super::{
    recognition::{Progress, Recognition},
    store::LyricsState,
};
use crate::{
    i18n::{t, t_with},
    models::Track,
    state::chosen_lyrics::Origin,
    theme::{self, ActiveTheme as _, radius},
    transcribe::{Load, models::Model},
    ui::Button,
};

/// Starts recognition with the settings.
pub(super) fn recognize(track: Track, cx: &mut App) {
    Recognition::global(cx).update(cx, |recognition, cx| {
        let (model, load) = (recognition.prefs().model, recognition.prefs().load);
        recognition.recognize(track, model, load, cx);
    });
}

/// A thin bar; `None` while the share is unknown.
pub fn progress_bar(percent: Option<u64>, cx: &App) -> gpui::Div {
    let colors = cx.colors();
    div()
        .h(px(4.))
        .rounded_full()
        .overflow_hidden()
        .bg(colors.border_alpha_14)
        .child(
            div()
                .h_full()
                .rounded_full()
                .bg(colors.text_primary)
                .w(relative(percent.unwrap_or(0).min(100) as f32 / 100.)),
        )
}

fn size(model: Model) -> String {
    model.megabytes().to_string()
}

/// The part of the lyrics dialog that recognizes the song.
pub(super) fn block(track: &Track, cx: &mut App) -> AnyElement {
    let colors = cx.colors().clone();
    let state = LyricsState::global(cx);
    let state = state.read(cx);
    let recognized = state.track().is_some_and(|current| current.id == track.id)
        && state.chosen() == Some(Origin::Recognition);
    let recognition = Recognition::global(cx);
    let recognition = recognition.read(cx);
    let model = recognition.prefs().model;
    let progress = recognition.progress(&track.id);
    let installed = recognition.is_installed(model);
    let best_installed = recognition.is_installed(Model::Medium);
    let error = recognition.error(&track.id).filter(|_| progress.is_none());

    let hint: SharedString = match (&error, progress) {
        (Some(error), _) => error.clone(),
        (None, Some(progress)) => progress.label(),
        (None, None) if recognized => t("recognition.retry_hint"),
        (None, None) if installed => t("recognition.hint"),
        (None, None) => t_with("recognition.download_hint", &[("size", &size(model))]),
    };
    let mut actions = div().flex().flex_wrap().gap(px(8.)).mt(px(10.));
    if progress.is_some() {
        let id = track.id.clone();
        actions = actions.child(
            Button::new("recognition-cancel")
                .secondary()
                .sm()
                .label(t("common.cancel"))
                .on_click(move |_, _, cx| {
                    Recognition::global(cx).update(cx, |this, cx| this.cancel(&id, cx));
                }),
        );
    } else if recognized {
        let label = if best_installed {
            t("recognition.retry_best")
        } else {
            let size = size(Model::Medium);
            t_with("recognition.retry_best_download", &[("size", &size)])
        };
        let (again, id) = (track.clone(), track.id.clone());
        actions = actions
            .child(
                Button::new("recognition-better")
                    .secondary()
                    .sm()
                    .label(label)
                    .on_click(move |_, _, cx| {
                        let track = again.clone();
                        Recognition::global(cx).update(cx, |this, cx| {
                            this.recognize(track, Model::Medium, Load::High, cx);
                        });
                    }),
            )
            .child(
                Button::new("recognition-delete")
                    .secondary()
                    .sm()
                    .label(t("recognition.delete_generated"))
                    .on_click(move |_, _, cx| {
                        LyricsState::global(cx)
                            .update(cx, |state, cx| state.forget_choice(&id, cx));
                    }),
            );
    } else {
        let track = track.clone();
        actions = actions.child(
            Button::new("recognition-start")
                .secondary()
                .sm()
                .icon("icons/mingcute/mic-line.svg")
                .label(t_with("recognition.start", &[("model", model.name())]))
                .on_click(move |_, _, cx| recognize(track.clone(), cx)),
        );
    }
    let title = if recognized {
        t("recognition.generated")
    } else {
        t("recognition.offer")
    };
    div()
        .flex()
        .flex_col()
        .p(px(12.))
        .rounded(radius::ITEM)
        .bg(colors.fill)
        .child(
            div()
                .text_size(theme::text::LABEL)
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors.text_primary)
                .child(title),
        )
        .child(
            div()
                .mt(px(2.))
                .text_size(theme::text::CAPTION)
                .line_height(px(16.8))
                .text_color(colors.text_tertiary)
                .child(hint),
        )
        .when_some(progress, |this, progress| match progress {
            Progress::Model(percent) => this.child(progress_bar(percent, cx).mt(px(8.))),
            _ => this,
        })
        .child(actions)
        .into_any_element()
}

/// Recognizes everything in a list that has no text; while it runs, stops it.
pub fn batch_button(tracks: Rc<Vec<Track>>, button: Button, cx: &mut App) -> Button {
    let recognition = Recognition::global(cx);
    let recognition = recognition.read(cx);
    if let Some((checked, total, found)) = recognition.batch() {
        let label = match recognition.downloading() {
            Some((_, percent)) => Progress::Model(percent).label(),
            None => t_with(
                "recognition.batch_progress",
                &[
                    ("checked", &checked.to_string()),
                    ("total", &total.to_string()),
                    ("found", &found.to_string()),
                ],
            ),
        };
        return button
            .w(px(96.))
            .icon("icons/mingcute/close-line.svg")
            .label(format!("{checked}/{total}"))
            .tooltip(label)
            .on_click(|_, _, cx| {
                Recognition::global(cx).update(cx, |this, cx| this.stop_batch(cx));
            });
    }
    let model = recognition.prefs().model;
    let label = if recognition.is_installed(model) {
        t("recognition.batch")
    } else {
        t_with(
            "recognition.batch_download",
            &[("model", model.name()), ("size", &size(model))],
        )
    };
    button
        .icon("icons/mingcute/mic-line.svg")
        .disabled(tracks.is_empty())
        .tooltip(label)
        .on_click(move |_, _, cx| {
            Recognition::global(cx).update(cx, |this, cx| this.start_batch(&tracks, cx));
        })
}
