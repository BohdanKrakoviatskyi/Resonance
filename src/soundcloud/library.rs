//! What a public link points at: a playlist, a person's likes or one track.

use std::collections::{HashMap, HashSet};

use serde_json::Value;
use url::Url;

use super::{client, number, parse_track};
use crate::{
    innertube::{Error, Result, json},
    models::Track,
};

const BATCH: usize = 50;
const MAX_PAGES: usize = 100;

/// The tracks behind a link.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Collection {
    pub title: String,
    pub description: Option<String>,
    pub cover_url: String,
    pub tracks: Vec<Track>,
}

fn is_short(host: &str) -> bool {
    host == "on.soundcloud.com" || host == "snd.click"
}

fn is_site(host: &str) -> bool {
    matches!(
        host,
        "soundcloud.com" | "www.soundcloud.com" | "m.soundcloud.com"
    )
}

/// Whether `url` is a SoundCloud page or one of its short links.
pub fn is_link(url: &Url) -> bool {
    url.host_str()
        .is_some_and(|host| is_site(host) || is_short(host))
}

/// Follows a short link; the page it leads to must be SoundCloud's.
async fn expand(url: &Url) -> Result<Url> {
    if !url.host_str().is_some_and(is_short) {
        return Ok(url.clone());
    }
    let page = client::http().get(url.clone()).send().await?.url().clone();
    if page.scheme() == "https" && page.host_str().is_some_and(is_site) {
        Ok(page)
    } else {
        Err(Error::NotFound)
    }
}

/// The page api-v2 can resolve: without the query, and the profile for a page of likes.
pub(super) fn canonical(url: &Url) -> Option<String> {
    let parts: Vec<_> = url
        .path_segments()?
        .filter(|part| !part.is_empty())
        .collect();
    let path = match parts.as_slice() {
        [] => return None,
        [person, "likes"] => (*person).to_owned(),
        parts => parts.join("/"),
    };
    Some(format!("https://soundcloud.com/{path}"))
}

/// Long playlists list most tracks by id only; those are asked for in batches. The order stays.
pub(super) async fn hydrate(stubs: &[Value]) -> Result<Vec<Track>> {
    let mut known: HashMap<u64, Track> = stubs
        .iter()
        .filter_map(|stub| Some((number(stub, "id"), parse_track(stub)?)))
        .collect();
    let missing: Vec<u64> = stubs
        .iter()
        .map(|stub| number(stub, "id"))
        .filter(|id| *id > 0 && !known.contains_key(id))
        .collect();
    for batch in missing.chunks(BATCH) {
        let ids: Vec<_> = batch.iter().map(u64::to_string).collect();
        let answer = client::get("/tracks", &[("ids", &ids.join(","))]).await?;
        for full in answer.as_array().into_iter().flatten() {
            if let Some(track) = parse_track(full) {
                known.insert(number(full, "id"), track);
            }
        }
    }
    Ok(stubs
        .iter()
        .filter_map(|stub| known.remove(&number(stub, "id")))
        .collect())
}

/// Tracks of a page of likes; liked playlists are left out.
pub(super) fn liked_tracks(page: &Value, seen: &mut HashSet<String>) -> Vec<Track> {
    json::items(page, "collection")
        .iter()
        .filter_map(|item| parse_track(json::object(item, "track")?))
        .filter(|track| seen.insert(track.id.clone()))
        .collect()
}

/// Every page of a list of api-v2.
pub(super) async fn pages(path: &str, account: bool) -> Result<Vec<Value>> {
    let query = [("limit", "200"), ("linked_partitioning", "1")];
    let mut next = Some(client::address(path, &query)?);
    let (mut seen, mut pages) = (HashSet::new(), Vec::new());
    while let Some(url) = next.take() {
        if pages.len() == MAX_PAGES || !seen.insert(url.clone()) {
            break;
        }
        let page = client::get_url(&url, account).await?;
        next = json::trimmed(&page, "next_href").and_then(|next| Url::parse(next).ok());
        pages.push(page);
    }
    Ok(pages)
}

/// The liked tracks of a person; `account` when that is the signed-in one.
pub(super) async fn likes(user: u64, account: bool) -> Result<Vec<Track>> {
    let mut seen = HashSet::new();
    Ok(pages(&format!("/users/{user}/likes"), account)
        .await?
        .iter()
        .flat_map(|page| liked_tracks(page, &mut seen))
        .collect())
}

/// Reads the playlist, likes or track behind a link accepted by [`is_link`].
pub async fn resolve(url: &Url) -> Result<Collection> {
    let page = canonical(&expand(url).await?).ok_or(Error::NotFound)?;
    let found = client::get("/resolve", &[("url", &page)]).await?;
    let title = json::trimmed(&found, "title").unwrap_or("SoundCloud");
    let mut collection = match json::str_of(&found, "kind") {
        Some("playlist" | "system-playlist") => Collection {
            title: title.to_owned(),
            description: json::trimmed(&found, "description").map(str::to_owned),
            cover_url: json::trimmed(&found, "artwork_url")
                .map(super::artwork)
                .unwrap_or_default(),
            tracks: hydrate(json::items(&found, "tracks")).await?,
        },
        Some("user") => Collection {
            title: json::trimmed(&found, "username")
                .unwrap_or("SoundCloud")
                .to_owned(),
            description: None,
            cover_url: json::trimmed(&found, "avatar_url")
                .map(super::artwork)
                .unwrap_or_default(),
            tracks: likes(number(&found, "id"), false).await?,
        },
        Some("track") => Collection {
            title: title.to_owned(),
            tracks: parse_track(&found).into_iter().collect(),
            ..Collection::default()
        },
        _ => return Err(Error::NotFound),
    };
    if collection.cover_url.is_empty() {
        collection.cover_url = collection
            .tracks
            .iter()
            .map(Track::cover_url)
            .find(|url| !url.is_empty())
            .unwrap_or_default()
            .to_owned();
    }
    Ok(collection)
}
