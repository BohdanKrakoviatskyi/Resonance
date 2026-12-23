//! Port of `StatsForNerdsModal.tsx`, shown while `Modals.open` is `Modal::Stats`.

use std::time::Duration;

use gpui::{
    AnyElement, ClipboardItem, Context, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, Task, Window, div, prelude::FluentBuilder as _, px, relative, rgb, svg,
};

use crate::{
    i18n::t,
    player::{NerdStats, Player, StreamSource},
    state::{CachedTracks, Modal, Modals, YoutubeAuth},
    theme::{self, ActiveTheme as _, black, radius, white},
    ui::{
        Dialog, DialogActions, DialogButton, DialogHeader, ToastOptions, ToastVariant, show_toast,
    },
};

const POLL: Duration = Duration::from_millis(400);
const COPIED: Duration = Duration::from_millis(1_500);
const DASH: &str = "—";

fn format_bytes(bytes: u64) -> String {
    match bytes {
        0 => "0 B".into(),
        1..1024 => format!("{bytes} B"),
        1024..1_048_576 => format!("{:.1} KB", bytes as f64 / 1024.),
        _ => format!("{:.2} MB", bytes as f64 / 1_048_576.),
    }
}

fn format_expiry(expires_at_ms: Option<u64>, now_ms: i64) -> String {
    let Some(at) = expires_at_ms else {
        return "n/a".into();
    };
    let seconds = ((at as i64 - now_ms) as f64 / 1000.).round().max(0.) as u64;
    let (hours, minutes) = (seconds / 3600, seconds % 3600 / 60);
    if hours > 0 {
        format!("{hours}h{minutes}m")
    } else if minutes > 0 {
        format!("{minutes}m")
    } else {
        format!("{seconds}s")
    }
}

fn source_line(stats: &NerdStats, signed_in: bool) -> String {
    match stats.source {
        None => "idle".into(),
        Some(StreamSource::Youtube) => format!(
            "youtube / {} / {}",
            stats.client_name.as_deref().unwrap_or("innertube"),
            if signed_in {
                "tv-auth:fallback"
            } else {
                "anon"
            }
        ),
        Some(StreamSource::SoundCloud) => "soundcloud / anon".into(),
        Some(StreamSource::Local) => "local / file".into(),
        Some(StreamSource::Cache) => "cache / offline".into(),
    }
}

fn codecs_line(stats: &NerdStats) -> String {
    let mut parts = Vec::new();
    if let Some(codec) = &stats.codec {
        parts.push(match stats.itag {
            Some(itag) => format!("{codec} ({itag})"),
            None => codec.clone(),
        });
    }
    if let Some(bitrate) = stats.bitrate.filter(|&b| b > 0) {
        parts.push(format!("{} kbps", (bitrate as f64 / 1000.).round()));
    }
    if let Some(mime) = &stats.mime_type {
        parts.push(mime.split(';').next().unwrap_or(mime).to_owned());
    }
    if let Some(length) = stats.content_length.filter(|&l| l > 0) {
        parts.push(format_bytes(length));
    }
    if parts.is_empty() {
        DASH.into()
    } else {
        parts.join(" · ")
    }
}

fn mystery_text(stats: &NerdStats, now_ms: i64) -> String {
    let source = match stats.source {
        Some(StreamSource::Youtube) => "yt",
        Some(StreamSource::SoundCloud) => "sc",
        Some(StreamSource::Cache) => "cache",
        Some(StreamSource::Local) => "local",
        None => "none",
    };
    format!(
        "rs:{} ns:{} t:{:.2}/{:.2} b:{:.2}-{:.2} src:{source} blob:{} ttfb:{}ms exp:{} rec:{}",
        stats.ready_state,
        stats.network_state,
        stats.current_time_sec,
        stats.duration_sec.max(0.),
        stats.buffered_start_sec,
        stats.buffered_end_sec,
        u8::from(stats.from_cache),
        stats.ttfb_ms,
        format_expiry(stats.expires_at_ms, now_ms),
        stats.recovery_attempts,
    )
}

