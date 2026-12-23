//! Port of `ReportLyricsDialog.tsx`. There is no server to send a report to: sending marks the
//! stored text as stale and asks YouTube for it again.

use gpui::{
    AppContext as _, Context, Entity, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, Window, div, prelude::FluentBuilder as _, px,
};

use super::store::LyricsState;
use crate::{
    i18n::t,
    models::Track,
    state::{Modal, Modals, lyrics_library},
    theme::{self, ActiveTheme as _},
    ui::{Dialog, DialogActions, DialogButton, DialogHeader, InputSize, TextInput},
};

const NOTE_MAX_LENGTH: usize = 300;
const REASONS: [(&str, &str); 3] = [
    (
        "player.report_lyrics.wrong_song",
        "player.report_lyrics.wrong_song_hint",
    ),
    (
        "player.report_lyrics.wrong_words",
        "player.report_lyrics.wrong_words_hint",
    ),
    (
        "player.report_lyrics.out_of_sync",
        "player.report_lyrics.out_of_sync_hint",
    ),
];

/// Shows while `Modals.open` is `Modal::LyricsReport`.
pub struct ReportLyricsDialog {
    track: Option<Track>,
    /// Chosen reasons in the order they were picked.
    reasons: Vec<usize>,
    note: Entity<TextInput>,
    _modals: Subscription,
}

impl ReportLyricsDialog {
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        let note = cx.new(|cx| {
            TextInput::new(cx)
                .placeholder(t("player.report_lyrics.note"))
                .input_size(InputSize::Sm)
                .max_length(NOTE_MAX_LENGTH)
        });
        let modals = cx.observe(&Modals::global(cx), |this: &mut Self, _, cx| this.sync(cx));
        let mut dialog = Self {
            track: None,
            reasons: Vec::new(),
            note,
            _modals: modals,
        };
        dialog.sync(cx);
        dialog
    }

    fn sync(&mut self, cx: &mut Context<Self>) {
        let track = match &Modals::global(cx).read(cx).open {
            Some(Modal::LyricsReport(track)) => Some(track.clone()),
            _ => None,
        };
        if track == self.track {
            return;
        }
        if track.is_some() {
            self.reasons.clear();
            self.note.update(cx, |note, cx| note.set_text("", cx));
        }
        self.track = track;
        cx.notify();
    }

    fn toggle(&mut self, reason: usize, cx: &mut Context<Self>) {
        match self.reasons.iter().position(|&r| r == reason) {
            Some(at) => {
                self.reasons.remove(at);
            }
            None => self.reasons.push(reason),
        }
        cx.notify();
    }

    fn send(&mut self, cx: &mut Context<Self>) {
        let Some(track) = self.track.clone() else {
            return;
        };
        if self.reasons.is_empty() {
            return;
        }
        let state = LyricsState::global(cx);
        cx.spawn(async move |_, cx| {
            let id = track.id.clone();
            cx.background_executor()
                .spawn(async move { lyrics_library::mark_stale(&id) })
                .await;
            state.update(cx, |state, cx| {
                if state.track().is_some_and(|t| t.id == track.id) {
                    state.reload(cx);
                }
            });
        })
        .detach();
        Modals::global(cx).update(cx, |modals, cx| modals.close(cx));
    }
}

impl Render for ReportLyricsDialog {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.colors().clone();
        let description: Option<SharedString> = self
            .track
            .as_ref()
            .map(|track| format!("{} · {}", track.title, track.artists_line()).into());
        let chips = REASONS.iter().enumerate().map(|(index, (label, _))| {
            let checked = self.reasons.contains(&index);
            div()
                .id(("report-reason", index))
                .flex()
                .items_center()
                .h(px(34.))
                .px(px(13.))
                .rounded(crate::theme::radius::CONTROL)
                .cursor_pointer()
                .text_size(theme::text::LABEL)
                .font_weight(FontWeight::MEDIUM)
                .map(|this| {
                    if checked {
                        this.bg(colors.btn_primary_bg)
                            .text_color(colors.btn_primary_text)
                    } else {
                        this.bg(colors.fill)
                            .text_color(colors.text_primary)
                            .hover(|s| s.bg(colors.fill_hover))
                    }
                })
                .on_click(cx.listener(move |this, _, _, cx| this.toggle(index, cx)))
                .child(t(label))
        });
        let hint = self.reasons.last().map(|&reason| {
            div()
                .pt(px(10.))
                .text_size(theme::text::CAPTION)
                .line_height(px(16.8))
                .text_color(colors.text_tertiary)
                .child(t(REASONS[reason].1))
        });
        let send = cx.listener(|this: &mut Self, _, _, cx| this.send(cx));
        let mut dialog = Dialog::new("report-lyrics")
            .open(self.track.is_some())
            .max_width(px(400.))
            .on_close(|_, cx| Modals::global(cx).update(cx, |modals, cx| modals.close(cx)));
        if self.track.is_some() {
            let mut header = DialogHeader::new(t("player.report_lyrics.title"));
            if let Some(description) = description {
                header = header.description(description);
            }
            dialog = dialog.child(
                div()
                    .flex()
                    .flex_col()
                    .px(px(20.))
                    .pb(px(20.))
                    .child(header.mb(px(18.)))
                    .child(div().flex().flex_wrap().gap(px(6.)).children(chips))
                    .children(hint)
                    .child(div().mt(px(14.)).child(self.note.clone()))
                    .child(
                        DialogActions::new().mt(px(18.)).child(
                            DialogButton::new("report-lyrics-send")
                                .primary()
                                .disabled(self.reasons.is_empty())
                                .label(t("player.report_lyrics.send"))
                                .on_click(send),
                        ),
                    ),
            );
        }
        dialog
    }
}
