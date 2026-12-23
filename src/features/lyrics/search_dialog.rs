//! Another text for a track: found by hand, from a file or recognized. Port of the picker of
//! `Lyrics.tsx`.

use std::{path::PathBuf, time::Duration};

use gpui::{
    AnyElement, AppContext as _, Context, Entity, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, PathPromptOptions, Render, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, Task, Window, div, prelude::FluentBuilder as _, px, svg,
};

use super::{recognition::Recognition, recognition_panel, store::LyricsState};
use crate::{
    i18n::t,
    lyrics::{
        lrc,
        lrclib::{self, Record},
        matching::strip_noise,
    },
    models::{Lyrics, Track},
    runtime,
    state::{
        Modal, Modals,
        chosen_lyrics::{ChosenLyrics, Origin},
    },
    theme::{self, ActiveTheme as _, radius},
    ui::{
        Dialog, DialogActions, DialogButton, DialogHeader, InputSize, Spinner, TextInput,
        TextInputEvent, ToastOptions, ToastVariant, show_toast,
    },
    util::format,
};

const TYPING_PAUSE: Duration = Duration::from_millis(280);
/// A text of this length or closer is probably of this very recording.
const SAME_LENGTH_MS: u64 = 4_000;
const LARGEST_FILE: u64 = 1 << 20;

enum Results {
    Searching,
    Found(Vec<Record>),
    Failed,
}

/// Shows while `Modals.open` is `Modal::LyricsSearch`.
pub struct LyricsSearchDialog {
    track: Option<Track>,
    query: Entity<TextInput>,
    results: Results,
    search: Option<Task<()>>,
    picking: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl LyricsSearchDialog {
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        let query = cx.new(|cx| {
            TextInput::new(cx)
                .placeholder(t("lyrics_search.placeholder"))
                .input_size(InputSize::Sm)
                .prefix(|_, cx| {
                    svg()
                        .path("icons/mingcute/search2-line.svg")
                        .size(px(16.))
                        .flex_none()
                        .text_color(cx.colors().text_secondary)
                        .into_any_element()
                })
        });
        let state = LyricsState::global(cx);
        let recognition = Recognition::global(cx);
        let subscriptions = vec![
            cx.observe(&Modals::global(cx), |this: &mut Self, _, cx| this.sync(cx)),
            cx.observe(&state, |_, _, cx| cx.notify()),
            cx.observe(&recognition, |_, _, cx| cx.notify()),
            cx.subscribe(&query, |this, _, event, cx| match event {
                TextInputEvent::Change(_) => this.search(TYPING_PAUSE, cx),
                TextInputEvent::Submit => this.search(Duration::ZERO, cx),
                _ => {}
            }),
        ];
        let mut dialog = Self {
            track: None,
            query,
            results: Results::Searching,
            search: None,
            picking: None,
            _subscriptions: subscriptions,
        };
        dialog.sync(cx);
        dialog
    }

    fn sync(&mut self, cx: &mut Context<Self>) {
        let track = match &Modals::global(cx).read(cx).open {
            Some(Modal::LyricsSearch(track)) => Some(track.clone()),
            _ => None,
        };
        if track == self.track {
            return;
        }
        self.search = None;
        self.picking = None;
        if let Some(track) = &track {
            let title = strip_noise(&track.title);
            let query = match track.artists_line() {
                artists if artists.is_empty() => title,
                artists => format!("{artists} - {title}"),
            };
            self.query.update(cx, |input, cx| input.set_text(query, cx));
        }
        self.track = track;
        if self.track.is_some() {
            self.search(Duration::ZERO, cx);
        }
        cx.notify();
    }

