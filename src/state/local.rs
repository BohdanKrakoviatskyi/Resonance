//! Port of `electron/local-tracks/*`: audio files of this device. They stay where they are;
//! the index and the embedded covers live in the data directory. All calls block.

use std::{
    collections::HashSet,
    fs::{self, File},
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use symphonia::core::{
    formats::FormatOptions,
    io::MediaSourceStream,
    meta::{MetadataOptions, MetadataRevision, StandardTagKey},
    probe::Hint,
};

use crate::models::{AlbumRef, Cover, Track, TrackArtist};

pub const LOCAL_AUDIO_EXTENSIONS: [&str; 8] =
    ["mp3", "flac", "m4a", "aac", "ogg", "opus", "wav", "webm"];
const MAX_FOLDER_DEPTH: usize = 12;

/// A stable 20 hex digit name for a path or an id (FNV-1a).
pub fn file_key(value: &str) -> String {
    let hash = value
        .bytes()
        .fold(0x6c62272e07bb014262b821756295c58d_u128, |hash, byte| {
            (hash ^ u128::from(byte)).wrapping_mul(0x0000000001000000000000000000013b)
        });
    format!("{hash:032x}")[..20].to_owned()
}

/// Writes next to the target and renames, so a crash leaves the old file.
pub fn write_atomic(target: &Path, data: &[u8]) -> std::io::Result<()> {
    let mut temporary = target.as_os_str().to_owned();
    temporary.push(".tmp");
    fs::write(&temporary, data)?;
    fs::rename(&temporary, target)
}

/// A `file://` cover for a picture on disk.
pub fn file_cover(path: &Path) -> Cover {
    Cover {
        url: format!("file://{}", path.display()),
        width: None,
        height: None,
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LocalRecord {
    /// `local:<hash of the path>`.
    pub id: String,
    pub path: PathBuf,
    pub title: String,
    pub artists: Vec<String>,
    pub album: Option<String>,
    pub duration_ms: u64,
    pub cover_file: Option<PathBuf>,
    pub byte_size: u64,
    /// Unix milliseconds.
    pub added_at: i64,
}

impl LocalRecord {
    pub fn to_track(&self) -> Track {
        Track {
            id: self.id.clone(),
            title: self.title.clone(),
            artists: self
                .artists
                .iter()
                .map(|name| TrackArtist {
                    id: None,
                    name: name.clone(),
                })
                .collect(),
            duration_ms: self.duration_ms,
            album: self.album.as_ref().map(|title| AlbumRef {
                id: String::new(),
                title: title.clone(),
            }),
            cover: self.cover_file.as_deref().map(file_cover),
            added_at: chrono::DateTime::from_timestamp_millis(self.added_at)
                .map(|date| date.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)),
            ..Default::default()
        }
    }
}

/// What an import did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LocalImportResult {
    pub added: Vec<LocalRecord>,
    pub duplicates: usize,
    /// File names that could not be added.
    pub failed: Vec<String>,
}

fn extension(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default()
}

fn is_audio(path: &Path) -> bool {
    LOCAL_AUDIO_EXTENSIONS.contains(&extension(path).as_str())
}

fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<_> = entries.flatten().map(|entry| entry.path()).collect();
    paths.sort();
    for path in paths {
        let hidden = path
            .file_name()
            .is_some_and(|name| name.to_string_lossy().starts_with('.'));
        if hidden || path.is_symlink() && path.is_dir() {
            continue;
        }
        if path.is_dir() {
            if depth < MAX_FOLDER_DEPTH {
                walk(&path, depth + 1, out);
            }
        } else if is_audio(&path) {
            out.push(path);
        }
    }
}

/// "01. Artist - Title.mp3" as `(title, artist)`.
fn names_from_file_name(path: &Path) -> (String, String) {
    let base = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().trim().to_owned())
        .unwrap_or_default();
    let digits = base.chars().take_while(char::is_ascii_digit).count();
    let is_separator = |c: char| c.is_whitespace() || matches!(c, '.' | '-' | '_');
    let rest = &base[digits..];
    let cleaned = if (1..=3).contains(&digits) && rest.starts_with(is_separator) {
        rest.trim_start_matches(is_separator).trim()
    } else {
        ""
    };
    let cleaned = if cleaned.is_empty() {
        base.as_str()
    } else {
        cleaned
    };
    match cleaned.split_once(" - ") {
        Some((artist, title)) if !artist.is_empty() => {
            (title.trim().to_owned(), artist.trim().to_owned())
        }
        _ => (cleaned.to_owned(), String::new()),
    }
}

