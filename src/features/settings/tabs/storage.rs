//! `StorageTab.tsx`: what the app keeps on this computer, its limits and its removal.

mod downloads;
mod folder_button;
mod format;
mod location_pill;
mod measure;
mod overview;
mod size_action;

use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, AnyElement, App, Context, FontWeight, IntoElement, Render,
    Subscription, Task, Window, div, prelude::*, px, relative, svg,
};

use self::{
    downloads::downloads_section,
    folder_button::StorageFolderButton,
    location_pill::{StorageLocationPill, short_path},
    measure::DiskUsage,
    overview::storage_overview,
    size_action::StorageSizeAction,
};
use crate::{
    features::settings::controls::{SettingRow, SettingSection, search_query},
    i18n::{t, t_with},
    state::{CachedTracks, LocalTracks, SavedTracks, lyrics_library},
    storage,
    theme::{self, ActiveTheme as _},
    ui::{Button, PresetPills, PresetSize, ToggleSwitch},
    util::ease::out_quint_ui,
};

const CACHE_LIMIT_OPTIONS: [u64; 4] = [format::GB, 3 * format::GB, 10 * format::GB, 0];
const FALLBACK_SONG_BYTES: u64 = 4 * 1024 * 1024;
const MIN_SONG_BYTES: u64 = 2 * 1024 * 1024;
const MAX_SONG_BYTES: u64 = 12 * 1024 * 1024;
const MEASURE_DELAY: Duration = Duration::from_millis(600);

/// What is being removed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClearKind {
    Cache,
    Liked,
    Local,
}

/// The title and subtitle keys of a removal, while it runs and once done.
fn copy(kind: ClearKind, done: bool) -> (&'static str, &'static str) {
    match (kind, done) {
        (ClearKind::Cache, false) => (
            "settings.storage.clearing_title",
            "settings.storage.clearing_subtitle",
        ),
        (ClearKind::Cache, true) => (
            "settings.storage.cleared_title",
            "settings.storage.cleared_subtitle",
        ),
        (ClearKind::Liked, false) => (
            "settings.storage.removing_liked_title",
            "settings.storage.removing_subtitle",
        ),
        (ClearKind::Liked, true) => (
            "settings.storage.removed_title",
            "settings.storage.removed_liked_subtitle",
        ),
        (ClearKind::Local, false) => (
            "settings.storage.removing_local_title",
            "settings.storage.removing_subtitle",
        ),
        (ClearKind::Local, true) => (
            "settings.storage.removed_title",
            "settings.storage.removed_local_subtitle",
        ),
    }
}

#[derive(Clone, Copy)]
enum Screen {
    Main,
    Clearing { kind: ClearKind, from: f32, to: f32 },
    Cleared { kind: ClearKind, freed: u64 },
}

/// The storage settings.
pub struct StorageTab {
    screen: Screen,
    disk: DiskUsage,
    measured: bool,
    measuring: Option<Task<()>>,
    clearing: Option<Task<()>>,
    _subscriptions: [Subscription; 3],
}

