//! SoundCloud: search, related tracks, playlists, likes and audio, with or without an account.
//! Port of `backend/{soundcloud,public,stream}.rs` of the Tauri app.
//!
//! Everything runs inside [`crate::runtime::io`].

pub mod account;
mod client;
mod library;
pub mod media;
pub mod session;
#[cfg(test)]
mod tests;

use serde_json::Value;

pub(crate) use client::read_limited;
pub use library::{is_link, resolve};
pub use media::{Stream, resolve_stream};

use crate::{
    innertube::{Result, json},
    models::{Cover, Track, TrackArtist},
};

/// Marks a SoundCloud id among track ids.
pub const ID_PREFIX: &str = "sc:";

const SEARCH_LIMIT: &str = "30";
const RELATED_LIMIT: &str = "20";

/// The numeric SoundCloud id of a track id.
pub fn native_id(track_id: &str) -> Option<u64> {
    track_id.strip_prefix(ID_PREFIX)?.parse().ok()
}

fn number(value: &Value, key: &str) -> u64 {
    value.get(key).and_then(Value::as_u64).unwrap_or(0)
}

/// The 500px variant of an artwork or avatar.
fn artwork(url: &str) -> String {
    url.replacen("-large.", "-t500x500.", 1)
        .replacen("/large/", "/t500x500/", 1)
}

/// A track object of api-v2; `None` for the id-only stubs of long playlists.
fn parse_track(value: &Value) -> Option<Track> {
    let id = number(value, "id");
    let title = json::trimmed(value, "title")?;
    if id == 0 {
        return None;
    }
    // the uploader is often a re-upload account, the publisher data names the performer
    let artist = json::text(value, "/publisher_metadata/artist")
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .or_else(|| json::trimmed(value, "metadata_artist"))
        .or_else(|| json::text(value, "/user/username"))
        .unwrap_or("SoundCloud");
    let cover = json::trimmed(value, "artwork_url")
        .or_else(|| json::text(value, "/user/avatar_url"))
        .map(artwork);
    // `duration` is that of the 30 s preview when only a preview may be played
    let duration = match number(value, "full_duration") {
        0 => number(value, "duration"),
        full => full,
    };
    Some(Track {
        id: format!("{ID_PREFIX}{id}"),
        title: title.to_owned(),
        artists: vec![TrackArtist {
            id: None,
            name: artist.to_owned(),
        }],
        duration_ms: duration,
        cover: cover.map(|url| Cover {
            url,
            ..Cover::default()
        }),
        explicit: value
            .pointer("/publisher_metadata/explicit")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        unavailable: json::str_of(value, "policy") == Some("BLOCK"),
        plays: Some(number(value, "playback_count")).filter(|plays| *plays > 0),
        permalink: json::trimmed(value, "permalink_url").map(str::to_owned),
        ..Track::default()
    })
}

fn playable(answer: &Value) -> Vec<Track> {
    json::items(answer, "collection")
        .iter()
        .filter_map(parse_track)
        .filter(|track| !track.unavailable)
        .collect()
}

/// Tracks matching `query`.
pub async fn search(query: &str) -> Result<Vec<Track>> {
    let query = query.trim();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let answer = client::get("/search/tracks", &[("q", query), ("limit", SEARCH_LIMIT)]).await?;
    Ok(playable(&answer))
}

/// Tracks similar to a SoundCloud track.
pub async fn related(id: u64) -> Result<Vec<Track>> {
    let path = format!("/tracks/{id}/related");
    let answer = client::get(&path, &[("limit", RELATED_LIMIT)]).await?;
    Ok(playable(&answer))
}
