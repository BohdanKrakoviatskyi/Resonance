//! Lyrics somebody picked, loaded from a file or had recognized for a track; they come before
//! everything the sources answer. These are blocking calls; run them off the UI thread.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use super::local::{file_key, write_atomic};
use crate::{models::Lyrics, storage};

/// Where a chosen text comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Origin {
    Search,
    File,
    Recognition,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChosenLyrics {
    pub origin: Origin,
    pub lyrics: Lyrics,
}

fn root() -> PathBuf {
    storage::data_dir().join("chosen-lyrics")
}

fn path(root: &Path, track_id: &str) -> PathBuf {
    root.join(format!("{}.json", file_key(track_id)))
}

pub fn read(track_id: &str) -> Option<ChosenLyrics> {
    serde_json::from_slice(&fs::read(path(&root(), track_id)).ok()?).ok()
}

pub fn exists(track_id: &str) -> bool {
    path(&root(), track_id).is_file()
}

pub fn store(track_id: &str, chosen: &ChosenLyrics) -> io::Result<()> {
    let root = root();
    fs::create_dir_all(&root)?;
    write_atomic(&path(&root, track_id), &serde_json::to_vec(chosen)?)
}

pub fn remove(track_id: &str) -> io::Result<()> {
    match fs::remove_file(path(&root(), track_id)) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_choice_is_kept_until_it_is_removed() {
        crate::state::test_data_dir();
        let chosen = ChosenLyrics {
            origin: Origin::File,
            lyrics: Lyrics::default(),
        };
        store("sc:chosen", &chosen).unwrap();
        assert_eq!(read("sc:chosen"), Some(chosen));
        remove("sc:chosen").unwrap();
        remove("sc:chosen").unwrap();
        assert!(!exists("sc:chosen"));
    }
}
