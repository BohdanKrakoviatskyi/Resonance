//! The audio of a track: which transcoding is played and where its bytes are.

use m3u8_rs::{KeyMethod, Playlist};
use reqwest::{StatusCode, header};
use serde_json::Value;
use url::Url;

use super::client::{self, read_limited, refused};
use crate::innertube::{Error, Result, json};

const PLAYLIST_LIMIT: usize = 2 << 20;
const PIECE_LIMIT: usize = 64 << 20;
const FILE_LIMIT: usize = 512 << 20;

/// Bytes of an HLS stream: a whole file, or the inclusive `range` of one.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub url: String,
    pub range: Option<(u64, u64)>,
}

/// One HLS segment and when it plays, in seconds.
#[derive(Clone, Debug, PartialEq)]
pub struct Segment {
    pub piece: Piece,
    pub start: f64,
    pub duration: f64,
}

/// An HLS stream that is not encrypted.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Segments {
    /// The mp4 header, absent for mp3.
    pub init: Option<Piece>,
    pub list: Vec<Segment>,
}

impl Segments {
    pub fn duration(&self) -> f64 {
        self.list
            .last()
            .map_or(0.0, |last| last.start + last.duration)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Body {
    File { url: String, length: u64 },
    Hls(Segments),
}

/// A playable stream of a track.
#[derive(Clone, Debug, PartialEq)]
pub struct Stream {
    pub body: Body,
    /// Without parameters, e.g. `audio/mp4`.
    pub mime_type: String,
    /// 0 when SoundCloud does not say.
    pub bitrate: u64,
    /// Only the first 30 seconds may be played.
    pub preview: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Choice {
    pub url: String,
    pub hls: bool,
    pub preview: bool,
    pub mime_type: String,
    pub bitrate: u64,
}

fn is_media_host(host: &str) -> bool {
    host.ends_with(".sndcdn.com") || host.ends_with(".soundcloud.cloud")
}

pub(super) fn is_media_url(url: &Url) -> bool {
    url.scheme() == "https" && url.host_str().is_some_and(is_media_host)
}

/// `aac_160k` is 160 kbit/s.
fn bitrate(preset: &str) -> u64 {
    let kilobits = preset.split('_').find_map(|part| {
        let digits = part.strip_suffix('k').unwrap_or(part);
        digits.parse::<u64>().ok().filter(|rate| *rate >= 32)
    });
    kilobits.unwrap_or(0) * 1000
}

/// The transcodings that can be decoded here, the best first: AAC over HLS, other HLS, one
/// file, then previews. Encrypted streams need a DRM licence and there is no Opus decoder.
pub(super) fn choices(track: &Value) -> Vec<Choice> {
    let mut choices: Vec<Choice> = json::list(track, "/media/transcodings")
        .iter()
        .filter_map(|raw| {
            let url = json::trimmed(raw, "url")?.to_owned();
            let preset = json::str_of(raw, "preset").unwrap_or_default();
            let protocol = json::text(raw, "/format/protocol").unwrap_or_default();
            let mime = json::text(raw, "/format/mime_type").unwrap_or_default();
            let described = format!("{preset} {mime}").to_lowercase();
            if protocol.contains("encrypted") || described.contains("opus") {
                return None;
            }
            let hls = protocol.contains("hls");
            if !hls && protocol != "progressive" {
                return None;
            }
            Some(Choice {
                preview: raw.get("snipped").and_then(Value::as_bool) == Some(true)
                    || preset.contains("preview")
                    || url.contains("preview"),
                hls,
                mime_type: mime.split(';').next().unwrap_or_default().to_owned(),
                bitrate: bitrate(preset),
                url,
            })
        })
        .collect();
    choices.sort_by_key(|choice| {
        let aac = choice.hls && choice.mime_type.contains("mp4");
        (
            choice.preview,
            !aac,
            !choice.hls,
            std::cmp::Reverse(choice.bitrate),
        )
    });
    choices
}

/// Whether the track has streams that need a DRM licence.
pub(super) fn is_protected(track: &Value) -> bool {
    json::list(track, "/media/transcodings")
        .iter()
        .filter_map(|raw| json::text(raw, "/format/protocol"))
        .any(|protocol| protocol.contains("encrypted"))
}

async fn send(piece: &Piece) -> Result<reqwest::Response> {
    let url = Url::parse(&piece.url).map_err(|error| Error::Parse(error.to_string()))?;
    if !is_media_url(&url) {
        return Err(Error::Parse("audio outside of SoundCloud's servers".into()));
    }
    let mut request = client::http().get(url);
    if let Some((start, end)) = piece.range {
        request = request.header(header::RANGE, format!("bytes={start}-{end}"));
    }
    let response = request.send().await?;
    if !response.status().is_success() {
        return Err(refused(response.status()));
    }
    if !is_media_url(response.url()) {
        return Err(Error::Parse("audio outside of SoundCloud's servers".into()));
    }
    Ok(response)
}

/// Downloads a piece of an HLS stream.
pub async fn fetch(piece: Piece) -> Result<Vec<u8>> {
    let response = send(&piece).await?;
    let partial = response.status() == StatusCode::PARTIAL_CONTENT;
    let body = read_limited(response, PIECE_LIMIT).await?;
    match piece.range {
        // a server that ignores ranges answers the whole file
        Some((start, end)) if !partial => body
            .get(start as usize..=end as usize)
            .map(<[u8]>::to_vec)
            .ok_or_else(|| Error::Parse("a short audio segment".into())),
        _ => Ok(body),
    }
}

/// The size of a file, from the answer to a request of its first byte.
async fn file_length(url: &str) -> Result<u64> {
    let first = Piece {
        url: url.to_owned(),
        range: Some((0, 0)),
    };
    let response = send(&first).await?;
    if response.status() != StatusCode::PARTIAL_CONTENT {
        return Ok(response.content_length().unwrap_or(0));
    }
    Ok(response
        .headers()
        .get(header::CONTENT_RANGE)
        .and_then(|range| range.to_str().ok()?.rsplit_once('/')?.1.parse().ok())
        .unwrap_or(0))
}

fn joined(base: &Url, uri: &str) -> Result<String> {
    let url = base
        .join(uri)
        .map_err(|error| Error::Parse(error.to_string()))?;
    Ok(url.into())
}

/// The segments of a media playlist read from `base`.
pub(super) fn parse_segments(base: &Url, body: &[u8]) -> Result<Segments> {
    let bad = |what: &str| Error::Parse(format!("SoundCloud's HLS playlist {what}"));
    let Ok(Playlist::MediaPlaylist(playlist)) = m3u8_rs::parse_playlist_res(body) else {
        return Err(bad("is not readable"));
    };
    let mut segments = Segments::default();
    let mut start = 0.0;
    // where the previous range ended, for ranges without an offset
    let mut previous: Option<(String, u64)> = None;
    for raw in &playlist.segments {
        if raw
            .key
            .as_ref()
            .is_some_and(|key| key.method != KeyMethod::None)
        {
            return Err(bad("is encrypted"));
        }
        if let Some(map) = raw.map.as_ref().filter(|_| segments.init.is_none()) {
            segments.init = Some(Piece {
                url: joined(base, &map.uri)?,
                range: map.byte_range.as_ref().and_then(|range| {
                    let from = range.offset.unwrap_or(0);
                    Some((from, (from + range.length).checked_sub(1)?))
                }),
            });
        }
        let url = joined(base, &raw.uri)?;
        let range = raw.byte_range.as_ref().and_then(|range| {
            let from = range.offset.unwrap_or_else(|| {
                previous
                    .as_ref()
                    .filter(|(last, _)| *last == url)
                    .map_or(0, |(_, end)| *end)
            });
            Some((from, (from + range.length).checked_sub(1)?))
        });
        previous = range.map(|(_, end)| (url.clone(), end + 1));
        let duration = f64::from(raw.duration);
        segments.list.push(Segment {
            piece: Piece { url, range },
            start,
            duration,
        });
        start += duration;
    }
    if segments.list.is_empty() {
        return Err(bad("is empty"));
    }
    Ok(segments)
}

async fn open(choice: &Choice, authorization: Option<&str>) -> Result<Body> {
    let mut url = Url::parse(&choice.url).map_err(|error| Error::Parse(error.to_string()))?;
    if client::is_api(&url) {
        if let Some(authorization) = authorization {
            url = client::with_query(&url, "track_authorization", authorization);
        }
        let answer = client::get_url(&url, false).await?;
        let address = json::trimmed(&answer, "url").ok_or(Error::NotFound)?;
        url = Url::parse(address).map_err(|error| Error::Parse(error.to_string()))?;
    }
    if !choice.hls {
        let length = file_length(url.as_str()).await?;
        if length == 0 {
            return Err(Error::Parse("SoundCloud's file has no size".into()));
        }
        return Ok(Body::File {
            url: url.into(),
            length,
        });
    }
    let playlist = Piece {
        url: url.to_string(),
        range: None,
    };
    let body = read_limited(send(&playlist).await?, PLAYLIST_LIMIT).await?;
    Ok(Body::Hls(parse_segments(&url, &body)?))
}

/// The best stream of a track that opens.
pub async fn resolve_stream(id: u64) -> Result<Stream> {
    let track = client::get(&format!("/tracks/{id}"), &[]).await?;
    let authorization = json::trimmed(&track, "track_authorization");
    let mut failure = None;
    for choice in choices(&track) {
        match open(&choice, authorization).await {
            Ok(body) => {
                return Ok(Stream {
                    body,
                    mime_type: choice.mime_type,
                    bitrate: choice.bitrate,
                    preview: choice.preview,
                });
            }
            Err(error) => {
                log::warn!("soundcloud stream of {id}: {error}");
                failure = Some(error);
            }
        }
    }
    if failure.is_none() && is_protected(&track) {
        return Err(Error::Protected);
    }
    Err(failure.unwrap_or_else(|| {
        Error::Unplayable("SoundCloud offers no stream of this track that can be played".into())
    }))
}

/// The whole audio of a stream as one file.
pub async fn download(stream: Stream) -> Result<Vec<u8>> {
    match stream.body {
        Body::File { url, .. } => {
            let piece = Piece { url, range: None };
            read_limited(send(&piece).await?, FILE_LIMIT).await
        }
        Body::Hls(segments) => {
            let mut bytes = Vec::new();
            let pieces = segments.list.into_iter().map(|segment| segment.piece);
            for piece in segments.init.into_iter().chain(pieces) {
                bytes.extend(fetch(piece).await?);
            }
            Ok(bytes)
        }
    }
}
