//! `StorageFolderButton.tsx`: a folder icon that opens into "Open folder" under the pointer.

use std::{path::PathBuf, time::Duration};

use gpui::{
    Animation, AnimationExt as _, App, FontWeight, IntoElement, RenderOnce, TextRun, Window, div,
    font, prelude::*, px, svg,
};

use crate::{
    i18n::t,
    theme::{self, ActiveTheme as _},
    util::ease::out_quint_ui,
};

const ICON_SIZE: f32 = 28.;
const PADDING_LEFT: f32 = 10.;
const PADDING_RIGHT: f32 = 4.;

/// Opens `folder` in the system's file manager.
#[derive(IntoElement)]
pub struct StorageFolderButton {
    id: &'static str,
    folder: PathBuf,
}

impl StorageFolderButton {
    pub fn new(id: &'static str, folder: PathBuf) -> Self {
        Self { id, folder }
    }
}

/// Creates the folder if nothing was saved yet, then shows it.
pub fn reveal(folder: &std::path::Path, cx: &mut App) {
    if let Err(error) = std::fs::create_dir_all(folder) {
        log::warn!("cannot create {}: {error}", folder.display());
    }
    cx.reveal_path(folder);
}

impl RenderOnce for StorageFolderButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(self.id, cx, |_, _| (false, 0usize));
        let (hovered, changes) = *state.read(cx);
        let label = t("settings.storage.open_folder_short");
        let mut face = font(theme::font::SANS);
        face.weight = FontWeight::MEDIUM;
        let run = TextRun {
            len: label.len(),
            font: face,
            color: gpui::black(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line =
            window
                .text_system()
                .shape_line(label.clone(), theme::text::CAPTION, &[run], None);
        let closed = ICON_SIZE + PADDING_RIGHT;
        let open = PADDING_LEFT + f32::from(line.width).ceil() + closed;
        let colors = cx.colors();
        let (color, background) = if hovered {
            (colors.text_primary, colors.fill)
        } else {
            (colors.text_tertiary, gpui::transparent_black())
        };
        let folder = self.folder;
        let button = div()
            .id(self.id)
            .flex()
            .flex_none()
            .items_center()
            .justify_end()
            .h(px(28.))
            .pr(px(PADDING_RIGHT))
            .rounded(crate::theme::radius::CONTROL)
            .overflow_hidden()
            .cursor_pointer()
            .bg(background)
            .text_color(color)
            .text_size(theme::text::CAPTION)
            .font_weight(FontWeight::MEDIUM)
            .whitespace_nowrap()
            .on_hover(move |hovered, _, cx| {
                state.update(cx, |state, cx| {
                    *state = (*hovered, state.1 + 1);
                    cx.notify();
                })
            })
            .on_click(move |_, _, cx| reveal(&folder, cx))
            .children(hovered.then(|| div().child(label)))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .size(px(ICON_SIZE))
                    .child(
                        svg()
                            .path("icons/mingcute/folder-open-line.svg")
                            .size(px(16.))
                            .text_color(color),
                    ),
            );
        if changes == 0 {
            return button.w(px(closed)).into_any_element();
        }
        let (from, to) = if hovered {
            (closed, open)
        } else {
            (open, closed)
        };
        button
            .with_animation(
                (self.id, changes),
                Animation::new(Duration::from_millis(400)).with_easing(out_quint_ui()),
                move |button, t| button.w(px(from + (to - from) * t)),
            )
            .into_any_element()
    }
}
