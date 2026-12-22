//! Uploads of a channel, for artists without a songs shelf (`channelUploads.ts`).

use std::{collections::HashSet, sync::LazyLock};

use regex::Regex;
use serde_json::{Value, json};

use super::transport::Transport;
use crate::{
    innertube::{
        Result,
        json::{find_object, object, record, trimmed, walk_records},
        mappers::{pattern, thumbnail::video_thumbnail_cover, track::parse_duration_ms},
        profiles::WEB,
    },
    models::{Track, TrackArtist},
};

const VIDEO_LOCKUP: &str = "LOCKUP_CONTENT_TYPE_VIDEO";

static CHANNEL_ID: LazyLock<Option<Regex>> = LazyLock::new(|| pattern(r"^UC[A-Za-z0-9_-]{22}$"));

fn is_channel_id(id: &str) -> bool {
    CHANNEL_ID
        .as_ref()
        .is_some_and(|pattern| pattern.is_match(id))
}

/// The channel an artist page subscribes to, else the artist id when it is one.
pub fn channel_id_of_artist(artist_id: &str, body: &Value) -> Option<String> {
    find_object(body, "subscribeButtonRenderer")
        .and_then(|button| trimmed(button, "channelId"))
        .filter(|linked| is_channel_id(linked))
        .or_else(|| Some(artist_id).filter(|id| is_channel_id(id)))
        .map(str::to_owned)
}

fn lockup_duration_ms(lockup: &Value) -> u64 {
    let mut duration = 0;
    if let Some(image) = lockup.get("contentImage") {
        walk_records(image, &mut |record| {
            let parsed = object(record, "thumbnailBadgeViewModel")
                .and_then(|badge| trimmed(badge, "text"))
                .and_then(parse_duration_ms);
            duration = parsed.unwrap_or(duration);
            parsed.is_some()
        });
    }
    duration
}

pub fn map_channel_uploads(body: &Value, artist: &TrackArtist) -> Vec<Track> {
    let mut tracks = Vec::new();
    let mut seen = HashSet::new();
    walk_records(body, &mut |entry| {
        let Some(lockup) = object(entry, "lockupViewModel") else {
            return false;
        };
        let id = trimmed(lockup, "contentId");
        let title = record(lockup, &["metadata", "lockupMetadataViewModel", "title"])
            .and_then(|title| trimmed(title, "content"));
        if trimmed(lockup, "contentType") == Some(VIDEO_LOCKUP)
            && let (Some(id), Some(title)) = (id, title)
            && seen.insert(id)
        {
            tracks.push(Track {
                id: id.to_owned(),
                title: title.to_owned(),
                artists: vec![artist.clone()],
                duration_ms: lockup_duration_ms(lockup),
                cover: Some(video_thumbnail_cover(id)),
                ..Track::default()
            });
        }
        true
    });
    tracks
}

/// The uploads playlist of a channel, read from youtube.com.
pub async fn fetch_channel_uploads(
    transport: &impl Transport,
    channel_id: &str,
    artist: &TrackArtist,
) -> Result<Vec<Track>> {
    let uploads = format!("VLUU{}", channel_id.get(2..).unwrap_or_default());
    let body = transport
        .send(&WEB, "browse", json!({ "browseId": uploads }), "")
        .await?;
    Ok(map_channel_uploads(&body, artist))
}
