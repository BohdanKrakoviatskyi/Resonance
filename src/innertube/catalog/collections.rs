//! Albums, playlists and their further pages (`collections.ts`).

use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Value, json};

use super::{
    continuation::{extract_continuation_token, fetch_continuation},
    transport::{Live, Transport},
};
use crate::{
    innertube::{
        Error, Result,
        json::{find_all, find_object, items, object, str_of},
        mappers::{
            collection::{
                map_album_details, map_browse_tracks, map_browse_tracks_occurrences,
                map_playlist_details_with,
            },
            pattern,
        },
        profiles::WEB_REMIX,
    },
    models::{CollectionDetails, Track},
};

const ALBUM_PLAYLIST_PREFIX: &str = "OLAK5uy_";

static ALBUM_BROWSE_ID: LazyLock<Option<Regex>> =
    LazyLock::new(|| pattern(r"MPREb_[A-Za-z0-9_-]+"));

/// True for an album's `OLAK5uy_` playlist id.
pub fn is_album_playlist_id(id: &str) -> bool {
    id.starts_with(ALBUM_PLAYLIST_PREFIX)
}

async fn browse(transport: &impl Transport, browse_id: &str) -> Result<Value> {
    transport
        .post("browse", json!({ "browseId": browse_id }))
        .await
}

async fn album_browse_id(transport: &impl Transport, album_id: &str) -> Result<String> {
    if !is_album_playlist_id(album_id) {
        return Ok(album_id.to_owned());
    }
    let body = browse(transport, &format!("VL{album_id}")).await?;
    let text = body.to_string();
    ALBUM_BROWSE_ID
        .as_ref()
        .and_then(|pattern| pattern.find(&text))
        .map(|found| found.as_str().to_owned())
        .ok_or(Error::NotFound)
}

pub async fn album_with(transport: &impl Transport, album_id: &str) -> Result<CollectionDetails> {
    let browse_id = album_browse_id(transport, album_id).await?;
    let body = browse(transport, &browse_id).await?;
    map_album_details(&browse_id, &body).ok_or(Error::NotFound)
}

/// An album by its `MPREb_…` browse id or its `OLAK5uy_…` playlist id.
pub async fn album(album_id: &str) -> Result<CollectionDetails> {
    album_with(&Live, album_id).await
}

/// The token after a track list's rows: a trailing item, or the shelf's `continuations`.
fn shelf_token(shelf: &Value, rows: &[Value]) -> Option<String> {
    let trailing = rows
        .iter()
        .rev()
        .find_map(|row| object(row, "continuationItemRenderer"))
        .and_then(|item| find_object(item, "continuationCommand"))
        .and_then(|command| str_of(command, "token"));
    let listed = || {
        items(shelf, "continuations")
            .iter()
            .find_map(|entry| str_of(object(entry, "nextContinuationData")?, "continuation"))
    };
    trailing.or_else(listed).map(str::to_owned)
}

/// Where the track list of a playlist page goes on. The section list's own continuation
/// (suggestions) is not part of the playlist.
fn playlist_token(body: &Value) -> Option<String> {
    let mut has_shelf = false;
    for key in ["musicPlaylistShelfRenderer", "musicShelfRenderer"] {
        for shelf in find_all(body, key) {
            has_shelf = true;
            if let Some(token) = shelf_token(shelf, items(shelf, "contents")) {
                return Some(token);
            }
        }
    }
    if has_shelf {
        return None;
    }
    extract_continuation_token(body)
}

async fn playlist_page(
    transport: &impl Transport,
    playlist_id: &str,
    preserve_occurrences: bool,
) -> Result<CollectionDetails> {
    let prefixed = ["VL", "MPRE", "UC", "FE"]
        .iter()
        .any(|prefix| playlist_id.starts_with(prefix));
    let browse_id = if prefixed {
        playlist_id.to_owned()
    } else {
        format!("VL{playlist_id}")
    };
    let body = browse(transport, &browse_id).await?;
    let mut playlist = map_playlist_details_with(playlist_id, &body, preserve_occurrences)
        .ok_or(Error::NotFound)?;
    playlist.continuation = playlist_token(&body);
    Ok(playlist)
}

