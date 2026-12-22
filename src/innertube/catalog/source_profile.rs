//! What is known about the recording looked for (`shared/media/matching/sourceProfile.ts`).

use super::{
    artist_title::{parse_artist_and_title, split_title},
    artists::artists_match,
    junk::{clean_base_title, strip_junk},
    version_tags::{Tags, version_tags},
};

#[derive(Debug, Default)]
pub struct SourceProfile {
    pub title: String,
    /// The artist the title itself names, else the first credit.
    pub title_artist: String,
    pub base_title: String,
    pub full_clean: String,
    pub version_tags: Tags,
    pub artists: Vec<String>,
    pub primary_artist: String,
    pub has_two_parts: bool,
    pub part0_clean: String,
    pub part1_clean: String,
    /// 0 when unknown.
    pub duration_ms: u64,
}

pub fn build_source_profile(title: &str, artists: Vec<String>, duration_ms: u64) -> SourceProfile {
    let parsed = parse_artist_and_title(title);
    let title_artist = parsed
        .artist
        .as_deref()
        .or(artists.first().map(String::as_str))
        .unwrap_or_default()
        .trim()
        .to_owned();
    let mut artists = artists;
    if !title_artist.is_empty()
        && !artists
            .iter()
            .any(|artist| artists_match(artist, &title_artist))
    {
        artists.push(title_artist.clone());
    }

    let stripped = strip_junk(title);
    let parts = split_title(&stripped);
    let has_two_parts =
        parts.len() == 2 && parts[0].trim().chars().count() >= 2 && !parts[1].trim().is_empty();
    let part = |index: usize| {
        if has_two_parts {
            clean_base_title(parts[index])
        } else {
            String::new()
        }
    };
    let base = if parsed.title.is_empty() {
        title
    } else {
        &parsed.title
    };

    SourceProfile {
        title: title.to_owned(),
        base_title: clean_base_title(base),
        full_clean: clean_base_title(title),
        version_tags: version_tags(title),
        primary_artist: artists.first().cloned().unwrap_or_default(),
        part0_clean: part(0),
        part1_clean: part(1),
        has_two_parts,
        title_artist,
        artists,
        duration_ms,
    }
}
