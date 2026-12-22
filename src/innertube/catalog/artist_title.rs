//! "Artist - Title" uploads (`shared/media/matching/artistTitle.ts`).

use std::sync::LazyLock;

use regex::Regex;

use super::junk::strip_junk;
use crate::innertube::mappers::pattern;

static DELIMITER: LazyLock<Option<Regex>> = LazyLock::new(|| pattern(r"\s*[-–—:|~]\s*"));
static NOT_NUMBER: LazyLock<Option<Regex>> = LazyLock::new(|| pattern(r"[^\p{N}\s]"));

#[derive(Debug, Default, PartialEq)]
pub struct ParsedArtistTitle {
    pub artist: Option<String>,
    pub title: String,
}

pub fn split_title(value: &str) -> Vec<&str> {
    DELIMITER
        .as_ref()
        .map_or_else(|| vec![value], |delimiter| delimiter.split(value).collect())
}

fn length(text: &str) -> usize {
    text.trim().chars().count()
}

pub fn parse_artist_and_title(raw_title: &str) -> ParsedArtistTitle {
    let cleaned = strip_junk(raw_title);
    let parts = split_title(&cleaned);
    if parts.len() >= 3 && length(parts[1]) >= 2 && length(parts[2]) >= 1 {
        return ParsedArtistTitle {
            artist: Some(parts[1].trim().to_owned()),
            title: parts[2..].join(" - ").trim().to_owned(),
        };
    }
    if parts.len() == 2
        && length(parts[0]) >= 2
        && length(parts[1]) >= 1
        && NOT_NUMBER.as_ref().is_some_and(|p| p.is_match(parts[0]))
    {
        return ParsedArtistTitle {
            artist: Some(parts[0].trim().to_owned()),
            title: parts[1].trim().to_owned(),
        };
    }
    ParsedArtistTitle {
        artist: None,
        title: cleaned,
    }
}