pub async fn playlist_with(
    transport: &impl Transport,
    playlist_id: &str,
) -> Result<CollectionDetails> {
    playlist_page(transport, playlist_id, false).await
}

pub async fn playlist_with_occurrences(
    transport: &impl Transport,
    playlist_id: &str,
) -> Result<CollectionDetails> {
    playlist_page(transport, playlist_id, true).await
}

/// A public playlist page: its first tracks and the token of the rest.
pub async fn playlist(playlist_id: &str) -> Result<CollectionDetails> {
    playlist_with(&Live, playlist_id).await
}

/// A browse id that lists tracks without a playlist header, such as FEmusic_liked_videos.
pub async fn browse_tracks_with(
    transport: &impl Transport,
    browse_id: &str,
) -> Result<(Vec<Track>, Option<String>)> {
    let body = browse(transport, browse_id).await?;
    Ok((map_browse_tracks(&body, &[], false), playlist_token(&body)))
}

pub async fn browse_tracks(browse_id: &str) -> Result<(Vec<Track>, Option<String>)> {
    browse_tracks_with(&Live, browse_id).await
}

/// The tracks and next token of a continuation answer, in either shape youtube uses.
fn continuation_page_with(
    body: &Value,
    preserve_occurrences: bool,
) -> Option<(Vec<Track>, Option<String>)> {
    // new: `onResponseReceivedActions[].appendContinuationItemsAction`
    let appended = items(body, "onResponseReceivedActions")
        .iter()
        .find_map(|action| {
            object(action, "appendContinuationItemsAction")?.get("continuationItems")
        });
    // old: `continuationContents.<shelf>Continuation`
    let (shelf, rows) = match appended {
        Some(rows) => (rows, rows.as_array()?.as_slice()),
        None => {
            let contents = object(body, "continuationContents")?;
            let shelf = ["musicPlaylistShelfContinuation", "musicShelfContinuation"]
                .into_iter()
                .find_map(|key| object(contents, key))?;
            (shelf, items(shelf, "contents"))
        }
    };
    let tracks = rows
        .iter()
        .flat_map(|row| {
            if preserve_occurrences {
                map_browse_tracks_occurrences(row, &[], false)
            } else {
                map_browse_tracks(row, &[], false)
            }
        })
        .collect();
    Some((tracks, shelf_token(shelf, rows)))
}

async fn more_tracks_page(
    transport: &impl Transport,
    continuation: &str,
    preserve_occurrences: bool,
) -> Result<(Vec<Track>, Option<String>)> {
    let body = fetch_continuation(transport, continuation).await?;
    let page = match continuation_page_with(&body, preserve_occurrences) {
        Some(page) => Some(page),
        // an old style token is only understood in the url
        None => {
            let query = format!("&ctoken={continuation}&continuation={continuation}");
            let body = json!({ "continuation": continuation });
            continuation_page_with(
                &transport.send(&WEB_REMIX, "browse", body, &query).await?,
                preserve_occurrences,
            )
        }
    };
    let (tracks, next) =
        page.ok_or_else(|| Error::Parse("no tracks in the continuation".into()))?;
    let next = next.filter(|next| next != continuation && !tracks.is_empty());
    Ok((tracks, next))
}

pub async fn more_tracks_with(
    transport: &impl Transport,
    continuation: &str,
) -> Result<(Vec<Track>, Option<String>)> {
    more_tracks_page(transport, continuation, false).await
}

pub async fn more_tracks_with_occurrences(
    transport: &impl Transport,
    continuation: &str,
) -> Result<(Vec<Track>, Option<String>)> {
    more_tracks_page(transport, continuation, true).await
}

/// The next page of a collection's tracks and the token after it.
pub async fn more_tracks(continuation: &str) -> Result<(Vec<Track>, Option<String>)> {
    more_tracks_with(&Live, continuation).await
}