fn requested_at(ms: Option<u64>) -> String {
    ms.filter(|&ms| ms > 0)
        .and_then(|ms| chrono::DateTime::from_timestamp_millis(ms as i64))
        .map_or_else(
            || DASH.into(),
            |date| {
                date.with_timezone(&chrono::Local)
                    .format("%a %b %d %Y %H:%M:%S GMT%z")
                    .to_string()
            },
        )
}

fn buffer_percent(stats: &NerdStats) -> f32 {
    if stats.from_cache {
        return 100.;
    }
    let span = if stats.duration_sec > 0. {
        stats.duration_sec.min(120.)
    } else {
        60.
    };
    (stats.buffer_ahead_sec / span * 100.).clamp(0., 100.) as f32
}

fn dsp_line(stats: &NerdStats) -> String {
    let pitch = if stats.pitch_linked {
        "linked".to_owned()
    } else {
        format!("{:+.1}st", stats.pitch_semitones)
    };
    format!(
        "{}% / {:.2}x · pitch {pitch} · eq:{} · rev:{}",
        (stats.volume * 100.).round(),
        stats.playback_rate,
        if stats.eq_enabled { "on" } else { "off" },
        if stats.reverb_enabled { "on" } else { "off" },
    )
}

/// The rows as shown and as copied.
struct Report {
    stats: NerdStats,
    primary: String,
    secondary: Option<String>,
    source: String,
    cache: String,
    cached: bool,
    codecs: String,
    output: String,
    rate: Option<String>,
    mystery: String,
}

impl Report {
    fn dump(&self) -> String {
        let stats = &self.stats;
        let track = self
            .secondary
            .as_ref()
            .map(|id| format!(" (track: {id})"))
            .unwrap_or_default();
        [
            format!("Video ID: {}{track}", self.primary),
            format!("Source: {}", self.source),
            format!("Cache: {}", self.cache),
            format!("Codecs: {}", self.codecs),
            format!(
                "Volume / DSP: {}% / {:.2}x / pitch {:+.1}st / eq:{} / rev:{}",
                (stats.volume * 100.).round(),
                stats.playback_rate,
                stats.pitch_semitones,
                if stats.eq_enabled { "on" } else { "off" },
                if stats.reverb_enabled { "on" } else { "off" },
            ),
            format!(
                "Output: {} / {}",
                self.output,
                self.rate.as_deref().unwrap_or("bypass")
            ),
            format!("Buffer Health: {:.2} s", stats.buffer_ahead_sec),
            format!(
                "Requested: {} (TTFB {} ms)",
                requested_at(stats.requested_at_ms),
                stats.ttfb_ms
            ),
            format!("Mystery Text: {}", self.mystery),
        ]
        .join("\n")
    }
}

/// The "stats for nerds" dialog.
pub struct StatsModal {
    open: bool,
    copied: Option<Task<()>>,
    just_copied: bool,
    poll: Option<Task<()>>,
    _modals: Subscription,
}

