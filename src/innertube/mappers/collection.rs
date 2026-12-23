//! Album and playlist pages (`collection.ts`).

use std::{collections::HashSet, sync::LazyLock};

use regex::Regex;
use serde_json::Value;

use super::{
    audio_variant::{audio_variant_of, is_premium_upsell_row, is_unplayable_row},
    pattern,
    text::{get_text, is_music_artist, run_page_type, runs, runs_to_artists, year_from_runs},
    thumbnail::cover_from_thumbnail,
    track::map_innertube_track,
};
use crate::{
    innertube::json::{find_object, str_of, walk_records},
    models::{AlbumRef, CollectionDetails, Cover, ReleaseType, Track, TrackArtist},
};

static TRACK_COUNT: LazyLock<Option<Regex>> =
    LazyLock::new(|| pattern(r"(?i)([0-9,]+)\s+(?:songs?|tracks?)(?-u:\b)"));
static NOISE: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        r"(?i)^(playlist|плейлист|album|альбом|ep|single|сингл|сборник|радио)$",
        r"^[0-9]{4}$",
        r"(?i)^[0-9]+\s*(tracks?|songs?|трек|треков|пісень|пісні)",
    ]
    .into_iter()
    .filter_map(pattern)
    .collect()
});

fn map_browse_tracks_with(
    body: &Value,
    fallback_artists: &[TrackArtist],
    mark_audio_variants: bool,
    preserve_occurrences: bool,
) -> Vec<Track> {
    let mut tracks = Vec::new();
    let mut seen = HashSet::new();
    walk_records(body, &mut |record| {
        if record.get("musicResponsiveListItemRenderer").is_none() {
            return false;
        }
        if let Some(mut track) = map_innertube_track(record, fallback_artists)
            && (preserve_occurrences || seen.insert(track.id.clone()))
        {
            if mark_audio_variants {
                track.audio_variant = audio_variant_of(record);
                track.unavailable = is_unplayable_row(record);
                track.premium_only = track.unavailable && is_premium_upsell_row(record);
            }
            tracks.push(track);
        }
        true
    });
    tracks
}

/// Every list row inside `body`, once per video. `mark_audio_variants` is for album pages.
pub fn map_browse_tracks(
    body: &Value,
    fallback_artists: &[TrackArtist],
    mark_audio_variants: bool,
) -> Vec<Track> {
    map_browse_tracks_with(body, fallback_artists, mark_audio_variants, false)
}

/// Every list row inside `body`, keeping repeated videos as separate entries.
pub fn map_browse_tracks_occurrences(
    body: &Value,
    fallback_artists: &[TrackArtist],
    mark_audio_variants: bool,
) -> Vec<Track> {
    map_browse_tracks_with(body, fallback_artists, mark_audio_variants, true)
}

/// The count in "12 songs • 45 minutes".
pub fn track_count_from(value: Option<&Value>) -> Option<u32> {
    let text = get_text(value)?;
    let captures = TRACK_COUNT.as_ref()?.captures(&text)?;
    captures.get(1)?.as_str().replace(',', "").parse().ok()
}

pub fn microformat_cover(body: &Value, is_artist: bool) -> Option<Cover> {
    cover_from_thumbnail(
        find_object(body, "microformatDataRenderer").and_then(|data| data.get("thumbnail")),
        is_artist,
    )
}

fn header(body: &Value) -> Option<&Value> {
    find_object(body, "musicResponsiveHeaderRenderer")
}

/// "Single • 2020" and "EP • 2020" headers; everything else is an album.
fn release_type(subtitle: Option<&Value>) -> ReleaseType {
    let first = runs(subtitle)
        .first()
        .and_then(|run| str_of(run, "text"))
        .map(|text| text.trim().to_lowercase());
    match first.as_deref() {
        Some("single") => ReleaseType::Single,
        Some("ep") => ReleaseType::Ep,
        _ => ReleaseType::Album,
    }
}

pub fn map_album_details(id: &str, body: &Value) -> Option<CollectionDetails> {
    let header = header(body)?;
    let title = get_text(header.get("title"))?;
    let artists = runs_to_artists(&runs(header.get("straplineTextOne")), is_music_artist);
    if artists.is_empty() {
        return None;
    }
    let cover = cover_from_thumbnail(header.get("thumbnail"), false);
    let mut tracks = map_browse_tracks(body, &artists, true);
    for track in &mut tracks {
        track.cover = cover.clone().or(track.cover.take());
        track.album.get_or_insert_with(|| AlbumRef {
            id: id.to_owned(),
            title: title.clone(),
        });
    }
    Some(CollectionDetails {
        id: id.to_owned(),
        year: year_from_runs(header.get("subtitle")),
        track_count: track_count_from(header.get("secondSubtitle")).filter(|count| *count > 0),
        release_type: release_type(header.get("subtitle")),
        title,
        artists,
        cover,
        tracks,
        ..CollectionDetails::default()
    })
}

fn is_noise(text: &str) -> bool {
    let trimmed = text.trim();
    matches!(trimmed, "" | "•" | "-" | "—") || NOISE.iter().any(|noise| noise.is_match(trimmed))
}

fn split_parts(value: Option<&Value>) -> Vec<String> {
    get_text(value)
        .unwrap_or_default()
        .split('•')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Author and description, which YouTube spreads over the header's lines.
fn playlist_metadata(header: &Value) -> (Option<String>, Option<String>) {
    let mut all = runs(header.get("straplineTextOne"));
    all.extend(runs(header.get("subtitle")));
    let channel = all.iter().find_map(|run| {
        matches!(
            run_page_type(run),
            Some("MUSIC_PAGE_TYPE_USER_CHANNEL" | "MUSIC_PAGE_TYPE_ARTIST")
        )
        .then(|| str_of(run, "text").map(str::trim))
        .flatten()
        .filter(|text| !text.is_empty())
    });
    let mut parts = split_parts(header.get("straplineTextOne"));
    parts.extend(split_parts(header.get("subtitle")));
    let author = channel
        .map(str::to_owned)
        .or_else(|| parts.iter().find(|part| !is_noise(part)).cloned());
    let remaining: Vec<&str> = parts
        .iter()
        .filter(|part| Some(*part) != author.as_ref() && !is_noise(part))
        .map(String::as_str)
        .collect();
    let description = get_text(header.get("description"))
        .or_else(|| (!remaining.is_empty()).then(|| remaining.join(", ")));
    (author, description)
}

pub fn map_playlist_details(id: &str, body: &Value) -> Option<CollectionDetails> {
    map_playlist_details_with(id, body, false)
}

pub fn map_playlist_details_with(
    id: &str,
    body: &Value,
    preserve_occurrences: bool,
) -> Option<CollectionDetails> {
    let header = header(body)?;
    let title = get_text(header.get("title"))?;
    let (author, description) = playlist_metadata(header);
    Some(CollectionDetails {
        id: id.to_owned(),
        title,
        author,
        description,
        year: year_from_runs(header.get("subtitle")),
        cover: cover_from_thumbnail(header.get("thumbnail"), false)
            .or_else(|| microformat_cover(body, false)),
        track_count: track_count_from(header.get("secondSubtitle")).filter(|count| *count > 0),
        tracks: map_browse_tracks_with(body, &[], false, preserve_occurrences),
        ..CollectionDetails::default()
    })
}
