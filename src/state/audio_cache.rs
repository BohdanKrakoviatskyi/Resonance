//! Port of `shared/storage/audioCache.ts`: played audio kept in the data directory, the least
//! recently played evicted first. All calls block.

use std::{
    collections::HashMap,
    fs::{self, File, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

use super::local::{file_key, write_atomic};
use crate::models::Track;

pub const DEFAULT_LIMIT_BYTES: u64 = 3 * 1024 * 1024 * 1024;
pub const MIN_LIMIT_BYTES: u64 = 250 * 1024 * 1024;
const HEAD_LIMIT_BYTES: usize = 256 * 1024;
const HEAD_ENTRIES: usize = 32;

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
    head_cache: HashMap<(String, u32), (Vec<u8>, u64)>,
    active: HashMap<String, Arc<ActiveWrite>>,
}

pub struct ActiveWrite {
    track: Track,
    temp_path: PathBuf,
    content_length: u64,
    file: Mutex<Option<File>>,
    written: Mutex<u64>,
    cancelled: AtomicBool,
}

impl ActiveWrite {
    fn write(&self, offset: u64, data: &[u8]) -> bool {
        if self.cancelled.load(Ordering::Relaxed) {
            return false;
        }
        let mut slot = self.file.lock();
        if slot.is_none() {
            match OpenOptions::new()
                .create(true)
                .truncate(false)
                .write(true)
                .open(&self.temp_path)
            {
                Ok(file) => *slot = Some(file),
                Err(_) => return false,
            }
        }
        let written = match slot.as_mut() {
            Some(file) => {
                file.seek(SeekFrom::Start(offset)).is_ok() && file.write_all(data).is_ok()
            }
            None => false,
        };
        if !written {
            *slot = None;
            return false;
        }
        let end = offset + data.len() as u64;
        let mut written = self.written.lock();
        if end > *written {
            *written = end;
        }
        true
    }

    fn close(&self) {
        if let Some(mut file) = self.file.lock().take() {
            let _ = file.flush();
        }
    }

}

pub struct ProgressiveWriter {
    cache: Arc<Mutex<AudioCache>>,
    entry: Arc<ActiveWrite>,
    itag: u32,
    limit: u64,
    generation: Arc<Mutex<u64>>,
    started_generation: u64,
    on_finish: Option<Box<dyn FnOnce() + Send>>,
    finished: bool,
}

impl ProgressiveWriter {
    pub fn new(
        cache: Arc<Mutex<AudioCache>>,
        entry: Arc<ActiveWrite>,
        itag: u32,
        limit: u64,
        generation: Arc<Mutex<u64>>,
        started_generation: u64,
        on_finish: impl FnOnce() + Send + 'static,
    ) -> Self {
        Self {
            cache,
            entry,
            itag,
            limit,
            generation,
            started_generation,
            on_finish: Some(Box::new(on_finish)),
            finished: false,
        }
    }

    pub fn write(&self, offset: u64, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        let mut cache = self.cache.lock();
        if *self.generation.lock() != self.started_generation {
            return;
        }
        cache.append_chunk(&self.entry.track.id, self.itag, &self.entry, offset, bytes);
    }

    pub fn finish(mut self, ok: bool) {
        self.finish_inner(ok);
    }

    fn finish_inner(&mut self, ok: bool) {
        if self.finished {
            return;
        }
        self.finished = true;
        let on_finish = self.on_finish.take();
        {
            let mut cache = self.cache.lock();
            if *self.generation.lock() != self.started_generation {
                cache.discard_write(&self.entry);
            } else if cache.finalize_write(&self.entry, ok) {
                cache.enforce_limit(self.limit);
            }
        }
        if let Some(on_finish) = on_finish {
            on_finish();
        }
    }
}

impl Drop for ProgressiveWriter {
    fn drop(&mut self) {
        self.finish_inner(false);
    }
}

fn prune_orphans(root: &Path) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.ends_with(".part") {
            let _ = fs::remove_file(entry.path());
        }
    }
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
        prune_orphans(&root);
        let path = root.join("index.json");
        let values: Vec<serde_json::Value> = match fs::read(&path) {
            Ok(raw) => match serde_json::from_slice(&raw) {
                Ok(values) => values,
                Err(error) => {
                    log::warn!("audio cache index is unreadable: {error}");
                    crate::storage::quarantine(&path);
                    Vec::new()
                }
            },
            Err(_) => Vec::new(),
        };
        let entries = values
            .into_iter()
            .filter_map(|value| serde_json::from_value::<CacheEntry>(value).ok())
            .filter(|entry| root.join(&entry.file).is_file())
            .collect();
        Self {
            root,
            entries,
            head_cache: HashMap::new(),
            active: HashMap::new(),
        }
    }

    pub fn path_of(&self, entry: &CacheEntry) -> PathBuf {
        self.root.join(&entry.file)
    }

    pub fn head_bytes(&self, video_id: &str, itag: u32) -> Option<(Vec<u8>, u64)> {
        self.head_cache
            .get(&(video_id.to_owned(), itag))
            .cloned()
    }

    pub fn store_head_bytes(&mut self, video_id: &str, itag: u32, bytes: &[u8], total: u64) {
        if bytes.is_empty() || bytes.len() > HEAD_LIMIT_BYTES * 2 {
            return;
        }
        let key = (video_id.to_owned(), itag);
        if self.head_cache.len() >= HEAD_ENTRIES
            && !self.head_cache.contains_key(&key)
            && let Some(old) = self.head_cache.keys().next().cloned()
        {
            self.head_cache.remove(&old);
        }
        let cap = bytes
            .len()
            .min(HEAD_LIMIT_BYTES)
            .min(usize::try_from(total).unwrap_or(usize::MAX));
        self.head_cache
            .insert(key, (bytes[..cap].to_vec(), total));
    }

    fn remove_heads(&mut self, video_id: &str) {
        self.head_cache.retain(|(id, _), _| id != video_id);
    }

    pub fn begin_write(&mut self, track: Track, content_length: u64) -> Option<Arc<ActiveWrite>> {
        if track.id.is_empty() || track.is_local() {
            return None;
        }
        if self.entries.iter().any(|entry| entry.track.id == track.id) {
            return None;
        }
        if self.active.contains_key(&track.id) {
            return None;
        }
        fs::create_dir_all(&self.root).ok()?;
        let temp_path = self.root.join(format!("{}.part", file_key(&track.id)));
        let entry = Arc::new(ActiveWrite {
            track,
            temp_path,
            content_length,
            file: Mutex::new(None),
            written: Mutex::new(0),
            cancelled: AtomicBool::new(false),
        });
        self.active.insert(entry.track.id.clone(), entry.clone());
        Some(entry)
    }

    pub fn append_chunk(
        &mut self,
        video_id: &str,
        itag: u32,
        entry: &Arc<ActiveWrite>,
        offset: u64,
        data: &[u8],
    ) {
        if offset == 0 && !data.is_empty() {
            self.store_head_bytes(video_id, itag, data, entry.content_length);
        }
        entry.write(offset, data);
    }

    pub fn finalize_write(&mut self, entry: &Arc<ActiveWrite>, ok: bool) -> bool {
        self.active.remove(&entry.track.id);
        entry.close();
        if !ok || entry.cancelled.load(Ordering::Relaxed) {
            let _ = fs::remove_file(&entry.temp_path);
            return false;
        }
        let Ok(meta) = fs::metadata(&entry.temp_path) else {
            let _ = fs::remove_file(&entry.temp_path);
            return false;
        };
        let len = meta.len();
        if len == 0 || (entry.content_length > 0 && len < entry.content_length) {
            let _ = fs::remove_file(&entry.temp_path);
            return false;
        }
        let Ok(mut head) = File::open(&entry.temp_path) else {
            let _ = fs::remove_file(&entry.temp_path);
            return false;
        };
        let mut magic = [0u8; 64];
        let read = head.read(&mut magic).unwrap_or(0);
        let Some(extension) = audio_extension(&magic[..read]) else {
            let _ = fs::remove_file(&entry.temp_path);
            return false;
        };
        let file = format!("{}.{extension}", file_key(&entry.track.id));
        let final_path = self.root.join(&file);
        if final_path.exists() {
            let _ = fs::remove_file(&final_path);
        }
        if fs::rename(&entry.temp_path, &final_path).is_err() {
            let _ = fs::remove_file(&entry.temp_path);
            return false;
        }
        if let Some(ix) = self.entries.iter().position(|e| e.track.id == entry.track.id) {
            let old = self.entries.remove(ix);
            if old.file != file {
                delete(&self.path_of(&old));
            }
        }
        let now = chrono::Utc::now().timestamp_millis();
        self.entries.push(CacheEntry {
            track: entry.track.clone(),
            file,
            bytes: len,
            saved_at: now,
            last_played_at: now,
        });
        self.save_logged();
        true
    }

    pub fn discard_write(&mut self, entry: &Arc<ActiveWrite>) {
        self.active.remove(&entry.track.id);
        entry.cancelled.store(true, Ordering::Relaxed);
        entry.close();
        let _ = fs::remove_file(&entry.temp_path);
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
        if let Some(active) = self.active.remove(&track.id) {
            active.cancelled.store(true, Ordering::Relaxed);
            active.close();
            let _ = fs::remove_file(&active.temp_path);
        }
        self.remove_heads(&track.id);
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
        self.remove_heads(track_id);
        if let Some(active) = self.active.remove(track_id) {
            active.cancelled.store(true, Ordering::Relaxed);
            active.close();
            let _ = fs::remove_file(&active.temp_path);
        }
    }

    pub fn clear(&mut self) {
        for entry in std::mem::take(&mut self.entries) {
            delete(&self.path_of(&entry));
        }
        self.head_cache.clear();
        for (_, active) in self.active.drain() {
            active.cancelled.store(true, Ordering::Relaxed);
            active.close();
            let _ = fs::remove_file(&active.temp_path);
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
            self.remove_heads(&entry.track.id);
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

    #[test]
    fn head_cache_keeps_256_kib_and_32_entries() {
        let root = super::super::test_data_dir().join("head-cache-test");
        let mut cache = AudioCache::open(root);
        let big = vec![1u8; 300 * 1024];
        cache.store_head_bytes("video000001", 140, &big, 1_000_000);
        let (head, total) = cache.head_bytes("video000001", 140).unwrap();
        assert_eq!(head.len(), 256 * 1024);
        assert_eq!(total, 1_000_000);
        assert!(cache.head_bytes("video000001", 251).is_none());
        for index in 0..33 {
            let id = format!("video{index:06}");
            cache.store_head_bytes(&id, 140, &[2u8; 16], 100);
        }
        assert!(cache.head_cache.len() <= 32);
        assert!(cache.head_bytes("video000032", 140).is_some());
        cache.clear();
        assert!(cache.head_bytes("video000032", 140).is_none());
    }

    #[test]
    fn head_cache_separates_audio_formats() {
        let root = super::super::test_data_dir().join("head-format-test");
        let mut cache = AudioCache::open(root);
        cache.store_head_bytes("video000001", 140, &[1u8; 16], 100);
        cache.store_head_bytes("video000001", 251, &[2u8; 16], 200);
        assert_eq!(cache.head_bytes("video000001", 140).unwrap().0, vec![1u8; 16]);
        assert_eq!(cache.head_bytes("video000001", 251).unwrap().0, vec![2u8; 16]);
        assert!(cache.head_bytes("video000001", 139).is_none());
        cache.remove("video000001");
        assert!(cache.head_bytes("video000001", 140).is_none());
        assert!(cache.head_bytes("video000001", 251).is_none());
    }

    #[test]
    fn progressive_write_finalizes_into_the_cache() {
        let root = super::super::test_data_dir().join("progressive-test");
        let _ = fs::remove_dir_all(&root);
        let mut cache = AudioCache::open(root.clone());
        let track = Track {
            id: "video123456".into(),
            ..Default::default()
        };
        let entry = cache.begin_write(track.clone(), 100).unwrap();
        let mut audio = vec![0u8; 100];
        audio[..4].copy_from_slice(b"OggS");
        cache.append_chunk(&track.id, 140, &entry, 0, &audio[..50]);
        cache.append_chunk(&track.id, 140, &entry, 50, &audio[50..]);
        cache.finalize_write(&entry, true);
        assert_eq!(cache.entries.len(), 1);
        assert_eq!(cache.entries[0].bytes, 100);
        let path = cache.path_of(&cache.entries[0]);
        assert_eq!(fs::read(&path).unwrap(), audio);
        assert_eq!(cache.head_bytes(&track.id, 140).unwrap().0, audio[..50]);
        let reopened = AudioCache::open(root.clone());
        assert_eq!(reopened.entries.len(), 1);
        assert_eq!(
            fs::read(reopened.path_of(&reopened.entries[0])).unwrap(),
            audio
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn an_incomplete_or_failed_progressive_write_is_discarded() {
        let root = super::super::test_data_dir().join("progressive-discard-test");
        let _ = fs::remove_dir_all(&root);
        let mut cache = AudioCache::open(root.clone());
        let track = Track {
            id: "video654321".into(),
            ..Default::default()
        };
        let entry = cache.begin_write(track.clone(), 100).unwrap();
        cache.append_chunk(&track.id, 140, &entry, 0, b"OggS");
        cache.finalize_write(&entry, true);
        assert!(cache.entries.is_empty());
        assert!(!root.join(format!("{}.part", file_key(&track.id))).exists());
        let entry = cache.begin_write(track.clone(), 100).unwrap();
        cache.append_chunk(&track.id, 140, &entry, 0, b"OggS");
        cache.finalize_write(&entry, false);
        assert!(cache.entries.is_empty());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn clearing_the_cache_discards_an_active_write() {
        let root = super::super::test_data_dir().join("progressive-clear-test");
        let _ = fs::remove_dir_all(&root);
        let mut cache = AudioCache::open(root.clone());
        let track = Track {
            id: "video111111".into(),
            ..Default::default()
        };
        let entry = cache.begin_write(track.clone(), 100).unwrap();
        cache.append_chunk(&track.id, 140, &entry, 0, b"OggS");
        cache.clear();
        cache.finalize_write(&entry, true);
        assert!(cache.entries.is_empty());
        assert!(!root.join(format!("{}.part", file_key(&track.id))).exists());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_progressive_writer_finalizes_and_calls_its_callback() {
        let root = super::super::test_data_dir().join("progressive-writer-test");
        let _ = fs::remove_dir_all(&root);
        let cache = Arc::new(Mutex::new(AudioCache::open(root.clone())));
        let track = Track {
            id: "video333333".into(),
            ..Default::default()
        };
        let entry = cache.lock().begin_write(track.clone(), 100).unwrap();
        let generation = Arc::new(Mutex::new(0));
        let finished = Arc::new(Mutex::new(false));
        let finished_clone = finished.clone();
        let writer = ProgressiveWriter::new(
            cache.clone(),
            entry,
            140,
            DEFAULT_LIMIT_BYTES,
            generation,
            0,
            move || *finished_clone.lock() = true,
        );
        let mut audio = vec![0u8; 100];
        audio[..4].copy_from_slice(b"OggS");
        writer.write(0, &audio);
        writer.finish(true);
        assert!(*finished.lock());
        assert_eq!(cache.lock().entries.len(), 1);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn dropping_a_progressive_writer_discards_the_partial_file() {
        let root = super::super::test_data_dir().join("progressive-drop-test");
        let _ = fs::remove_dir_all(&root);
        let cache = Arc::new(Mutex::new(AudioCache::open(root.clone())));
        let track = Track {
            id: "video444444".into(),
            ..Default::default()
        };
        let entry = cache.lock().begin_write(track.clone(), 100).unwrap();
        let writer = ProgressiveWriter::new(
            cache.clone(),
            entry,
            140,
            DEFAULT_LIMIT_BYTES,
            Arc::new(Mutex::new(0)),
            0,
            || {},
        );
        writer.write(0, b"OggS");
        drop(writer);
        assert!(cache.lock().entries.is_empty());
        assert!(!root.join(format!("{}.part", file_key(&track.id))).exists());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_cleared_generation_discards_the_progressive_write() {
        let root = super::super::test_data_dir().join("progressive-generation-test");
        let _ = fs::remove_dir_all(&root);
        let cache = Arc::new(Mutex::new(AudioCache::open(root.clone())));
        let track = Track {
            id: "video555555".into(),
            ..Default::default()
        };
        let entry = cache.lock().begin_write(track.clone(), 100).unwrap();
        let generation = Arc::new(Mutex::new(0));
        let writer = ProgressiveWriter::new(
            cache.clone(),
            entry,
            140,
            DEFAULT_LIMIT_BYTES,
            generation.clone(),
            0,
            || {},
        );
        *generation.lock() = 1;
        writer.write(0, b"OggS");
        writer.finish(true);
        assert!(cache.lock().entries.is_empty());
        let _ = fs::remove_dir_all(root);
    }
}
