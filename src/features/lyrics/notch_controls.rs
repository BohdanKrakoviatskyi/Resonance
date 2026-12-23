//! Port of `LyricsNotchControls.tsx` and `LyricsProviderIsland.tsx`. YouTube answers with one
//! text, so there is no provider switcher: its source is shown.

use gpui::{
    AnyElement, App, Context, ElementId, FocusHandle, FontWeight, Hsla, InteractiveElement,
    IntoElement, KeyDownEvent, ParentElement as _, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, TransformationMatrix, Window,
    canvas, deferred, div, prelude::FluentBuilder as _, px, svg,
};

use super::{
    recognition::Recognition,
    recognition_panel,
    store::{LyricsState, Phase},
};
use crate::{
    i18n::t,
    models::Track,
    state::{Modal, Modals},
    theme::{self, ActiveTheme as _, radius},
    ui::{Spinner, sync_layer, tooltip, use_layer},
};

const GENIUS: &str = "M0 6.827c0 2.164.79 4.133 2.167 5.51.393.393.786.59 1.18.983h.195c.197 0 .196-.196.196-.196-.393-.787-.588-1.77-.588-2.754 0-2.164.982-4.329 2.36-5.706V1.518c0-.197-.197-.196-.197-.196h-2.95C.789 2.896 0 4.664 0 6.827zm2.559 12.59c2.36 2.164 5.31 3.343 8.851 3.343 7.082 0 12.59-5.702 12.59-12.586 0-3.344-1.378-6.492-3.542-8.656h-.196c0-.197-.196 0-.196 0 .59 1.574.983 3.147.983 4.918 0 7.278-5.902 13.373-13.377 13.373-1.77 0-3.344-.393-4.917-.983-.197 0-.196.199-.196.395zm5.9-11.998c0 .59.395 1.178.788 1.571h.392c3.54 1.18 4.722-.193 4.722-1.767V5.056c0-.196.196-.196.196-.196h.787c.197 0 .196-.196.196-.196-.196-1.18-.784-2.358-1.571-3.342h-2.363c0-.197-.196 0-.196.196v2.95c0 1.574-1.18 2.754-2.754 2.951 0-.197-.196 0-.196 0z";

/// Offsets typed by hand stay within a minute.
const OFFSET_LIMIT_MS: i64 = 60_000;

fn offset_badge(ms: i64) -> String {
    if ms == 0 {
        return "0.0s".into();
    }
    let sign = if ms > 0 { "+" } else { "" };
    let seconds = ms as f64 / 1000.;
    if ms % 100 == 0 {
        format!("{sign}{seconds:.1}s")
    } else {
        format!("{sign}{seconds:.2}s")
    }
}

fn sync_label(lyrics: &crate::models::Lyrics) -> (usize, &'static str) {
    let kind = if !lyrics.synced {
        0
    } else if lyrics.lines.iter().any(|line| line.words.len() > 1) {
        2
    } else {
        1
    };
    let labels = match crate::i18n::locale() {
        "ru" => ["Текст", "Строки", "Слова"],
        "uk" => ["Текст", "Рядки", "Слова"],
        _ => ["Plain", "Line", "Word"],
    };
    (kind, labels[kind])
}

/// Three text rows; the lit part shows what the highlight follows.
fn sync_icon(kind: usize, ink: Hsla) -> AnyElement {
    let middle = match kind {
        0 => r#"<rect x="1" y="7" width="14" height="2" rx="1" opacity=".4"/>"#,
        1 => r#"<rect x="1" y="7" width="14" height="2" rx="1"/>"#,
        _ => {
            r#"<rect x="1" y="7" width="4" height="2" rx="1"/><rect x="6.5" y="7" width="3.5" height="2" rx="1"/><rect x="11.5" y="7" width="3.5" height="2" rx="1" opacity=".4"/>"#
        }
    };
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="#000"><rect x="1" y="2" width="14" height="2" rx="1" opacity=".4"/>{middle}<rect x="1" y="12" width="9" height="2" rx="1" opacity=".4"/></svg>"##
    );
    let key: SharedString = format!("liner-inline/sync-{kind}").into();
    inline_svg(key, svg, 12., ink.opacity(0.7))
}

fn inline_svg(key: SharedString, data: String, side: f32, color: Hsla) -> AnyElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, cx| {
            if let Err(error) = window.paint_svg(
                bounds,
                key.clone(),
                Some(data.as_bytes()),
                TransformationMatrix::unit(),
                color,
                cx,
            ) {
                log::debug!("{key} not painted: {error}");
            }
        },
    )
    .flex_none()
    .size(px(side))
    .into_any_element()
}

