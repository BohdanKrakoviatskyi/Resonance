//! Port of `lyrics/store/{lyricsLibrary,lyricsCache}.ts`: fetched lyrics kept on disk.
//! These are blocking calls; run them off the UI thread.

use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use serde::{Deserialize, Serialize};

use super::local::{file_key, write_atomic};
use crate::{models::Lyrics, storage};

const HOUR: Duration = Duration::from_secs(3600);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HeldLyrics {
    pub lyrics: Lyrics,
    /// Unix milliseconds of the last answer from YouTube.
    pub last_checked_at: i64,
    pub stale: bool,
}

/// How long a stored text is used before asking again: untimed and line-timed texts can still
/// improve, word-timed ones rarely change.
pub fn lyrics_ttl(lyrics: &Lyrics) -> Duration {
    if lyrics.lines.iter().any(|line| !line.words.is_empty()) {
        HOUR * 24 * 7
    } else {
        HOUR * 6
    }
}

pub fn needs_check(held: &HeldLyrics, now_ms: i64) -> bool {
    held.stale || now_ms - held.last_checked_at >= lyrics_ttl(&held.lyrics).as_millis() as i64
}

fn root() -> PathBuf {
    storage::data_dir().join("lyrics")
}

fn path(root: &Path, track_id: &str) -> PathBuf {
    root.join(format!("{}.json", file_key(track_id)))
}

fn read_in(root: &Path, track_id: &str) -> Option<HeldLyrics> {
    serde_json::from_slice(&fs::read(path(root, track_id)).ok()?).ok()
}

fn store_in(root: &Path, track_id: &str, lyrics: &Lyrics) -> std::io::Result<()> {
    if lyrics.lines.is_empty() {
        return Ok(());
    }
    let held = HeldLyrics {
        lyrics: lyrics.clone(),
        last_checked_at: chrono::Utc::now().timestamp_millis(),
        stale: false,
    };
    fs::create_dir_all(root)?;
    write_atomic(&path(root, track_id), &serde_json::to_vec(&held)?)
}

pub fn read(track_id: &str) -> Option<HeldLyrics> {
    read_in(&root(), track_id)
}

/// Keeps a fetched text; empty ones are not stored.
pub fn store(track_id: &str, lyrics: &Lyrics) {
    if let Err(error) = store_in(&root(), track_id, lyrics) {
        log::warn!("lyrics of {track_id} not stored: {error}");
    }
}

/// The next read asks YouTube again.
pub fn mark_stale(track_id: &str) {
    let root = root();
    let Some(mut held) = read_in(&root, track_id) else {
        return;
    };
    held.stale = true;
    if let Ok(raw) = serde_json::to_vec(&held)
        && let Err(error) = write_atomic(&path(&root, track_id), &raw)
    {
        log::warn!("lyrics of {track_id} not updated: {error}");
    }
}

pub fn remove(track_id: &str) {
    if let Err(error) = fs::remove_file(path(&root(), track_id))
        && error.kind() != std::io::ErrorKind::NotFound
    {
        log::warn!("lyrics of {track_id} not removed: {error}");
    }
}

pub fn clear() {
    if let Err(error) = fs::remove_dir_all(root())
        && error.kind() != std::io::ErrorKind::NotFound
    {
        log::warn!("lyrics not cleared: {error}");
    }
}

/// `(count, bytes)` on disk.
pub fn usage() -> (usize, u64) {
    let entries = fs::read_dir(root()).into_iter().flatten().flatten();
    entries
        .filter_map(|entry| entry.metadata().ok())
        .fold((0, 0), |(count, bytes), meta| {
            (count + 1, bytes + meta.len())
        })
}