impl StorageTab {
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        let subscriptions = [
            cx.observe(&CachedTracks::global(cx), |this, _, cx| this.changed(cx)),
            cx.observe(&SavedTracks::global(cx), |this, _, cx| this.changed(cx)),
            cx.observe(&LocalTracks::global(cx), |_, _, cx| cx.notify()),
        ];
        let mut this = Self {
            screen: Screen::Main,
            disk: DiskUsage::default(),
            measured: false,
            measuring: None,
            clearing: None,
            _subscriptions: subscriptions,
        };
        this.measure(Duration::ZERO, cx);
        this
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        self.measure(MEASURE_DELAY, cx);
        cx.notify();
    }

    fn measure(&mut self, delay: Duration, cx: &mut Context<Self>) {
        self.measuring = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let disk = cx.background_spawn(async { measure::measure() }).await;
            let _ = this.update(cx, |this, cx| {
                this.disk = disk;
                this.measured = true;
                cx.notify();
            });
        }));
    }

    fn progress(&mut self, to: f32, cx: &mut Context<Self>) {
        if let Screen::Clearing { kind, to: from, .. } = self.screen {
            self.screen = Screen::Clearing { kind, from, to };
            cx.notify();
        }
    }

    /// Removes one kind of files behind the progress screen.
    pub fn clear(&mut self, kind: ClearKind, expected: u64, cx: &mut Context<Self>) {
        self.screen = Screen::Clearing {
            kind,
            from: 0.15,
            to: 0.4,
        };
        cx.notify();
        let lyrics = match kind {
            ClearKind::Cache => {
                CachedTracks::global(cx).update(cx, |cache, cx| cache.clear(cx));
                Some(cx.background_spawn(async { lyrics_library::clear() }))
            }
            ClearKind::Liked => {
                SavedTracks::global(cx).update(cx, |saved, cx| saved.remove_all(cx));
                None
            }
            ClearKind::Local => {
                LocalTracks::global(cx).update(cx, |local, cx| local.remove_all(cx));
                None
            }
        };
        self.clearing = Some(cx.spawn(async move |this, cx| {
            let pause = |ms| cx.background_executor().timer(Duration::from_millis(ms));
            let least = pause(900);
            if let Some(lyrics) = lyrics {
                lyrics.await;
            }
            least.await;
            for (progress, rest) in [(0.8, 260), (1., 140)] {
                let _ = this.update(cx, |this, cx| this.progress(progress, cx));
                cx.background_executor()
                    .timer(Duration::from_millis(rest))
                    .await;
            }
            let _ = this.update(cx, |this, cx| {
                this.screen = Screen::Cleared {
                    kind,
                    freed: expected,
                };
                this.measure(Duration::ZERO, cx);
                cx.notify();
            });
        }));
    }

    fn main_screen(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let cache = CachedTracks::global(cx).read(cx);
        let cache_bytes = cache.total_bytes() + self.disk.lyrics;
        let cache_limit = cache.limit_bytes();
        let visible_online = cache.visible_online();
        let cached: (u64, usize) = (cache.total_bytes(), cache.items().len());
        let saved = SavedTracks::global(cx).read(cx);
        let saved_usage = (saved.total_bytes(), saved.records().len());
        let (local_count, local_bytes) = LocalTracks::global(cx).read(cx).usage();
        // before the folder is measured the records stand in for it
        let downloads = if self.measured {
            self.disk.downloads
        } else {
            saved_usage.0
        };
        let song = [(local_bytes, local_count), saved_usage, cached]
            .into_iter()
            .find(|(bytes, count)| *bytes > 0 && *count > 0)
            .map_or(FALLBACK_SONG_BYTES, |(bytes, count)| {
                (bytes / count as u64).clamp(MIN_SONG_BYTES, MAX_SONG_BYTES)
            });

        let limit_description = if cache_limit > 0 {
            t_with(
                "settings.storage.cache_limit_hint",
                &[(
                    "count",
                    &format::estimate_songs(cache_limit, song).to_string(),
                )],
            )
        } else {
            t("settings.storage.cache_limit_unlimited")
        };
        let mut limits = PresetPills::new("storage-cache-limit", cache_limit)
            .preset_size(PresetSize::Md)
            .fill(false)
            .on_change(|bytes, _, cx| {
                let bytes = *bytes;
                CachedTracks::global(cx).update(cx, |cache, cx| cache.set_limit_bytes(bytes, cx))
            });
        for bytes in CACHE_LIMIT_OPTIONS {
            let label = if bytes == 0 {
                t("settings.storage.no_limit")
            } else {
                format!("{} GB", bytes / format::GB).into()
            };
            limits = limits.option(bytes, label);
        }

        let data = storage::data_dir();
        let custom = std::env::var_os("RESONANCE_DATA_DIR").is_some();
        let location_label = if custom {
            short_path(&data).into()
        } else {
            t("settings.storage.location_default")
        };

        let tab = cx.entity();
        let clear = StorageSizeAction::new(
            "storage-clear-cache",
            cache_bytes,
            t("settings.storage.clear"),
            "settings.storage.clear_size",
            move |_, cx| tab.update(cx, |tab, cx| tab.clear(ClearKind::Cache, cache_bytes, cx)),
        )
        .disabled(cache_bytes == 0);

        let cache_section = SettingSection::new()
            .label(t("settings.storage.cache_title"))
            .action(StorageFolderButton::new(
                "storage-cache-folder",
                data.join("audio-cache"),
            ))
            .row(
                SettingRow::keyed(
                    "settings.storage.cache_row_title",
                    "settings.storage.cache_row_desc",
                )
                .control(clear),
            )
            .row(
                SettingRow::new(t("settings.storage.cache_limit"))
                    .title_key("settings.storage.cache_limit")
                    .description(limit_description)
                    .control(limits),
            )
            .row(
                SettingRow::keyed(
                    "settings.storage.location",
                    "settings.storage.location_desc",
                )
                .control(StorageLocationPill::new(location_label, data.clone())),
            )
            .row(
                SettingRow::keyed(
                    "settings.storage.cached_in_library",
                    "settings.storage.cached_in_library_desc",
                )
                .control(
                    ToggleSwitch::new("storage-cached-visible", visible_online).on_change(
                        |on, _, cx| {
                            CachedTracks::global(cx)
                                .update(cx, |cache, cx| cache.set_visible_online(on, cx))
                        },
                    ),
                ),
            );

        let searching = !search_query().trim().is_empty();
        let overview = (!searching).then(|| {
            let free = self.disk.free;
            storage_overview(downloads + local_bytes, cache_bytes, free, window, cx)
                .into_any_element()
        });
        let tab = cx.entity();
        div()
            .flex()
            .flex_col()
            .w_full()
            .gap(px(18.))
            .pt(px(8.))
            .pb(px(4.))
            .children(overview)
            .child(downloads_section(&tab, song, cx))
            .child(cache_section)
            .into_any_element()
    }
}

