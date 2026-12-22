//! Public YouTube playlists for import, url parsing and video names
//! (`src/shared/youtube/playlist`).

use std::{collections::HashSet, time::Duration};

use serde_json::{Value, json};
use url::Url;

use super::{
    Error, Result,
    catalog::{
        continuation::{extract_continuation_token, fetch_continuation},
        transport::{Live, Transport},
    },
    http,
    json::{find_all, find_object, items, record, str_of},
    mappers::{
        text::{get_text, runs},
        track::map_innertube_track,
    },
};
use crate::models::Track;

const MAX_CONTINUATION_PAGES: usize = 50;
const YOUTUBE_HOSTS: [&str; 4] = [
    "youtube.com",
    "music.youtube.com",
    "m.youtube.com",
    "youtu.be",
];
const DEFAULT_TITLE: &str = "Imported playlist";

pub const YOUTUBE_THUMBNAIL_HOST: &str = "i.ytimg.com";

/// A public playlist with every track.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct YoutubePlaylist {
    pub title: String,
    pub description: Option<String>,
    pub tracks: Vec<Track>,
}

/// What a single video is called.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct YoutubeVideoMeta {
    pub title: Option<String>,
    pub artist: Option<String>,
}

pub fn is_youtube_host(host: &str) -> bool {
    YOUTUBE_HOSTS.contains(&host)
}

fn query_value(url: &Url, key: &str) -> Option<String> {
    url.query_pairs()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value.into_owned())
}

/// The `VL…` browse id of a url with `list=`.
pub fn playlist_id_from_youtube(raw_url: &str) -> Option<String> {
    let url = Url::parse(raw_url).ok()?;
    let id = query_value(&url, "list").filter(|id| !id.is_empty())?;
    Some(if id.starts_with("VL") {
        id
    } else {
        format!("VL{id}")
    })
}

pub fn video_id_from_youtube(raw_url: &str) -> Option<String> {
    let url = Url::parse(raw_url).ok()?;
    let valid = |id: &str| id.encode_utf16().count() == 11;
    if url.host_str() == Some("youtu.be") {
        let id = url.path().get(1..)?.split('/').next()?;
        return valid(id).then(|| id.to_owned());
    }
    if let Some(id) = query_value(&url, "v").filter(|id| valid(id)) {
        return Some(id);
    }
    let paths: Vec<&str> = url.path().split('/').collect();
    let position = |name: &str| paths.iter().position(|part| *part == name);
    let index = position("v").or_else(|| position("embed"))? + 1;
    paths
        .get(index)
        .filter(|id| valid(id))
        .map(|id| (*id).to_owned())
}

pub fn youtube_thumbnail_url(video_id: &str) -> String {
    format!("https://{YOUTUBE_THUMBNAIL_HOST}/vi/{video_id}/hqdefault.jpg")
}

fn header(body: &Value) -> (String, Option<String>) {
    let responsive = find_object(body, "musicResponsiveHeaderRenderer");
    let editable = find_object(body, "musicEditablePlaylistDetailHeaderRenderer");
    let detail = find_object(body, "musicDetailHeaderRenderer")
        .or_else(|| find_object(editable?.get("header")?, "musicDetailHeaderRenderer"));
    let generic = find_object(body, "musicHeaderRenderer");
    let playlist = find_object(body, "playlistHeaderRenderer");
    let microformat = find_object(body, "microformatDataRenderer");
    let text = |record: Option<&Value>, key: &str| get_text(record?.get(key));
    let plain = |key: &str| str_of(microformat?, key).map(str::to_owned);

    let title = text(responsive, "title")
        .or_else(|| text(editable, "header"))
        .or_else(|| text(detail, "title"))
        .or_else(|| text(generic, "title"))
        .or_else(|| text(playlist, "title"))
        .or_else(|| plain("title"))
        .unwrap_or_else(|| DEFAULT_TITLE.to_owned());
    let description = text(responsive, "description")
        .or_else(|| text(detail, "description"))
        .or_else(|| plain("description"))
        .filter(|description| !description.is_empty());
    (title, description)
}

fn parse_tracks(body: &Value, seen: &mut HashSet<String>, tracks: &mut Vec<Track>) {
    for row in find_all(body, "musicResponsiveListItemRenderer") {
        if let Some(track) = map_innertube_track(row, &[])
            && seen.insert(track.id.clone())
        {
            tracks.push(track);
        }
    }
}

