//! `StorageOverview.tsx`: the total, what is free and the split between music and cache.

use gpui::{App, IntoElement, Window, div, prelude::*, rgb};

use super::format;
use crate::{
    i18n::{t, t_with},
    theme::{self, ActiveTheme as _},
    ui::{UsageOverview, UsageSegment},
};

const LOW_DISK_BYTES: u64 = 2 * format::GB;

pub fn storage_overview(
    music: u64,
    cache: u64,
    free: Option<u64>,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let total = format::bytes(format::tweened("storage-total", music + cache, window, cx));
    let (value, unit) = total.split_once(' ').unwrap_or((total.as_str(), ""));
    let colors = cx.colors();
    let segment = |key: &'static str, label_key: &str, bytes: u64, color| UsageSegment {
        key: key.into(),
        value: bytes as f64,
        color,
        label: Some(format!("{} {}", t(label_key), format::bytes(bytes)).into()),
    };
    let segments = vec![
        segment(
            "music",
            "settings.storage.music_title",
            music,
            colors.text_primary,
        ),
        segment(
            "cache",
            "settings.storage.cache_title",
            cache,
            colors.text_tertiary.opacity(0.6),
        ),
    ];
    let mut overview =
        UsageOverview::new("storage-usage", value.to_owned(), segments).unit(unit.to_owned());
    if let Some(free) = free {
        let color = if free < LOW_DISK_BYTES {
            colors.accent_secondary
        } else {
            colors.text_tertiary
        };
        overview = overview.meta(div().text_size(theme::text::BODY).text_color(color).child(
            t_with(
                "settings.storage.free_on_disk",
                &[("size", &format::free(free))],
            ),
        ));
    }
    overview
}
