//! `StorageDownloadsSection.tsx`: downloaded likes, imported files and the download limit.

use chrono::TimeZone as _;
use gpui::{App, Entity, IntoElement, SharedString, div, prelude::*, px, svg};

use super::{
    ClearKind, StorageTab, folder_button::StorageFolderButton, format,
    size_action::StorageSizeAction,
};
use crate::{
    features::settings::controls::{SettingRow, SettingSection},
    i18n::{t, t_with},
    state::{LocalTracks, SavedTracks, saved_tracks_store::SyncPhase},
    storage,
    theme::{ActiveTheme as _, radius},
    ui::{PresetPills, PresetSize, ToggleSwitch},
};

const LIMIT_OPTIONS: [u64; 4] = [2, 5, 20, 0];

/// A row led by a 36px icon tile.
fn tiled(icon: &'static str, row: SettingRow, cx: &App) -> Option<impl IntoElement + use<>> {
    let colors = cx.colors();
    row.visible().then(|| {
        div()
            .flex()
            .w_full()
            .items_center()
            .child(
                div()
                    .self_start()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .ml(px(16.))
                    .mt(px(11.))
                    .size(px(36.))
                    .rounded(radius::CONTROL)
                    .bg(colors.fill)
                    .child(
                        svg()
                            .path(icon)
                            .size(px(18.))
                            .text_color(colors.text_secondary),
                    ),
            )
            .child(div().flex_1().min_w_0().ml(px(-2.)).child(row))
    })
}

fn liked_description(saved: &SavedTracks) -> SharedString {
    if !saved.enabled() {
        return t("settings.storage.liked_status.disabled");
    }
    let status = saved.status();
    let pending = status.pending.to_string();
    let count: &[(&str, &str)] = &[("count", &pending)];
    match status.phase {
        SyncPhase::Saving => t_with("settings.storage.liked_status.saving", count),
        SyncPhase::Starting => t("settings.storage.liked_status.starting"),
        SyncPhase::Waiting => {
            let time = status
                .resume_at
                .and_then(|at| chrono::Local.timestamp_millis_opt(at).single())
                .unwrap_or_else(chrono::Local::now)
                .format("%H:%M")
                .to_string();
            t_with("settings.storage.liked_status.waiting", &[("time", &time)])
        }
        SyncPhase::Offline => t("settings.storage.liked_status.offline"),
        SyncPhase::Limit => t_with("settings.storage.liked_status.limit", count),
        SyncPhase::Disk => t("settings.storage.liked_status.disk"),
        SyncPhase::Idle | SyncPhase::Disabled => t_with(
            "settings.storage.liked_desc",
            &[("songs", &format::songs(saved.records().len() as u64))],
        ),
    }
}

/// `downloads` is the size of the download folder, `song` the size of a typical song.
pub fn downloads_section(tab: &Entity<StorageTab>, song: u64, cx: &App) -> SettingSection {
    let saved = SavedTracks::global(cx).read(cx);
    let (local_count, local_bytes) = LocalTracks::global(cx).read(cx).usage();
    let liked_bytes = saved.total_bytes();
    let saved_count = saved.records().len();
    let limit = saved.limit_bytes();
    let enabled = saved.enabled();

    let remove = |kind: ClearKind, bytes: u64| {
        let tab = tab.clone();
        move |_: &mut gpui::Window, cx: &mut App| {
            tab.update(cx, |tab, cx| tab.clear(kind, bytes, cx))
        }
    };

    let liked = SettingRow::new(t("settings.storage.categories.liked"))
        .title_key("settings.storage.categories.liked")
        .description(liked_description(saved))
        .control(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(
                    StorageSizeAction::new(
                        "storage-remove-liked",
                        liked_bytes,
                        t("settings.storage.remove"),
                        "settings.storage.remove_size",
                        remove(ClearKind::Liked, liked_bytes),
                    )
                    .disabled(liked_bytes == 0 && saved_count == 0),
                )
                .child(
                    ToggleSwitch::new("storage-download-liked", enabled).on_change(|on, _, cx| {
                        SavedTracks::global(cx).update(cx, |saved, cx| saved.set_enabled(on, cx))
                    }),
                ),
        );

    let local_description = if local_count > 0 {
        t_with(
            "settings.storage.local_desc",
            &[("songs", &format::songs(local_count as u64))],
        )
    } else {
        t("settings.storage.local_empty")
    };
    let local = SettingRow::new(t("settings.storage.categories.local"))
        .title_key("settings.storage.categories.local")
        .description(local_description)
        .control(
            // forgetting imports frees nothing: the files are the person's own
            StorageSizeAction::new(
                "storage-remove-local",
                local_bytes,
                t("settings.storage.remove"),
                "settings.storage.remove_size",
                remove(ClearKind::Local, 0),
            )
            .disabled(local_count == 0),
        );

    let limit_description = if limit > 0 {
        t_with(
            "settings.storage.downloads_limit_hint",
            &[("count", &format::estimate_songs(limit, song).to_string())],
        )
    } else {
        t("settings.storage.downloads_limit_unlimited")
    };
    let mut pills = PresetPills::new("storage-download-limit", limit)
        .preset_size(PresetSize::Md)
        .fill(false)
        .disabled(!enabled)
        .on_change(|bytes, _, cx| {
            let bytes = *bytes;
            SavedTracks::global(cx).update(cx, |saved, cx| saved.set_limit_bytes(bytes, cx))
        });
    for gigabytes in LIMIT_OPTIONS {
        let label = if gigabytes == 0 {
            t("settings.storage.no_limit")
        } else {
            format!("{gigabytes} GB").into()
        };
        pills = pills.option(gigabytes * format::GB, label);
    }
    let limit_row = SettingRow::new(t("settings.storage.downloads_limit"))
        .title_key("settings.storage.downloads_limit")
        .description(limit_description)
        .control(pills);

    let mut section = SettingSection::new()
        .label(t("settings.storage.downloads_title"))
        .action(StorageFolderButton::new(
            "storage-downloads-folder",
            storage::data_dir().join("saved-tracks"),
        ));
    section.extend(
        [
            tiled("icons/mingcute/heart-fill.svg", liked, cx),
            tiled("icons/mingcute/folder-open-line.svg", local, cx),
        ]
        .into_iter()
        .flatten()
        .map(IntoElement::into_any_element),
    );
    section.row(limit_row)
}
