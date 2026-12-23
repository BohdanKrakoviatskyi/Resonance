//! `StorageFolderButton.tsx`: a folder icon that opens the folder in the file manager.

use std::path::{Path, PathBuf};

use gpui::{App, IntoElement, RenderOnce, Window};

use crate::{i18n::t, ui::IconButton};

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
pub fn reveal(folder: &Path, cx: &mut App) {
    if let Err(error) = std::fs::create_dir_all(folder) {
        log::warn!("cannot create {}: {error}", folder.display());
    }
    cx.open_with_system(folder);
}

impl RenderOnce for StorageFolderButton {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        IconButton::new(self.id, "icons/mingcute/folder-open-line.svg")
            .tooltip(t("settings.storage.open_folder_short"))
            .on_click(move |_, _, cx| reveal(&self.folder, cx))
    }
}
