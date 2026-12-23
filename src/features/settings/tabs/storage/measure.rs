//! What the data directory really holds. All calls block.

use std::{fs, path::Path, process::Command};

use crate::{state::lyrics_library, storage};

/// The sizes no store keeps count of.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DiskUsage {
    pub lyrics: u64,
    /// Downloaded audio with its covers and lyrics.
    pub downloads: u64,
    /// Free space of the disk, when the system tells it.
    pub free: Option<u64>,
}

fn dir_size(dir: &Path) -> u64 {
    let entries = fs::read_dir(dir).into_iter().flatten().flatten();
    entries
        .map(|entry| match entry.metadata() {
            Ok(meta) if meta.is_dir() => dir_size(&entry.path()),
            Ok(meta) => meta.len(),
            Err(_) => 0,
        })
        .sum()
}

/// The "Available" column of `df -Pk`.
fn parse_df(output: &str) -> Option<u64> {
    let line = output.lines().nth(1)?;
    let columns: Vec<&str> = line.split_whitespace().collect();
    // the mount point may hold spaces: count from the capacity column back
    let capacity = columns.iter().position(|column| column.ends_with('%'))?;
    let kilobytes: u64 = columns.get(capacity.checked_sub(1)?)?.parse().ok()?;
    Some(kilobytes * 1024)
}

fn free_space(dir: &Path) -> Option<u64> {
    if !cfg!(unix) {
        return None;
    }
    let output = Command::new("df").arg("-Pk").arg(dir).output().ok()?;
    parse_df(&String::from_utf8_lossy(&output.stdout))
}

pub fn measure() -> DiskUsage {
    let data = storage::data_dir();
    DiskUsage {
        lyrics: lyrics_library::usage().1,
        downloads: dir_size(&data.join("saved-tracks")),
        free: free_space(&data),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_df_and_folders() {
        let output = "Filesystem 1024-blocks Used Available Capacity Mounted on\n\
                      /dev/disk3s5 971350180 500000000 1000 99% /System/Volumes/Data\n";
        assert_eq!(parse_df(output), Some(1_024_000));
        assert_eq!(parse_df(""), None);
        let dir = std::env::temp_dir().join(format!("resonance-measure-{}", std::process::id()));
        fs::create_dir_all(dir.join("inner")).unwrap();
        fs::write(dir.join("a"), [0; 3]).unwrap();
        fs::write(dir.join("inner/b"), [0; 4]).unwrap();
        assert_eq!(dir_size(&dir), 7);
        fs::remove_dir_all(dir).unwrap();
    }
}