/// The centred column of the progress and result screens.
fn notice(
    mark: Option<&'static str>,
    title: gpui::SharedString,
    text: &str,
    cx: &App,
) -> gpui::Div {
    let colors = cx.colors();
    div()
        .flex()
        .flex_col()
        .flex_1()
        .items_center()
        .justify_center()
        .w_full()
        .min_h(px(460.))
        .px(px(16.))
        .py(px(24.))
        .text_center()
        .children(mark.map(|icon| {
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(64.))
                .mb(px(8.))
                .rounded_full()
                .bg(colors.border_alpha_14)
                .child(
                    svg()
                        .path(icon)
                        .size(px(32.))
                        .text_color(colors.text_primary),
                )
        }))
        .child(
            div()
                .mt(px(8.))
                .text_size(theme::text::HEADING)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.text_primary)
                .child(title),
        )
        .child(
            div()
                .mt(px(4.))
                .max_w(px(340.))
                .text_size(theme::text::BODY)
                .line_height(px(19.5))
                .text_color(colors.text_tertiary)
                .child(t(text)),
        )
}

impl Render for StorageTab {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let root = div().flex().flex_col().flex_1().w_full();
        let screen = match self.screen {
            Screen::Main => self.main_screen(window, cx),
            Screen::Clearing { kind, from, to } => {
                let (title, text) = copy(kind, false);
                let colors = cx.colors();
                let (track, bar) = (colors.border_alpha_14, colors.text_primary);
                notice(Some("icons/solar/trash-bin2.svg"), t(title), text, cx)
                    .child(
                        div()
                            .mt(px(20.))
                            .w(px(200.))
                            .h(px(4.))
                            .rounded_full()
                            .overflow_hidden()
                            .bg(track)
                            .child(
                                div().h_full().rounded_full().bg(bar).with_animation(
                                    ("storage-progress", (to * 100.) as usize),
                                    Animation::new(Duration::from_millis(200))
                                        .with_easing(out_quint_ui()),
                                    move |fill, t| fill.w(relative(from + (to - from) * t)),
                                ),
                            ),
                    )
                    .into_any_element()
            }
            Screen::Cleared { kind, freed } => {
                let (title, text) = copy(kind, true);
                let title = if freed > 0 {
                    t_with(
                        "settings.storage.freed_title",
                        &[("size", &format::bytes(freed))],
                    )
                } else {
                    t(title)
                };
                notice(
                    Some("icons/mingcute/check-circle-fill.svg"),
                    title,
                    text,
                    cx,
                )
                .child(
                    div().mt(px(24.)).child(
                        Button::new("storage-done")
                            .secondary()
                            .label(t("settings.storage.done_button"))
                            .min_w(px(120.))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.screen = Screen::Main;
                                cx.notify();
                            })),
                    ),
                )
                .into_any_element()
            }
        };
        root.child(screen)
    }
}

#[cfg(test)]
mod tests;
