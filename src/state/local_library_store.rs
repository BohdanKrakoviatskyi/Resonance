//! Port of `library/local/store/localLibraryStore.ts`.

use std::{collections::HashSet, path::PathBuf};

use gpui::{App, AppContext as _, Context, EventEmitter, PathPromptOptions};

use super::local::{self, LocalImportResult, LocalRecord};
use crate::{models::Track, storage};

/// An import finished.
pub struct LocalImported(pub LocalImportResult);

/// The audio files of this device, newest first.
pub struct LocalTracks {
    root: PathBuf,
    records: Vec<LocalRecord>,
    tracks: Vec<Track>,
    missing: HashSet<String>,
    importing: usize,
}

global_store!(LocalTracks);

impl EventEmitter<LocalImported> for LocalTracks {}

pub(super) fn init(cx: &mut App) {
    let root = storage::data_dir().join("local-tracks");
    let mut store = LocalTracks {
        records: local::read_index(&root),
        root,
        tracks: Vec::new(),
        missing: HashSet::new(),
        importing: 0,
    };
    store.rebuild();
    super::install(store, cx).update(cx, |store, cx| store.refresh_missing(cx));
}

impl LocalTracks {
    fn rebuild(&mut self) {
        self.records
            .sort_by_key(|record| std::cmp::Reverse(record.added_at));
        self.tracks = self.records.iter().map(LocalRecord::to_track).collect();
    }

    pub fn records(&self) -> &[LocalRecord] {
        &self.records
    }

    pub fn tracks(&self) -> &[Track] {
        &self.tracks
    }

    pub fn importing(&self) -> bool {
        self.importing > 0
    }

    /// The file of a `local:` track, `None` when unknown or gone.
    pub fn path_for(&self, track_id: &str) -> Option<PathBuf> {
        if self.missing.contains(track_id) {
            return None;
        }
        let record = self.records.iter().find(|r| r.id == track_id)?;
        Some(record.path.clone())
    }

    /// The file was moved or deleted.
    pub fn is_missing(&self, track_id: &str) -> bool {
        self.missing.contains(track_id)
    }

    /// `(tracks, bytes of their files)`.
    pub fn usage(&self) -> (usize, u64) {
        let bytes = self.records.iter().map(|record| record.byte_size).sum();
        (self.records.len(), bytes)
    }

    /// Looks for moved or deleted files.
    pub fn refresh_missing(&mut self, cx: &mut Context<Self>) {
        let paths: Vec<_> = self
            .records
            .iter()
            .map(|record| (record.id.clone(), record.path.clone()))
            .collect();
        let work = cx.background_spawn(async move {
            paths
                .into_iter()
                .filter(|(_, path)| !path.is_file())
                .map(|(id, _)| id)
                .collect::<HashSet<_>>()
        });
        cx.spawn(async move |this, cx| {
            let missing = work.await;
            let _ = this.update(cx, |this, cx| {
                this.missing = missing;
                cx.notify();
            });
        })
        .detach();
    }

    /// Adds files and folders; answers with [`LocalImported`].
    pub fn import_paths(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        if paths.is_empty() {
            return;
        }
        self.importing += 1;
        cx.notify();
        let known = self.records.iter().map(|r| r.id.clone()).collect();
        let root = self.root.clone();
        let work = cx.background_spawn(async move { local::import(&paths, known, &root) });
        cx.spawn(async move |this, cx| {
            let mut result = work.await;
            let _ = this.update(cx, |this, cx| {
                this.importing -= 1;
                // two imports may have overlapped
                let before = result.added.len();
                result
                    .added
                    .retain(|new| !this.records.iter().any(|r| r.id == new.id));
                result.duplicates += before - result.added.len();
                if !result.added.is_empty() {
                    this.records.extend(result.added.iter().cloned());
                    this.changed(cx);
                }
                cx.emit(LocalImported(result));
                cx.notify();
            });
        })
        .detach();
    }

    /// Asks for files or folders with the system dialog and imports them.
    pub fn pick_files(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: true,
            multiple: true,
            prompt: None,
        });
        cx.spawn(async move |this, cx| match picked.await {
            Ok(Ok(Some(paths))) => {
                let _ = this.update(cx, |this, cx| this.import_paths(paths, cx));
            }
            Ok(Err(error)) => log::error!("file dialog: {error}"),
            _ => {}
        })
        .detach();
    }

    /// Forgets the tracks; their files stay.
    pub fn remove(&mut self, track_ids: &[String], cx: &mut Context<Self>) {
        let (gone, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.records)
            .into_iter()
            .partition(|record| track_ids.contains(&record.id));
        self.records = kept;
        self.missing.retain(|id| !track_ids.contains(id));
        cx.background_spawn(async move { local::delete_covers(&gone) })
            .detach();
        self.changed(cx);
    }

    /// Returns how many were forgotten.
    pub fn remove_all(&mut self, cx: &mut Context<Self>) -> usize {
        let ids: Vec<_> = self.records.iter().map(|r| r.id.clone()).collect();
        self.remove(&ids, cx);
        ids.len()
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        self.rebuild();
        if let Err(error) = local::write_index(&self.root, &self.records) {
            log::error!("local library: {error}");
        }
        cx.notify();
    }
}
