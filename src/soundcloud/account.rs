//! The signed-in account's likes and playlists: `tracks_mine` and `playlists_mine` of
//! `backend/soundcloud.rs`.

use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
};

use futures::{StreamExt as _, stream};
use parking_lot::Mutex;
use serde_json::Value;

use super::{ID_PREFIX, artwork, client, library, number, parse_track, session};
use crate::{
    innertube::{Error, Result, json},
    models::{CollectionDetails, Cover, Release, Track, TrackArtist},
};

const PLAYLIST_PREFIX: &str = "sc:playlist:";

/// The numeric id of a SoundCloud playlist's collection id.
pub fn native_playlist_id(id: &str) -> Option<u64> {
    id.strip_prefix(PLAYLIST_PREFIX)?.parse().ok()
}

fn user() -> Result<u64> {
    session::profile()
        .map(|profile| profile.id)
        .ok_or(Error::SoundCloudSignInRequired)
}

/// Every liked track, the newest first.
pub async fn liked() -> Result<Vec<Track>> {
    library::likes(user()?, true).await
}

fn cover(playlist: &Value) -> Option<Cover> {
    let own = json::trimmed(playlist, "artwork_url").map(artwork);
    let first = || {
        json::items(playlist, "tracks")
            .iter()
            .filter_map(parse_track)
            .find_map(|track| track.cover.map(|cover| cover.url))
    };
    own.or_else(first).map(|url| Cover {
        url,
        ..Cover::default()
    })
}

/// A playlist of `/playlists/liked_and_owned` (inside `playlist`) or `/playlists`.
pub(super) fn release(item: &Value) -> Option<Release> {
    let playlist = json::object(item, "playlist").unwrap_or(item);
    let id = number(playlist, "id");
    let title = json::trimmed(playlist, "title")?.to_owned();
    if id == 0 {
        return None;
    }
    Some(Release {
        id: format!("{PLAYLIST_PREFIX}{id}"),
        title,
        artists: json::text(playlist, "/user/username")
            .map(|name| TrackArtist {
                id: None,
                name: name.to_owned(),
            })
            .into_iter()
            .collect(),
        cover: cover(playlist),
        track_count: u32::try_from(number(playlist, "track_count")).ok(),
        ..Release::default()
    })
}

/// The account's own and liked playlists.
pub async fn playlists() -> Result<Vec<Release>> {
    let user = user()?;
    let mut answer =
        library::pages(&format!("/users/{user}/playlists/liked_and_owned"), true).await;
    if matches!(answer, Err(Error::NotFound | Error::Unplayable(_))) {
        answer = library::pages(&format!("/users/{user}/playlists"), true).await;
    }
    let mut seen = HashSet::new();
    Ok(answer?
        .iter()
        .flat_map(|page| json::items(page, "collection"))
        .filter_map(release)
        .filter(|release| seen.insert(release.id.clone()))
        .collect())
}

/// Covers found by [`find_covers`]; `None` for a playlist that has none.
static COVERS: LazyLock<Mutex<HashMap<String, Option<Cover>>>> = LazyLock::new(Default::default);
const COVERS_AT_ONCE: usize = 4;

/// Gives playlists without artwork the cover of one of their first tracks. A list of playlists
/// names no tracks, so each of these is asked for once a run.
pub async fn find_covers(playlists: &mut [Release]) {
    let missing: Vec<_> = playlists
        .iter()
        .filter(|playlist| playlist.cover.is_none() && playlist.track_count != Some(0))
        .filter(|playlist| !COVERS.lock().contains_key(&playlist.id))
        .filter_map(|playlist| Some((playlist.id.clone(), native_playlist_id(&playlist.id)?)))
        .collect();
    stream::iter(missing)
        .for_each_concurrent(COVERS_AT_ONCE, |(id, native)| async move {
            match client::get(&format!("/playlists/{native}"), &[]).await {
                Ok(found) => {
                    COVERS.lock().insert(id, cover(&found));
                }
                Err(error) => log::warn!("soundcloud cover of {id}: {error}"),
            }
        })
        .await;
    let covers = COVERS.lock();
    for playlist in playlists.iter_mut().filter(|p| p.cover.is_none()) {
        playlist.cover = covers.get(&playlist.id).cloned().flatten();
    }
}

/// A playlist with all its tracks.
pub async fn playlist(id: u64) -> Result<CollectionDetails> {
    let path = format!("/playlists/{id}");
    let found = client::get(&path, &[("representation", "full")]).await?;
    let release = release(&found).ok_or(Error::NotFound)?;
    let tracks = library::hydrate(json::items(&found, "tracks")).await?;
    Ok(CollectionDetails {
        id: release.id,
        title: release.title,
        author: release.artists.into_iter().next().map(|artist| artist.name),
        description: json::trimmed(&found, "description").map(str::to_owned),
        cover: release
            .cover
            .or_else(|| tracks.iter().find_map(|track| track.cover.clone())),
        track_count: u32::try_from(tracks.len()).ok(),
        tracks,
        ..CollectionDetails::default()
    })
}

/// Whether an id of a track or a playlist is SoundCloud's.
pub fn is_soundcloud_id(id: &str) -> bool {
    id.starts_with(ID_PREFIX)
}