#[derive(Default)]
struct Tags {
    title: Option<String>,
    artists: Vec<String>,
    album: Option<String>,
    duration_ms: u64,
    cover: Option<(Vec<u8>, &'static str)>,
}

impl Tags {
    fn take(&mut self, revision: &MetadataRevision) {
        for tag in revision.tags() {
            let value = tag.value.to_string().trim().to_owned();
            if value.is_empty() {
                continue;
            }
            match tag.std_key {
                Some(StandardTagKey::TrackTitle) => self.title = Some(value),
                Some(StandardTagKey::Artist) if !self.artists.contains(&value) => {
                    self.artists.push(value)
                }
                Some(StandardTagKey::Album) => self.album = Some(value),
                _ => {}
            }
        }
        if self.cover.is_none()
            && let Some(visual) = revision.visuals().first()
        {
            let extension = match visual.media_type.to_ascii_lowercase().as_str() {
                "image/jpeg" | "image/jpg" => Some("jpg"),
                "image/png" => Some("png"),
                "image/webp" => Some("webp"),
                "image/gif" => Some("gif"),
                _ => None,
            };
            self.cover = extension.map(|extension| (visual.data.to_vec(), extension));
        }
    }
}

/// Tags through symphonia; `None` for a file it cannot read.
fn read_tags(path: &Path) -> Option<Tags> {
    let file = File::open(path).ok()?;
    let stream = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    hint.with_extension(&extension(path));
    let mut probed = symphonia::default::get_probe()
        .format(
            &hint,
            stream,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .ok()?;
    let mut tags = Tags::default();
    if let Some(metadata) = probed.metadata.get()
        && let Some(revision) = metadata.current()
    {
        tags.take(revision);
    }
    if let Some(revision) = probed.format.metadata().current() {
        tags.take(revision);
    }
    if let Some(track) = probed.format.default_track() {
        let id = track.id;
        let time_base = track.codec_params.time_base;
        let frames = track.codec_params.n_frames.or_else(|| {
            let mut ticks = 0;
            while let Ok(packet) = probed.format.next_packet() {
                if packet.track_id() == id {
                    ticks += packet.dur;
                }
            }
            Some(ticks)
        });
        if let (Some(time_base), Some(frames)) = (time_base, frames) {
            let time = time_base.calc_time(frames);
            tags.duration_ms = time.seconds * 1000 + (time.frac * 1000.).round() as u64;
        }
    }
    Some(tags)
}

fn import_file(path: &Path, id: String, covers: &Path) -> std::io::Result<LocalRecord> {
    let meta = fs::metadata(path)?;
    if !meta.is_file() || !is_audio(path) {
        return Err(std::io::Error::other("unsupported file"));
    }
    let tags = read_tags(path).unwrap_or_default();
    let (title, artist) = names_from_file_name(path);
    let cover_file = match tags.cover {
        Some((data, extension)) => {
            fs::create_dir_all(covers)?;
            let file = covers.join(format!("{}.{extension}", id.trim_start_matches("local:")));
            fs::write(&file, data)?;
            Some(file)
        }
        None => None,
    };
    let artists = if tags.artists.is_empty() {
        Some(artist).filter(|a| !a.is_empty()).into_iter().collect()
    } else {
        tags.artists
    };
    Ok(LocalRecord {
        id,
        path: path.to_owned(),
        title: tags.title.unwrap_or(title),
        artists,
        album: tags.album,
        duration_ms: tags.duration_ms,
        cover_file,
        byte_size: meta.len(),
        added_at: chrono::Utc::now().timestamp_millis(),
    })
}

/// Reads files and folders; `known` holds the ids already in the library.
pub fn import(paths: &[PathBuf], mut known: HashSet<String>, root: &Path) -> LocalImportResult {
    let mut files = Vec::new();
    for path in paths {
        if path.is_dir() {
            walk(path, 0, &mut files);
        } else {
            files.push(path.clone());
        }
    }
    let covers = root.join("covers");
    let mut result = LocalImportResult::default();
    for file in files {
        let real = fs::canonicalize(&file).unwrap_or_else(|_| file.clone());
        let id = format!("local:{}", file_key(&real.to_string_lossy()));
        if known.contains(&id) {
            result.duplicates += 1;
            continue;
        }
        match import_file(&real, id.clone(), &covers) {
            Ok(record) => {
                known.insert(id);
                result.added.push(record);
            }
            Err(error) => {
                log::warn!("cannot import {}: {error}", file.display());
                let name = file.file_name().unwrap_or(file.as_os_str());
                result.failed.push(name.to_string_lossy().into_owned());
            }
        }
    }
    result
}

/// The index on disk; unreadable entries are dropped.
pub fn read_index(root: &Path) -> Vec<LocalRecord> {
    let path = root.join("library.json");
    let Ok(raw) = fs::read(&path) else {
        return Vec::new();
    };
    let values: Vec<serde_json::Value> = match serde_json::from_slice(&raw) {
        Ok(values) => values,
        Err(error) => {
            log::warn!("local library index is unreadable: {error}");
            crate::storage::quarantine(&path);
            Vec::new()
        }
    };
    values
        .into_iter()
        .filter_map(|value| serde_json::from_value(value).ok())
        .collect()
}

pub fn write_index(root: &Path, records: &[LocalRecord]) -> std::io::Result<()> {
    fs::create_dir_all(root)?;
    write_atomic(&root.join("library.json"), &serde_json::to_vec(records)?)
}

/// Deletes the covers of removed records; the audio files are the person's own.
pub fn delete_covers(records: &[LocalRecord]) {
    for cover in records
        .iter()
        .filter_map(|record| record.cover_file.as_ref())
    {
        if let Err(error) = fs::remove_file(cover) {
            log::warn!("local cover: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_names_and_ids() {
        assert_eq!(
            names_from_file_name(Path::new("/m/01. Band - Song.mp3")),
            ("Song".into(), "Band".into())
        );
        assert_eq!(names_from_file_name(Path::new("1999.flac")).0, "1999");
        assert_eq!(file_key("a").len(), 20);
        assert_ne!(file_key("a"), file_key("b"));
    }

    #[test]
    fn imports_a_folder_once_and_keeps_an_index() {
        let root = super::super::test_data_dir().join("local-test");
        let music = root.join("music/sub");
        fs::create_dir_all(&music).unwrap();
        fs::write(music.join("A - B.mp3"), b"not audio").unwrap();
        fs::write(music.join("notes.txt"), b"x").unwrap();
        let result = import(&[root.join("music")], HashSet::new(), &root);
        assert_eq!(result.added.len(), 1);
        assert_eq!(result.added[0].title, "B");
        assert!(result.added[0].id.starts_with("local:"));
        let known = result.added.iter().map(|r| r.id.clone()).collect();
        assert_eq!(import(&[root.join("music")], known, &root).duplicates, 1);
        write_index(&root, &result.added).unwrap();
        assert_eq!(read_index(&root), result.added);
    }
}
