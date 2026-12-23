//! `StorageLocationPill.tsx`. Storage cannot be moved here, so the pill names the folder and,
//! under the pointer, opens it.

use std::path::PathBuf;

use gpui::{App, FontWeight, IntoElement, RenderOnce, SharedString, Window, div, prelude::*, px};

use super::folder_button::reveal;
use crate::{
    features::settings::tabs::account::tiles::roll,
    i18n::t,
    theme::{self, ActiveTheme as _},
    ui::tooltip,
};

#[derive(IntoElement)]
pub struct StorageLocationPill {
    label: SharedString,
    folder: PathBuf,
}

impl StorageLocationPill {
    pub fn new(label: impl Into<SharedString>, folder: PathBuf) -> Self {
        Self {
            label: label.into(),
            folder,
        }
    }
}

/// `…/parent/name` of a long path.
pub fn short_path(dir: &std::path::Path) -> String {
    let parts: Vec<_> = dir
        .components()
        .filter_map(|part| match part {
            std::path::Component::Normal(name) => Some(name.to_string_lossy()),
            _ => None,
        })
        .collect();
    match parts.as_slice() {
        [.., parent, name] if parts.len() > 2 => {
            format!("…{sep}{parent}{sep}{name}", sep = std::path::MAIN_SEPARATOR)
        }
        _ => dir.display().to_string(),
    }
}

impl RenderOnce for StorageLocationPill {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state("storage-location", cx, |_, _| false);
        let hovered = *state.read(cx);
        let action = t("settings.storage.open_folder_short");
        let shown = if hovered {
            action.clone()
        } else {
            self.label.clone()
        };
        let colors = cx.colors();
        let (background, color) = if hovered {
            (colors.border_alpha_14, colors.text_primary)
        } else {
            (colors.fill, colors.text_secondary)
        };
        let full: SharedString = self.folder.display().to_string().into();
        let folder = self.folder;
        // as wide as the longer of its two texts
        let sizers = div()
            .flex()
            .flex_col()
            .items_center()
            .h(px(0.))
            .overflow_hidden()
            .opacity(0.)
            .child(self.label)
            .child(action);
        div()
            .id("storage-location-pill")
            .flex()
            .flex_col()
            .flex_none()
            .justify_center()
            .h(px(30.))
            .max_w(px(220.))
            .px(px(12.))
            .rounded(crate::theme::radius::CONTROL)
            .overflow_hidden()
            .cursor_pointer()
            .bg(background)
            .text_color(color)
            .text_size(theme::text::BODY)
            .line_height(px(18.))
            .font_weight(FontWeight::MEDIUM)
            .whitespace_nowrap()
            .text_center()
            .tooltip(tooltip(full))
            .on_hover(move |hovered, _, cx| {
                state.update(cx, |state, cx| {
                    *state = *hovered;
                    cx.notify();
                })
            })
            .on_click(move |_, _, cx| reveal(&folder, cx))
            .child(sizers)
            .child(roll("storage-location-text", shown, window, cx))
    }
}