pub async fn fetch_youtube_playlist_with(
    transport: &impl Transport,
    playlist_id: &str,
) -> Result<YoutubePlaylist> {
    let body = transport
        .post("browse", json!({ "browseId": playlist_id }))
        .await?;
    let (title, description) = header(&body);
    let mut tracks = Vec::new();
    let mut seen = HashSet::new();
    parse_tracks(&body, &mut seen, &mut tracks);

    let mut token = extract_continuation_token(&body);
    for _ in 0..MAX_CONTINUATION_PAGES {
        let Some(current) = token else {
            break;
        };
        // a page that fails leaves the tracks so far
        let Ok(page) = fetch_continuation(transport, &current).await else {
            break;
        };
        let before = tracks.len();
        parse_tracks(&page, &mut seen, &mut tracks);
        token = extract_continuation_token(&page)
            .filter(|next| *next != current && tracks.len() > before);
    }
    Ok(YoutubePlaylist {
        title,
        description,
        tracks,
    })
}

/// A public playlist by its `VL…` browse id, following every continuation.
pub async fn fetch_youtube_playlist(playlist_id: &str) -> Result<YoutubePlaylist> {
    fetch_youtube_playlist_with(&Live, playlist_id).await
}

async fn oembed(video_id: &str) -> Result<YoutubeVideoMeta> {
    let mut url = Url::parse("https://www.youtube.com/oembed")
        .map_err(|error| Error::Parse(error.to_string()))?;
    url.query_pairs_mut()
        .append_pair(
            "url",
            &format!("https://www.youtube.com/watch?v={video_id}"),
        )
        .append_pair("format", "json");
    let response = http()
        .get(url)
        .timeout(Duration::from_secs(8))
        .send()
        .await?;
    if !response.status().is_success() {
        return Err(Error::http("oembed", response.status().as_u16()));
    }
    let data: Value = response.json().await?;
    let field = |key: &str| {
        str_of(&data, key)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
    };
    Ok(YoutubeVideoMeta {
        title: field("title"),
        artist: field("author_name"),
    })
}

fn watch_next(body: &Value) -> YoutubeVideoMeta {
    let item = record(
        body,
        &[
            "contents",
            "singleColumnMusicWatchNextResultsRenderer",
            "tabbedRenderer",
            "watchNextTabbedResultsRenderer",
        ],
    )
    .and_then(|watch| items(watch, "tabs").first())
    .and_then(|tab| {
        record(
            tab,
            &[
                "tabRenderer",
                "content",
                "musicQueueRenderer",
                "content",
                "playlistPanelRenderer",
            ],
        )
    })
    .and_then(|panel| items(panel, "contents").first())
    .and_then(|row| record(row, &["playlistPanelVideoRenderer"]));
    let first = |key: &str| {
        runs(item.and_then(|item| item.get(key)))
            .first()
            .and_then(|run| str_of(run, "text"))
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
    };
    YoutubeVideoMeta {
        title: first("title"),
        artist: first("longBylineText"),
    }
}

/// Title and artist of a video: the music queue's, else oembed's. Empty when both fail.
pub async fn fetch_youtube_video_meta(video_id: &str) -> YoutubeVideoMeta {
    let oembed = oembed(video_id).await.unwrap_or_default();
    let next = Live
        .post("next", json!({ "videoId": video_id }))
        .await
        .map(|body| watch_next(&body))
        .unwrap_or_default();
    YoutubeVideoMeta {
        title: next.title.or(oembed.title),
        artist: next.artist.or(oembed.artist),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_playlist_and_video_identifiers() {
        assert_eq!(
            playlist_id_from_youtube("https://music.youtube.com/playlist?list=PLabc").as_deref(),
            Some("VLPLabc")
        );
        assert_eq!(
            playlist_id_from_youtube("https://music.youtube.com/browse/VLPLabc?list=VLPLabc")
                .as_deref(),
            Some("VLPLabc")
        );
        assert_eq!(
            playlist_id_from_youtube("https://youtu.be/dQw4w9WgXcQ"),
            None
        );
        for url in [
            "https://youtu.be/dQw4w9WgXcQ",
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            "https://www.youtube.com/embed/dQw4w9WgXcQ",
        ] {
            assert_eq!(video_id_from_youtube(url).as_deref(), Some("dQw4w9WgXcQ"));
        }
        assert_eq!(video_id_from_youtube("https://www.youtube.com/"), None);
    }

    #[tokio::test]
    #[ignore = "network"]
    async fn live_import_and_video_meta() {
        crate::runtime::io(async {
            let playlist = fetch_youtube_playlist("VLPLMC9KNkIncKtPzgY-5rmhvj7fax8fdxoj")
                .await
                .unwrap();
            assert!(playlist.tracks.len() > 100, "{}", playlist.tracks.len());
            let meta = fetch_youtube_video_meta("dQw4w9WgXcQ").await;
            assert!(meta.title.is_some() && meta.artist.is_some(), "{meta:?}");
        })
        .await
        .unwrap();
    }
}