fn icon(path: &'static str, side: f32, color: Hsla) -> impl IntoElement {
    svg()
        .path(path)
        .flex_none()
        .size(px(side))
        .text_color(color)
}

/// A 26px notch button.
fn square(id: impl Into<ElementId>, ink: Hsla) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(26.))
        .rounded(radius::CONTROL)
        .cursor_pointer()
        .hover(move |s| s.bg(ink.opacity(0.1)))
}

fn divider(ink: Hsla) -> impl IntoElement {
    div().w(px(1.)).h(px(14.)).mx(px(1.)).bg(ink.opacity(0.15))
}

/// The lyrics controls of the fullscreen top notch. Renders nothing without any.
pub struct LyricsNotchControls {
    open: bool,
    seconds: bool,
    field: FocusHandle,
    /// The text being typed; the offset itself is shown when `None`.
    typed: Option<String>,
    _subscriptions: Vec<Subscription>,
}

impl LyricsNotchControls {
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        let state = LyricsState::global(cx);
        let recognition = Recognition::global(cx);
        let subscriptions = vec![
            cx.observe(&state, |_, _, cx| cx.notify()),
            cx.observe(&recognition, |_, _, cx| cx.notify()),
        ];
        Self {
            open: false,
            seconds: false,
            field: cx.focus_handle(),
            typed: None,
            _subscriptions: subscriptions,
        }
    }

    /// Whether the offset popover is open (the chrome must not hide then).
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Whether there is anything to show.
    pub fn has_controls(cx: &mut App) -> bool {
        let state = LyricsState::global(cx);
        let state = state.read(cx);
        state.lyrics().is_some() || state.track().is_some_and(|t| !t.title.is_empty())
    }

    /// The offset field: digits, sign and point; arrows step, Enter leaves it.
    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let step = if self.seconds { 100 } else { 50 };
        match key {
            "up" => {
                self.typed = None;
                self.adjust(step, cx);
            }
            "down" => {
                self.typed = None;
                self.adjust(-step, cx);
            }
            "enter" => {
                self.typed = None;
                window.blur(cx);
            }
            "backspace" => {
                let mut text = self.typed.take().unwrap_or_else(|| self.field_text(cx));
                text.pop();
                self.apply(text, cx);
            }
            _ => {
                let Some(typed) = event.keystroke.key_char.as_deref() else {
                    return;
                };
                if !typed
                    .chars()
                    .all(|c| c.is_ascii_digit() || c == '-' || c == '.')
                {
                    return;
                }
                let text = self.typed.take().unwrap_or_default() + typed;
                self.apply(text, cx);
            }
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn field_text(&self, cx: &mut Context<Self>) -> String {
        let offset = LyricsState::global(cx).read(cx).offset_ms(cx);
        if self.seconds {
            (offset as f64 / 1000.).to_string()
        } else {
            offset.to_string()
        }
    }

    fn apply(&mut self, text: String, cx: &mut Context<Self>) {
        if let Ok(value) = text.parse::<f64>() {
            let ms = if self.seconds { value * 1000. } else { value }.round() as i64;
            if (-OFFSET_LIMIT_MS..=OFFSET_LIMIT_MS).contains(&ms) {
                self.set_offset(ms, cx);
            }
        }
        self.typed = Some(text);
    }

    fn set_offset(&mut self, ms: i64, cx: &mut Context<Self>) {
        LyricsState::global(cx).update(cx, |s, cx| s.set_offset(ms, cx));
    }

    fn adjust(&mut self, delta: i64, cx: &mut Context<Self>) {
        LyricsState::global(cx).update(cx, |s, cx| s.adjust_offset(delta, cx));
    }

    fn popover(&mut self, offset: i64, cx: &mut Context<Self>) -> impl IntoElement {
        let ink = cx.colors().text_primary;
        let value = self.typed.clone().unwrap_or_else(|| self.field_text(cx));
        let step = if self.seconds { 100 } else { 50 };
        let unit = |id: &'static str, label: &'static str, seconds: bool, active: bool| {
            div()
                .id(id)
                .px(px(5.))
                .py(px(2.))
                .rounded(crate::theme::radius::XS)
                .cursor_pointer()
                .font_family(theme::font::MONO)
                .text_size(px(11.))
                .map(|this| {
                    if active {
                        this.bg(ink.opacity(0.2))
                            .text_color(ink.opacity(1.))
                            .font_weight(FontWeight::SEMIBOLD)
                    } else {
                        this.text_color(ink.opacity(0.5))
                            .hover(move |s| s.text_color(ink.opacity(0.8)))
                    }
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.seconds = seconds;
                    this.typed = None;
                    cx.notify();
                }))
                .child(label)
        };
        let row = |deltas: [i64; 4], cx: &mut Context<Self>| {
            div()
                .flex()
                .gap(px(4.))
                .children(deltas.into_iter().map(|delta| {
                    let sign = if delta > 0 { "+" } else { "" };
                    div()
                        .id(("offset-delta", (delta + 1000) as usize))
                        .flex_1()
                        .flex()
                        .justify_center()
                        .py(px(4.))
                        .rounded(radius::CONTROL)
                        .bg(ink.opacity(0.08))
                        .hover(move |s| s.bg(ink.opacity(0.15)).text_color(ink.opacity(1.)))
                        .cursor_pointer()
                        .font_family(theme::font::MONO)
                        .text_size(px(12.))
                        .text_color(ink.opacity(0.7))
                        .on_click(cx.listener(move |this, _, _, cx| this.adjust(delta, cx)))
                        .child(format!("{sign}{}s", delta as f64 / 1000.))
                }))
        };
        div()
            .id("lyrics-offset-popover")
            .occlude()
            .w(px(260.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .p(px(12.))
            .rounded(radius::ITEM)
            .bg(cx.colors().bg_panel)
            .text_color(ink.opacity(1.))
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.open = false;
                cx.notify();
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .text_size(theme::text::CAPTION)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(icon("icons/mingcute/time-line.svg", 14., ink.opacity(1.)))
                            .child(t("player.lyrics_offset")),
                    )
                    .when(offset != 0, |this| {
                        this.child(
                            div()
                                .id("lyrics-offset-reset")
                                .flex()
                                .items_center()
                                .gap(px(4.))
                                .px(px(6.))
                                .py(px(2.))
                                .rounded(radius::CONTROL)
                                .cursor_pointer()
                                .text_size(px(12.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(ink.opacity(0.7))
                                .hover(move |s| s.bg(ink.opacity(0.1)).text_color(ink.opacity(1.)))
                                .on_click(cx.listener(|this, _, _, cx| this.set_offset(0, cx)))
                                .child(icon(
                                    "icons/mingcute/refresh1-line.svg",
                                    11.,
                                    ink.opacity(0.7),
                                ))
                                .child(t("player.reset")),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .p(px(4.))
                    .rounded(crate::theme::radius::CONTROL)
                    .bg(ink.opacity(0.06))
                    .child(
                        square("offset-less", ink)
                            .on_click(cx.listener(move |this, _, _, cx| this.adjust(-step, cx)))
                            .child(icon(
                                "icons/mingcute/minimize-line.svg",
                                12.,
                                ink.opacity(0.7),
                            )),
                    )
                    .child(
                        div()
                            .id("offset-field")
                            .track_focus(&self.field)
                            .on_key_down(cx.listener(Self::key))
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .justify_center()
                            .cursor_text()
                            .rounded(crate::theme::radius::XS)
                            .focus(move |s| s.bg(ink.opacity(0.08)))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.field.focus(window, cx);
                            }))
                            .font_family(theme::font::MONO)
                            .text_size(theme::text::BODY)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(value),
                    )
                    .child(
                        square("offset-more", ink)
                            .on_click(cx.listener(move |this, _, _, cx| this.adjust(step, cx)))
                            .child(icon("icons/mingcute/add-line.svg", 12., ink.opacity(0.7))),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .p(px(2.))
                            .rounded(radius::CONTROL)
                            .bg(ink.opacity(0.1))
                            .child(unit("offset-ms", "ms", false, !self.seconds))
                            .child(unit("offset-s", "s", true, self.seconds)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .px(px(2.))
                            .text_size(px(11.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(ink.opacity(0.5))
                            .child(format!("{} (-)", t("player.earlier")))
                            .child(format!("{} (+)", t("player.later"))),
                    )
                    .child(row([-1000, -500, -200, -100], cx))
                    .child(row([100, 200, 500, 1000], cx)),
            )
    }
}

impl Render for LyricsNotchControls {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ink = cx.colors().text_primary;
        let state = LyricsState::global(cx);
        let (track, lyrics, missing, offset) = {
            let state = state.read(cx);
            (
                state.track().cloned(),
                state.lyrics().cloned(),
                *state.phase() == Phase::Missing,
                state.offset_ms(cx),
            )
        };
        let timed = lyrics.as_ref().is_some_and(|l| l.synced);
        if !timed {
            self.open = false;
        }
        let layer = use_layer("lyrics-offset-layer".into(), window, cx);
        let weak = cx.entity().downgrade();
        sync_layer(
            &layer,
            self.open.then(|| {
                std::rc::Rc::new(move |_: &mut Window, cx: &mut App| {
                    weak.update(cx, |this: &mut Self, cx| {
                        this.open = false;
                        cx.notify();
                    })
                    .ok();
                }) as std::rc::Rc<dyn Fn(&mut Window, &mut App)>
            }),
            cx,
        );

        let mut groups: Vec<AnyElement> = Vec::new();
        if let Some(lyrics) = &lyrics {
            let (kind, label) = sync_label(lyrics);
            let source = lyrics.source.as_deref().map_or("YouTube Music", |source| {
                source.trim_start_matches("Source:").trim()
            });
            groups.push(
                div()
                    .id("lyrics-provider")
                    .flex()
                    .items_center()
                    .h(px(26.))
                    .gap(px(6.))
                    .px(px(8.))
                    .text_size(theme::text::CAPTION)
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(ink.opacity(1.))
                    .tooltip(tooltip(label))
                    .child(sync_icon(kind, ink))
                    .child(
                        div()
                            .max_w(px(120.))
                            .truncate()
                            .child(SharedString::from(source.to_owned())),
                    )
                    .into_any_element(),
            );
        }
        if let Some(track) = track.as_ref().filter(|t| !t.title.is_empty()) {
            groups.push(search_button(track, ink));
            groups.extend(recognition_control(track, missing, cx));
            let artists = track.artists_line();
            let query = format!(
                "!ducky site:genius.com {} {}",
                artists.trim(),
                track.title.trim()
            );
            let label = match crate::i18n::locale() {
                "ru" => "Найти на Genius",
                "uk" => "Знайти на Genius",
                _ => "Search on Genius",
            };
            let svg = format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="#000" d="{GENIUS}"/></svg>"##
            );
            groups.push(
                square("lyrics-genius", ink)
                    .tooltip(tooltip(label))
                    .on_click(move |_, _, cx| {
                        cx.open_url(&format!("https://duckduckgo.com/?q={}", url_encode(&query)))
                    })
                    .child(inline_svg(
                        "liner-inline/genius".into(),
                        svg,
                        13.,
                        ink.opacity(0.7),
                    ))
                    .into_any_element(),
            );
        }
        if timed {
            let strong = offset != 0;
            let color = ink.opacity(if strong { 1. } else { 0.8 });
            let popover = self.open.then(|| {
                deferred(
                    div()
                        .absolute()
                        .top(px(32.))
                        .right_0()
                        .child(self.popover(offset, cx)),
                )
                .with_priority(10)
            });
            groups.push(
                div()
                    .relative()
                    .flex()
                    .items_center()
                    .h(px(26.))
                    .gap(px(2.))
                    .child(
                        square("lyrics-earlier", ink)
                            .tooltip(tooltip(format!("{} (-0.1s)", t("player.earlier"))))
                            .on_click(cx.listener(|this, _, _, cx| this.adjust(-100, cx)))
                            .child(icon(
                                "icons/mingcute/minimize-line.svg",
                                12.,
                                ink.opacity(0.7),
                            )),
                    )
                    .child(
                        div()
                            .id("lyrics-offset")
                            .flex()
                            .items_center()
                            .h(px(26.))
                            .gap(px(4.))
                            .px(px(6.))
                            .rounded(radius::CONTROL)
                            .cursor_pointer()
                            .hover(move |s| s.bg(ink.opacity(0.1)))
                            .font_family(theme::font::MONO)
                            .text_size(theme::text::CAPTION)
                            .font_weight(if strong {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .text_color(color)
                            // while open, the popover's outside press closes it
                            .when(!self.open, |this| {
                                this.on_click(cx.listener(|this, _, _, cx| {
                                    this.open = true;
                                    this.typed = None;
                                    cx.notify();
                                }))
                            })
                            .child(icon(
                                "icons/mingcute/time-line.svg",
                                12.,
                                ink.opacity(if strong { 1. } else { 0.5 }),
                            ))
                            .child(offset_badge(offset)),
                    )
                    .child(
                        square("lyrics-later", ink)
                            .tooltip(tooltip(format!("{} (+0.1s)", t("player.later"))))
                            .on_click(cx.listener(|this, _, _, cx| this.adjust(100, cx)))
                            .child(icon("icons/mingcute/add-line.svg", 12., ink.opacity(0.7))),
                    )
                    .children(popover)
                    .into_any_element(),
            );
        }
        if let (Some(track), Some(_)) = (track, &lyrics) {
            groups.push(
                square("lyrics-report", ink)
                    .tooltip(tooltip(t("player.report_lyrics.title")))
                    .on_click(move |_, _, cx| {
                        let track = track.clone();
                        Modals::global(cx)
                            .update(cx, |modals, cx| modals.show(Modal::LyricsReport(track), cx));
                    })
                    .child(icon("icons/mingcute/alert-line.svg", 14., ink.opacity(0.7)))
                    .into_any_element(),
            );
        }

        let mut row = div().flex().items_center().gap(px(2.));
        for (index, group) in groups.into_iter().enumerate() {
            if index > 0 {
                row = row.child(divider(ink));
            }
            row = row.child(group);
        }
        row
    }
}

/// Opens the dialog with other texts, a file and recognition.
fn search_button(track: &Track, ink: Hsla) -> AnyElement {
    let track = track.clone();
    square("lyrics-search", ink)
        .tooltip(tooltip(t("lyrics_search.title")))
        .on_click(move |_, _, cx| {
            let modal = Modal::LyricsSearch(track.clone());
            Modals::global(cx).update(cx, |modals, cx| modals.show(modal, cx));
        })
        .child(icon(
            "icons/mingcute/search2-line.svg",
            13.,
            ink.opacity(0.7),
        ))
        .into_any_element()
}

/// How far recognition is, a press stops it; without a text, the button that starts it.
fn recognition_control(track: &Track, missing: bool, cx: &mut App) -> Option<AnyElement> {
    let ink = cx.colors().text_primary;
    let progress = Recognition::global(cx).read(cx).progress(&track.id);
    if progress.is_none() && !missing {
        return None;
    }
    let button = div()
        .id("lyrics-recognition")
        .flex()
        .items_center()
        .h(px(26.))
        .gap(px(6.))
        .px(px(8.))
        .rounded(radius::CONTROL)
        .cursor_pointer()
        .hover(move |s| s.bg(ink.opacity(0.1)))
        .whitespace_nowrap()
        .text_size(theme::text::CAPTION)
        .font_weight(FontWeight::MEDIUM)
        .text_color(ink.opacity(0.8));
    let track = track.clone();
    Some(match progress {
        Some(progress) => button
            .tooltip(tooltip(t("common.cancel")))
            .on_click(move |_, _, cx| {
                Recognition::global(cx).update(cx, |this, cx| this.cancel(&track.id, cx));
            })
            .child(
                Spinner::new()
                    .size(px(12.))
                    .thickness(px(1.5))
                    .color(ink.opacity(0.7))
                    .track(gpui::transparent_black()),
            )
            .child(progress.label())
            .into_any_element(),
        None => button
            // the first time the dialog says what is downloaded
            .on_click(move |_, _, cx| {
                let ready = {
                    let recognition = Recognition::global(cx).read(cx);
                    recognition.is_installed(recognition.prefs().model)
                };
                if ready {
                    recognition_panel::recognize(track.clone(), cx);
                } else {
                    let modal = Modal::LyricsSearch(track.clone());
                    Modals::global(cx).update(cx, |modals, cx| modals.show(modal, cx));
                }
            })
            .child(icon("icons/mingcute/mic-line.svg", 13., ink.opacity(0.7)))
            .child(t("recognition.recognize"))
            .into_any_element(),
    })
}

/// `encodeURIComponent`.
fn url_encode(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'!'
            | b'~'
            | b'*'
            | b'\''
            | b'('
            | b')' => char::from(byte).to_string(),
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offsets_and_queries_are_formatted() {
        assert_eq!(offset_badge(0), "0.0s");
        assert_eq!(offset_badge(300), "+0.3s");
        assert_eq!(offset_badge(-250), "-0.25s");
        assert_eq!(url_encode("a b&ö"), "a%20b%26%C3%B6");
    }
}
