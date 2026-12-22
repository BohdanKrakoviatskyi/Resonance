//! Port of `electron/saved-tracks/*`: downloaded songs with their covers and lyrics. All calls
//! except `download_audio` block.

use std::{
    fs,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use super::{
    audio_cache::audio_extension,
    local::{file_cover, file_key, write_atomic},
};
use crate::{
    innertube,
    models::{Lyrics, Track},
};

const FOLDERS: [&str; 3] = ["audio", "covers", "lyrics"];

/// The whole audio of a video.
pub async fn download_audio(video_id: &str) -> innertube::Result<Vec<u8>> {
    let fetch = async |stream: &innertube::audio::AudioStream| {
        innertube::audio::download_all(&stream.url, stream.content_length, |_, _| {}).await
    };
    let stream = innertube::audio::resolve(video_id).await?;
    let audio = match fetch(&stream).await {
        Err(error) if innertube::audio::is_refusal(&error) => {
            let stream = innertube::audio::replace(video_id, &stream).await?;
            fetch(&stream).await?
        }
        result => result?,
    };
    if audio_extension(&audio).is_none() {
        return Err(innertube::Error::Parse(
            "not a standalone audio file".into(),
        ));
    }
    Ok(audio.to_vec())
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SavedLyricsState {
    Found,
    Missing,
}

/// One downloaded song.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SavedTrackRecord {
    pub track: Track,
    pub audio_file: String,
    pub cover_file: Option<String>,
    pub byte_size: u64,
    /// Unix milliseconds.
    pub saved_at: i64,
    pub lyrics: Option<SavedLyricsState>,
}

/// The downloads directory and its index.
pub struct SavedLibrary {
    root: PathBuf,
    pub records: Vec<SavedTrackRecord>,
}

fn delete(path: &Path) {
    if let Err(error) = fs::remove_file(path)
        && error.kind() != std::io::ErrorKind::NotFound
    {
        log::warn!("downloads: {error}");
    }
}

impl SavedLibrary {
    pub fn open(root: PathBuf) -> Self {
        let values: Vec<serde_json::Value> = fs::read(root.join("library.json"))
            .ok()
            .and_then(|raw| serde_json::from_slice(&raw).ok())
            .unwrap_or_default();
        let records = values
            .into_iter()
            .filter_map(|value| serde_json::from_value::<SavedTrackRecord>(value).ok())
            .filter(|record| root.join("audio").join(&record.audio_file).is_file())
            .collect();
        Self { root, records }
    }

    pub fn audio_path(&self, record: &SavedTrackRecord) -> PathBuf {
        self.root.join("audio").join(&record.audio_file)
    }

    /// The song as it plays offline: with the downloaded cover.
    pub fn track_of(&self, record: &SavedTrackRecord) -> Track {
        let mut track = record.track.clone();
        if let Some(file) = &record.cover_file {
            track.cover = Some(file_cover(&self.root.join("covers").join(file)));
        }
        track
    }

    fn lyrics_path(&self, track_id: &str) -> PathBuf {
        self.root
            .join("lyrics")
            .join(format!("{}.json", file_key(track_id)))
    }

    fn save(&self) -> std::io::Result<()> {
        fs::create_dir_all(&self.root)?;
        write_atomic(
            &self.root.join("library.json"),
            &serde_json::to_vec(&self.records)?,
        )
    }

    /// `cover` is the image bytes; their format is sniffed.
    pub fn save_track(
        &mut self,
        track: Track,
        audio: &[u8],
        cover: Option<&[u8]>,
    ) -> std::io::Result<()> {
        let extension =
            audio_extension(audio).ok_or_else(|| std::io::Error::other("not an audio file"))?;
        let key = file_key(&track.id);
        fs::create_dir_all(self.root.join("audio"))?;
        let audio_file = format!("{key}.{extension}");
        write_atomic(&self.root.join("audio").join(&audio_file), audio)?;
        let cover_file = match cover.and_then(|data| Some((data, image::guess_format(data).ok()?)))
        {
            Some((data, format)) => {
                fs::create_dir_all(self.root.join("covers"))?;
                let file = format!(
                    "{key}.{}",
                    format.extensions_str().first().unwrap_or(&"jpg")
                );
                write_atomic(&self.root.join("covers").join(&file), data)?;
                Some(file)
            }
            None => None,
        };
        self.records.retain(|record| record.track.id != track.id);
        self.records.push(SavedTrackRecord {
            track,
            audio_file,
            cover_file,
            byte_size: audio.len() as u64,
            saved_at: chrono::Utc::now().timestamp_millis(),
            lyrics: None,
        });
        self.save()
    }

    /// `None` records that the song has no lyrics.
    pub fn set_lyrics(&mut self, track_id: &str, lyrics: Option<&Lyrics>) -> std::io::Result<()> {
        let path = self.lyrics_path(track_id);
        let Some(record) = self.records.iter_mut().find(|r| r.track.id == track_id) else {
            return Ok(());
        };
        match lyrics {
            Some(lyrics) => {
                fs::create_dir_all(self.root.join("lyrics"))?;
                write_atomic(&path, &serde_json::to_vec(lyrics)?)?;
                record.lyrics = Some(SavedLyricsState::Found);
            }
            None => {
                delete(&path);
                record.lyrics = Some(SavedLyricsState::Missing);
            }
        }
        self.save()
    }

    pub fn read_lyrics(&self, track_id: &str) -> Option<Lyrics> {
        serde_json::from_slice(&fs::read(self.lyrics_path(track_id)).ok()?).ok()
    }

    pub fn remove(&mut self, track_ids: &[String]) {
        let (gone, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.records)
            .into_iter()
            .partition(|record| track_ids.contains(&record.track.id));
        self.records = kept;
        for record in &gone {
            delete(&self.audio_path(record));
            if let Some(cover) = &record.cover_file {
                delete(&self.root.join("covers").join(cover));
            }
            delete(&self.lyrics_path(&record.track.id));
        }
        if let Err(error) = self.save() {
            log::error!("downloads index: {error}");
        }
    }

    pub fn remove_all(&mut self) {
        self.records.clear();
        for folder in FOLDERS {
            if let Err(error) = fs::remove_dir_all(self.root.join(folder))
                && error.kind() != std::io::ErrorKind::NotFound
            {
                log::warn!("downloads: {error}");
            }
        }
        if let Err(error) = self.save() {
            log::error!("downloads index: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_reads_and_removes_a_download() {
        let root = super::super::test_data_dir().join("saved-test");
        let mut library = SavedLibrary::open(root.clone());
        let track = Track {
            id: "abc".into(),
            ..Default::default()
        };
        library.save_track(track, b"OggS....", None).unwrap();
        library.set_lyrics("abc", Some(&Lyrics::default())).unwrap();
        let reopened = SavedLibrary::open(root.clone());
        assert_eq!(reopened.records[0].lyrics, Some(SavedLyricsState::Found));
        assert!(reopened.read_lyrics("abc").is_some());
        library.remove(&["abc".into()]);
        assert!(SavedLibrary::open(root).records.is_empty());
        assert!(library.read_lyrics("abc").is_none());
    }
}
