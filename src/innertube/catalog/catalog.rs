//! Tracks, radio and artists (`catalog.ts`).

use std::collections::HashSet;

use futures::future::join_all;
use serde_json::{Value, json};

use super::{
    channel_uploads::{channel_id_of_artist, fetch_channel_uploads},
    search::search_catalog,
    transport::{Live, Transport},
};
use crate::{
    innertube::{
        Error, Result,
        mappers::{
            artist::{
                ArtistBrowse, artist_discography_browses, artist_top_songs_browse,
                map_artist_details, map_discography_albums, map_discography_singles,
            },
            collection::map_browse_tracks,
            queue::{
                get_queue_data_items, get_queue_items, get_track_item, map_radio_track,
                map_track_details,
            },
        },
    },
    models::{ArtistDetails, Release, SearchResult, SearchType, Track, TrackArtist},
};

const DEFAULT_RADIO_SIZE: usize = 25;
// `music/get_queue` takes more, 50 keeps one answer small
const TRACKS_BATCH: usize = 50;

pub async fn track_with(transport: &impl Transport, track_id: &str) -> Result<Track> {
    let next = transport.post("next", json!({ "videoId": track_id })).await;
    if let Some(track) = next
        .ok()
        .and_then(|body| map_track_details(get_track_item(&body, track_id)?))
    {
        return Ok(track);
    }
    search_catalog(transport, track_id, SearchType::Track)
        .await
        .unwrap_or_default()
        .into_iter()
        .find_map(|result| match result {
            SearchResult::Track(track) if track.id == track_id => Some(track),
            _ => None,
        })
        .ok_or(Error::NotFound)
}

/// A track page: the queue's own row, else a search for the id.
pub async fn track(track_id: &str) -> Result<Track> {
    track_with(&Live, track_id).await
}

pub async fn tracks_with(transport: &impl Transport, track_ids: &[String]) -> Result<Vec<Track>> {
    let mut seen = HashSet::new();
    let ids: Vec<&String> = track_ids.iter().filter(|id| seen.insert(*id)).collect();
    let batches = ids
        .chunks(TRACKS_BATCH)
        .map(|batch| transport.post("music/get_queue", json!({ "videoIds": batch })));
    Ok(join_all(batches)
        .await
        .into_iter()
        .filter_map(Result::ok)
        .flat_map(|body| {
            get_queue_data_items(&body)
                .into_iter()
                .filter_map(map_radio_track)
                .collect::<Vec<_>>()
        })
        .collect())
}

/// Many tracks by video id, 50 per request; ids YouTube does not answer for are left out.
pub async fn tracks(track_ids: Vec<String>) -> Result<Vec<Track>> {
    tracks_with(&Live, &track_ids).await
}

pub async fn radio_from(
    transport: &impl Transport,
    track_id: &str,
    limit: usize,
) -> Result<Vec<Track>> {
    let mut body = transport
        .post(
            "next",
            json!({
                "videoId": track_id,
                "playlistId": format!("RDAMVM{track_id}"),
                "isAudioOnly": true,
            }),
        )
        .await?;
    if get_queue_items(&body).is_empty() {
        body = transport
            .post("next", json!({ "videoId": track_id }))
            .await?;
    }
    let mut seen = HashSet::new();
    Ok(get_queue_items(&body)
        .iter()
        .filter_map(map_radio_track)
        .filter(|track| track.id != track_id && seen.insert(track.id.clone()))
        .take(limit)
        .collect())
}

/// The `RDAMVM` mix of a track, at most `limit` tracks.
pub async fn radio_with(track_id: &str, limit: usize) -> Result<Vec<Track>> {
    radio_from(&Live, track_id, limit).await
}

/// The mix of a track, 25 tracks.
pub async fn radio(track_id: &str) -> Result<Vec<Track>> {
    radio_with(track_id, DEFAULT_RADIO_SIZE).await
}

async fn browse(
    transport: &impl Transport,
    browse_id: &str,
    params: Option<&str>,
) -> Result<Value> {
    let mut body = json!({ "browseId": browse_id });
    if let Some(params) = params {
        body["params"] = params.into();
    }
    transport.post("browse", body).await
}

/// A further page of the artist; `None` when there is none or it fails.
async fn part(transport: &impl Transport, page: Option<&ArtistBrowse>) -> Option<Value> {
    let page = page?;
    browse(transport, &page.browse_id, page.params.as_deref())
        .await
        .ok()
}

fn keep_longer(releases: &mut Vec<Release>, full: Vec<Release>) {
    if !full.is_empty() {
        *releases = full;
    }
}

pub async fn artist_with(transport: &impl Transport, artist_id: &str) -> Result<ArtistDetails> {
    let body = browse(transport, artist_id, None).await?;
    let mut artist = map_artist_details(artist_id, &body).ok_or(Error::NotFound)?;
    let credit = TrackArtist {
        id: Some(artist.id.clone()),
        name: artist.name.clone(),
    };
    let songs = artist_top_songs_browse(&body);
    let pages = artist_discography_browses(&body);
    let (songs, albums, singles) = futures::join!(
        part(transport, songs.as_ref()),
        part(transport, pages.albums.as_ref()),
        part(transport, pages.singles.as_ref()),
    );
    // the carousels show only the first releases; a page that fails leaves them
    if let Some(page) = albums {
        keep_longer(&mut artist.albums, map_discography_albums(&page));
    }
    if let Some(page) = singles {
        keep_longer(&mut artist.singles, map_discography_singles(&page));
    }
    let all = songs.map_or_else(Vec::new, |page| {
        map_browse_tracks(&page, std::slice::from_ref(&credit), false)
    });
    if !all.is_empty() {
        artist.tracks = all;
    } else if artist.tracks.is_empty()
        && let Some(channel) = channel_id_of_artist(artist_id, &body)
    {
        artist.tracks = fetch_channel_uploads(transport, &channel, &credit)
            .await
            .unwrap_or_default();
    }
    Ok(artist)
}

/// An artist page with the full song list and discography.
pub async fn artist(artist_id: &str) -> Result<ArtistDetails> {
    artist_with(&Live, artist_id).await
}

/// The artist's picture alone (one request).
pub async fn artist_image(artist_id: &str) -> Result<Option<String>> {
    let body = browse(&Live, artist_id, None).await?;
    Ok(map_artist_details(artist_id, &body)
        .and_then(|artist| artist.cover)
        .map(|cover| cover.url))
}