impl StatsModal {
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        let modals = cx.observe(&Modals::global(cx), |this: &mut Self, _, cx| this.sync(cx));
        let mut this = Self {
            open: false,
            copied: None,
            just_copied: false,
            poll: None,
            _modals: modals,
        };
        this.sync(cx);
        this
    }

    fn sync(&mut self, cx: &mut Context<Self>) {
        let open = Modals::global(cx).read(cx).open == Some(Modal::Stats);
        if open == self.open {
            return;
        }
        self.open = open;
        self.just_copied = false;
        self.poll = open.then(|| {
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(POLL).await;
                    if this.update(cx, |_, cx| cx.notify()).is_err() {
                        break;
                    }
                }
            })
        });
        cx.notify();
    }

    fn report(&self, cx: &mut Context<Self>) -> Report {
        let player = Player::global(cx).read(cx);
        let stats = player.nerd_stats();
        let output = if stats.output_device.is_empty() || stats.output_device == "default" {
            player
                .default_output_label()
                .map_or_else(|| "default".into(), |label| format!("default ({label})"))
        } else {
            player
                .output_devices()
                .iter()
                .find(|device| device.id == stats.output_device)
                .map_or_else(|| stats.output_device.clone(), |d| d.label.clone())
        };
        let cached = stats
            .track_id
            .as_deref()
            .is_some_and(|id| CachedTracks::global(cx).read(cx).is_cached(id));
        let signed_in = YoutubeAuth::global(cx).read(cx).is_signed_in();
        let primary = stats
            .video_id
            .clone()
            .or_else(|| stats.track_id.clone())
            .unwrap_or_else(|| DASH.into());
        let secondary = stats
            .track_id
            .clone()
            .filter(|id| stats.video_id.as_ref().is_some_and(|video| video != id));
        let cache = if stats.from_cache {
            format!(
                "HIT ({}, file)",
                format_bytes(stats.cache_bytes.unwrap_or(0))
            )
        } else if cached {
            "CACHED (active stream)".into()
        } else if stats.track_id.is_none() {
            DASH.into()
        } else {
            "MISS (streaming)".into()
        };
        let now = chrono::Utc::now().timestamp_millis();
        Report {
            primary,
            secondary,
            source: source_line(&stats, signed_in),
            cache,
            cached,
            codecs: codecs_line(&stats),
            output,
            rate: stats
                .sample_rate
                .map(|rate| format!("{:.1}kHz", f64::from(rate) / 1000.)),
            mystery: mystery_text(&stats, now),
            stats,
        }
    }

    fn copy_id(&mut self, id: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(id.clone()));
        show_toast(
            cx,
            t("player.stats.copied_id"),
            ToastVariant::Success,
            ToastOptions::default().description(id),
        );
        self.just_copied = true;
        self.copied = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(COPIED).await;
            this.update(cx, |this, cx| {
                this.just_copied = false;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn body(&self, report: &Report, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.colors().clone();
        let dark = colors.bg_primary.l < 0.5;
        let row = |label: &'static str, value: AnyElement| {
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .py(px(4.))
                .child(
                    div()
                        .flex_none()
                        .w(px(136.))
                        .flex()
                        .justify_end()
                        .text_size(theme::text::CAPTION)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.text_secondary)
                        .child(label),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .font_family(theme::font::MONO)
                        .text_size(theme::text::CAPTION)
                        .line_height(px(17.))
                        .text_color(colors.text_primary)
                        .child(value),
                )
        };
        let text = |value: &str| {
            div()
                .child(SharedString::from(value.to_owned()))
                .into_any_element()
        };
        let muted = colors.text_tertiary;
        let pair = |value: String, note: Option<String>| {
            div()
                .flex()
                .flex_wrap()
                .gap_x(px(6.))
                .child(value)
                .children(note.map(|note| div().text_color(muted).child(note)))
                .into_any_element()
        };
        let stats = &report.stats;
        let copy = (report.primary != DASH).then(|| {
            let id = report.primary.clone();
            let (path, color) = if self.just_copied {
                ("icons/lu/lu-check.svg", colors.accent_brand_text)
            } else {
                ("icons/lu/lu-copy.svg", colors.text_secondary)
            };
            div()
                .id("stats-copy-id")
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(22.))
                .rounded(radius::CONTROL)
                .bg(colors.fill_hover)
                .hover(|s| s.bg(colors.fill_strong))
                .cursor_pointer()
                .tooltip(crate::ui::tooltip(t("player.stats.copy_id")))
                .on_click(cx.listener(move |this, _, _, cx| this.copy_id(id.clone(), cx)))
                .child(svg().path(path).size(px(12.)).text_color(color))
        });
        let video = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .child(SharedString::from(report.primary.clone())),
            )
            .children(
                report
                    .secondary
                    .as_ref()
                    .map(|id| div().text_color(muted).child(format!("/ {id}"))),
            )
            .children(copy)
            .into_any_element();
        let cache_color = if stats.from_cache {
            if dark { rgb(0x34d399) } else { rgb(0x059669) }.into()
        } else if report.cached {
            if dark { rgb(0x38bdf8) } else { rgb(0x0284c7) }.into()
        } else {
            colors.text_primary
        };
        let health = div()
            .flex()
            .items_center()
            .gap(px(10.))
            .child(
                div()
                    .flex_1()
                    .h(px(10.))
                    .rounded(crate::theme::radius::XS)
                    .overflow_hidden()
                    .bg(if dark { white(0.1) } else { black(0.15) })
                    .child(
                        div()
                            .h_full()
                            .w(relative(buffer_percent(stats) / 100.))
                            .bg(colors.accent_brand),
                    ),
            )
            .child(
                div()
                    .w(px(64.))
                    .flex_none()
                    .flex()
                    .justify_end()
                    .child(format!("{:.2} s", stats.buffer_ahead_sec)),
            )
            .into_any_element();
        div()
            .rounded(radius::ITEM)
            .bg(black(if dark { 0.45 } else { 0.04 }))
            .px(px(12.))
            .py(px(10.))
            .child(row("Video ID", video))
            .child(row("Source", text(&report.source)))
            .child(row(
                "Cache",
                div()
                    .text_color(cache_color)
                    .child(SharedString::from(report.cache.clone()))
                    .into_any_element(),
            ))
            .child(row("Codecs", text(&report.codecs)))
            .child(row("Volume / DSP", text(&dsp_line(stats))))
            .child(row(
                "Audio Output",
                pair(
                    report.output.clone(),
                    Some(format!("· {}", report.rate.as_deref().unwrap_or("direct"))),
                ),
            ))
            .child(row("Buffer Health", health))
            .child(row(
                "Stream Requested",
                pair(
                    requested_at(stats.requested_at_ms),
                    (stats.ttfb_ms > 0).then(|| format!("({} ms)", stats.ttfb_ms)),
                ),
            ))
            .child(row(
                "Mystery Text",
                div()
                    .text_color(colors.text_secondary)
                    .child(SharedString::from(report.mystery.clone()))
                    .into_any_element(),
            ))
            .into_any_element()
    }
}

