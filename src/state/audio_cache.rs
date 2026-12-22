//! Port of `shared/storage/audioCache.ts`: played audio kept in the data directory, the least
//! recently played evicted first. All calls block.

use std::{
    fs,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use super::local::{file_key, write_atomic};
use crate::models::Track;

pub const DEFAULT_LIMIT_BYTES: u64 = 3 * 1024 * 1024 * 1024;
pub const MIN_LIMIT_BYTES: u64 = 250 * 1024 * 1024;

/// The extension of a standalone audio file, by its first bytes.
pub fn audio_extension(bytes: &[u8]) -> Option<&'static str> {
    let at = |offset: usize, magic: &[u8]| bytes.get(offset..offset + magic.len()) == Some(magic);
    if at(4, b"ftyp") {
        Some("m4a")
    } else if at(0, b"OggS") {
        Some("ogg")
    } else if at(0, &[0x1a, 0x45, 0xdf, 0xa3]) {
        Some("webm")
    } else if at(0, b"fLaC") {
        Some("flac")
    } else if at(0, b"RIFF") {
        Some("wav")
    } else if at(0, b"ID3") {
        Some("mp3")
    } else if bytes.len() > 1 && bytes[0] == 0xff && bytes[1] & 0xf6 == 0xf0 {
        Some("aac")
    } else if bytes.len() > 1 && bytes[0] == 0xff && bytes[1] & 0xe0 == 0xe0 {
        Some("mp3")
    } else {
        None
    }
}

/// `0` means no limit, anything else is at least [`MIN_LIMIT_BYTES`].
pub fn clamp_limit(bytes: u64) -> u64 {
    if bytes == 0 {
        0
    } else {
        bytes.max(MIN_LIMIT_BYTES)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CacheEntry {
    pub track: Track,
    pub file: String,
    pub bytes: u64,
    /// Unix milliseconds.
    pub saved_at: i64,
    pub last_played_at: i64,
}

/// The cache directory and its index.
pub struct AudioCache {
    root: PathBuf,
    pub entries: Vec<CacheEntry>,
}

fn delete(path: &Path) {
    if let Err(error) = fs::remove_file(path)
        && error.kind() != std::io::ErrorKind::NotFound
    {
        log::warn!("audio cache: {error}");
    }
}

impl AudioCache {
    pub fn open(root: PathBuf) -> Self {
        let values: Vec<serde_json::Value> = fs::read(root.join("index.json"))
            .ok()
            .and_then(|raw| serde_json::from_slice(&raw).ok())
            .unwrap_or_default();
        let entries = values
            .into_iter()
            .filter_map(|value| serde_json::from_value::<CacheEntry>(value).ok())
            .filter(|entry| root.join(&entry.file).is_file())
            .collect();
        Self { root, entries }
    }

    pub fn path_of(&self, entry: &CacheEntry) -> PathBuf {
        self.root.join(&entry.file)
    }

    pub fn total_bytes(&self) -> u64 {
        self.entries.iter().map(|entry| entry.bytes).sum()
    }

    fn save(&self) -> std::io::Result<()> {
        fs::create_dir_all(&self.root)?;
        write_atomic(
            &self.root.join("index.json"),
            &serde_json::to_vec(&self.entries)?,
        )
    }

    fn save_logged(&self) {
        if let Err(error) = self.save() {
            log::error!("audio cache index: {error}");
        }
    }

    pub fn store(&mut self, track: Track, bytes: &[u8]) -> std::io::Result<()> {
        let extension =
            audio_extension(bytes).ok_or_else(|| std::io::Error::other("not an audio file"))?;
        fs::create_dir_all(&self.root)?;
        let file = format!("{}.{extension}", file_key(&track.id));
        write_atomic(&self.root.join(&file), bytes)?;
        if let Some(ix) = self.entries.iter().position(|e| e.track.id == track.id) {
            let old = self.entries.remove(ix);
            if old.file != file {
                delete(&self.path_of(&old));
            }
        }
        let now = chrono::Utc::now().timestamp_millis();
        self.entries.push(CacheEntry {
            track,
            file,
            bytes: bytes.len() as u64,
            saved_at: now,
            last_played_at: now,
        });
        self.save()
    }

    pub fn touch(&mut self, track_id: &str) {
        if let Some(entry) = self.entries.iter_mut().find(|e| e.track.id == track_id) {
            entry.last_played_at = chrono::Utc::now().timestamp_millis();
            self.save_logged();
        }
    }

    pub fn remove(&mut self, track_id: &str) {
        if let Some(ix) = self.entries.iter().position(|e| e.track.id == track_id) {
            let entry = self.entries.remove(ix);
            delete(&self.path_of(&entry));
            self.save_logged();
        }
    }

    pub fn clear(&mut self) {
        for entry in std::mem::take(&mut self.entries) {
            delete(&self.path_of(&entry));
        }
        self.save_logged();
    }

    /// Over the limit, drops the least recently played down to 90 % of it.
    pub fn enforce_limit(&mut self, limit: u64) -> u64 {
        let mut total = self.total_bytes();
        if limit == 0 || total <= limit {
            return 0;
        }
        let before = total;
        let target = limit / 10 * 9;
        self.entries.sort_by_key(|entry| entry.last_played_at);
        while total > target && !self.entries.is_empty() {
            let entry = self.entries.remove(0);
            delete(&self.path_of(&entry));
            total -= entry.bytes;
        }
        self.save_logged();
        before - total
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evicts_the_oldest_down_to_ninety_percent_and_clears() {
        let root = super::super::test_data_dir().join("cache-test");
        let mut cache = AudioCache::open(root.clone());
        let audio = |len: usize| {
            let mut bytes = vec![0; len];
            bytes[..4].copy_from_slice(b"OggS");
            bytes
        };
        for (ix, id) in ["a", "b", "c"].iter().enumerate() {
            let track = Track {
                id: (*id).into(),
                ..Default::default()
            };
            cache.store(track, &audio(100)).unwrap();
            cache.entries.last_mut().unwrap().last_played_at = ix as i64;
        }
        assert!(cache.store(Track::default(), b"<html>").is_err());
        assert_eq!(cache.enforce_limit(0), 0);
        assert_eq!(cache.enforce_limit(250), 100);
        assert_eq!(
            cache
                .entries
                .iter()
                .map(|e| e.track.id.as_str())
                .collect::<Vec<_>>(),
            ["b", "c"]
        );
        assert_eq!(AudioCache::open(root.clone()).total_bytes(), 200);
        cache.clear();
        assert_eq!(AudioCache::open(root).total_bytes(), 0);
    }
}