    fn search(&mut self, pause: Duration, cx: &mut Context<Self>) {
        let query = self.query.read(cx).text().trim().to_owned();
        if query.is_empty() {
            self.search = None;
            self.results = Results::Found(Vec::new());
            cx.notify();
            return;
        }
        self.results = Results::Searching;
        cx.notify();
        self.search = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(pause).await;
            let answer = runtime::io(async move { lrclib::search_by_hand(&query).await }).await;
            this.update(cx, |this, cx| {
                this.results = match answer {
                    Ok(Ok(records)) => Results::Found(records),
                    Ok(Err(error)) => {
                        log::warn!("lyrics search: {error}");
                        Results::Failed
                    }
                    Err(_) => Results::Failed,
                };
                cx.notify();
            })
            .ok();
        }));
    }

    fn choose(&mut self, origin: Origin, lyrics: Lyrics, cx: &mut Context<Self>) {
        let Some(track) = &self.track else {
            return;
        };
        let id = track.id.clone();
        Recognition::global(cx).update(cx, |this, cx| this.cancel(&id, cx));
        LyricsState::global(cx).update(cx, |state, cx| {
            state.choose(&id, ChosenLyrics { origin, lyrics }, cx);
        });
        close(cx);
    }

    fn pick_file(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        self.picking = Some(cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let lyrics = cx.background_spawn(async move { read_file(path) }).await;
            this.update(cx, |this, cx| match lyrics {
                Some(lyrics) => this.choose(Origin::File, lyrics, cx),
                None => {
                    show_toast(
                        cx,
                        t("lyrics_search.file_empty"),
                        ToastVariant::Error,
                        ToastOptions::default(),
                    );
                }
            })
            .ok();
        }));
    }

    fn row(&self, index: usize, record: &Record, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.colors().clone();
        let duration = record.duration_ms();
        let wanted = self.track.as_ref().map_or(0, |track| track.duration_ms);
        let same = wanted > 0 && duration.abs_diff(wanted) <= SAME_LENGTH_MS;
        let line = [record.artist_name.as_str(), record.album_name.as_str()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        let picked = record.clone();
        div()
            .id(("lyrics-result", index))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(10.))
            .px(px(10.))
            .py(px(7.))
            .rounded(radius::CONTROL)
            .cursor_pointer()
            .hover(|s| s.bg(colors.fill_hover))
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(lyrics) = picked.lyrics() {
                    this.choose(Origin::Search, lyrics, cx);
                }
            }))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .text_size(theme::text::BODY)
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(colors.text_primary)
                            .child(SharedString::from(record.track_name.clone())),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(theme::text::CAPTION)
                            .text_color(colors.text_tertiary)
                            .child(SharedString::from(line)),
                    ),
            )
            .when(record.is_synced(), |this| {
                this.child(
                    div()
                        .flex_none()
                        .px(px(6.))
                        .py(px(1.))
                        .rounded(crate::theme::radius::CONTROL)
                        .bg(colors.border_alpha_14)
                        .text_size(px(12.))
                        .text_color(colors.text_secondary)
                        .child(t("lyrics_search.synced")),
                )
            })
            .child(
                div()
                    .flex_none()
                    .text_size(theme::text::CAPTION)
                    .text_color(if same {
                        colors.text_primary
                    } else {
                        colors.text_tertiary
                    })
                    .when(same, |this| this.font_weight(FontWeight::SEMIBOLD))
                    .child(format::duration(duration)),
            )
            .into_any_element()
    }

    fn results(&self, cx: &mut Context<Self>) -> AnyElement {
        let note = |text: SharedString, cx: &Context<Self>| {
            div()
                .text_size(theme::text::LABEL)
                .text_color(cx.colors().text_tertiary)
                .child(text)
                .into_any_element()
        };
        let middle = |child: AnyElement| {
            div()
                .h(px(236.))
                .flex()
                .items_center()
                .justify_center()
                .child(child)
                .into_any_element()
        };
        match &self.results {
            Results::Searching => middle(
                Spinner::new()
                    .size(px(20.))
                    .color(cx.colors().text_tertiary)
                    .into_any_element(),
            ),
            Results::Failed => middle(note(t("player.failed_load_lyrics"), cx)),
            Results::Found(records) if records.is_empty() => {
                middle(note(t("lyrics_search.nothing"), cx))
            }
            Results::Found(records) => {
                let rows: Vec<_> = records
                    .iter()
                    .enumerate()
                    .map(|(index, record)| self.row(index, record, cx))
                    .collect();
                div()
                    .id("lyrics-results")
                    .h(px(236.))
                    .flex()
                    .flex_col()
                    .mx(px(-10.))
                    .overflow_y_scroll()
                    .children(rows)
                    .into_any_element()
            }
        }
    }
}

fn close(cx: &mut gpui::App) {
    Modals::global(cx).update(cx, |modals, cx| modals.close(cx));
}

fn read_file(path: PathBuf) -> Option<Lyrics> {
    if path.metadata().ok()?.len() > LARGEST_FILE {
        return None;
    }
    let bytes = std::fs::read(&path)
        .inspect_err(|error| log::warn!("lyrics file: {error}"))
        .ok()?;
    let name = path.file_name()?.to_string_lossy().into_owned();
    lrc::read(&lrc::decode(&bytes)).map(|lyrics| Lyrics {
        source: Some(name),
        ..lyrics
    })
}

impl Render for LyricsSearchDialog {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut dialog = Dialog::new("lyrics-search")
            .open(self.track.is_some())
            .max_width(px(480.))
            .on_close(|_, cx| close(cx));
        let Some(track) = self.track.clone() else {
            return dialog;
        };
        let chosen = {
            let state = LyricsState::global(cx);
            let state = state.read(cx);
            state.track().is_some_and(|current| current.id == track.id)
                && matches!(state.chosen(), Some(Origin::Search | Origin::File))
        };
        let results = self.results(cx);
        let recognition = recognition_panel::block(&track, cx);
        let id = track.id.clone();
        dialog = dialog.child(
            div()
                .flex()
                .flex_col()
                .px(px(20.))
                .pb(px(20.))
                .child(
                    DialogHeader::new(t("lyrics_search.title"))
                        .description(format!("{} · {}", track.title, track.artists_line()))
                        .mb(px(14.)),
                )
                .child(self.query.clone())
                .child(div().mt(px(8.)).child(results))
                .child(div().mt(px(10.)).child(recognition))
                .child(
                    DialogActions::new()
                        .mt(px(14.))
                        .child(
                            DialogButton::new("lyrics-file")
                                .label(t("lyrics_search.load_file"))
                                .on_click(cx.listener(|this, _, _, cx| this.pick_file(cx))),
                        )
                        .when(chosen, |this| {
                            this.child(
                                DialogButton::new("lyrics-reset")
                                    .label(t("lyrics_search.reset"))
                                    .on_click(move |_, _, cx| {
                                        LyricsState::global(cx)
                                            .update(cx, |state, cx| state.forget_choice(&id, cx));
                                        close(cx);
                                    }),
                            )
                        }),
                ),
        );
        dialog
    }
}