impl Render for StatsModal {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let close = |cx: &mut gpui::App| {
            Modals::global(cx).update(cx, |modals, cx| modals.close(cx));
        };
        Dialog::new("stats-for-nerds")
            .open(self.open)
            .max_width(px(560.))
            .on_close(move |_, cx| close(cx))
            .when(self.open, |dialog| {
                let report = self.report(cx);
                let body = self.body(&report, cx);
                let dump = report.dump();
                dialog.child(
                    div()
                        .flex()
                        .flex_col()
                        .px(px(20.))
                        .pb(px(20.))
                        .child(DialogHeader::new(t("player.stats_for_nerds")).mb(px(12.)))
                        .child(body)
                        .child(
                            DialogActions::new()
                                .mt(px(16.))
                                .child(
                                    DialogButton::new("stats-copy-debug")
                                        .label(t("player.stats.copy_debug"))
                                        .on_click(move |_, _, cx| {
                                            cx.write_to_clipboard(ClipboardItem::new_string(
                                                dump.clone(),
                                            ));
                                            show_toast(
                                                cx,
                                                t("player.stats.copied_debug"),
                                                ToastVariant::Success,
                                                ToastOptions::default(),
                                            );
                                        }),
                                )
                                .child(
                                    DialogButton::new("stats-close")
                                        .primary()
                                        .label(t("common.close"))
                                        .on_click(move |_, _, cx| close(cx)),
                                ),
                        ),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_match_the_original_formats() {
        assert_eq!(format_bytes(2048), "2.0 KB");
        assert_eq!(format_bytes(3 * 1_048_576), "3.00 MB");
        assert_eq!(format_expiry(Some(3_900_000), 0), "1h5m");
        assert_eq!(format_expiry(None, 0), "n/a");
        let stats = NerdStats {
            codec: Some("opus".into()),
            itag: Some(251),
            bitrate: Some(128_400),
            mime_type: Some("audio/webm; codecs=opus".into()),
            ..NerdStats::default()
        };
        assert_eq!(codecs_line(&stats), "opus (251) · 128 kbps · audio/webm");
        assert_eq!(source_line(&stats, false), "idle");
    }
}
