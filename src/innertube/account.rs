//! The signed-in account's info, liked songs and playlists through the TV client: the port of
//! `src/shared/youtube/account` and `youtubeAccount.ts`. Everything here **needs an account**: the
//! one of the sign-in window ([`web`]) or, through the TV client, the one of a device code.

pub(super) mod web;

#[allow(unused_imports)]
pub use web::{edit_playlist, set_song_liked};

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{
    Error, RequestOptions, Result, auth,
    json::{at, find, find_all, list, text},
    post_as,
    profiles::TV_ACCOUNT,
    web_session,
};
use crate::models::{CollectionDetails, Cover, Release, Track, TrackArtist};

const LIKED_BROWSE_ID: &str = "VLLM";
const PLAYLISTS_BROWSE_ID: &str = "FEmusic_liked_playlists";
const MAX_TRACK_PAGES: usize = 500;
const MAX_LIST_PAGES: usize = 20;
const COVER_SIZE: u32 = 512;

/// One identity of the signed-in Google account.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AccountInfo {
    pub name: String,
    pub handle: Option<String>,
    pub avatar_url: Option<String>,
    pub email: Option<String>,
    /// Set for brand accounts.
    pub page_id: Option<String>,
    pub has_channel: bool,
    pub is_selected: bool,
}

/// `simpleText`, or the joined `runs`.
fn label(value: Option<&Value>) -> Option<String> {
    let value = value?;
    if let Some(simple) = text(value, "/simpleText")
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return Some(simple.to_owned());
    }
    let joined: String = list(value, "/runs")
        .iter()
        .filter_map(|run| text(run, "/text"))
        .collect();
    let joined = joined.trim();
    (!joined.is_empty()).then(|| joined.to_owned())
}

fn largest_photo(photo: Option<&Value>) -> Option<String> {
    let url = list(photo?, "/thumbnails")
        .iter()
        .filter(|entry| text(entry, "/url").is_some())
        .max_by_key(|entry| entry["width"].as_u64().unwrap_or(0))
        .and_then(|entry| text(entry, "/url"))?;
    Some(if url.starts_with("//") {
        format!("https:{url}")
    } else {
        url.to_owned()
    })
}

fn map_account(item: &Value) -> Option<AccountInfo> {
    let page_id = list(
        item,
        "/serviceEndpoint/selectActiveIdentityEndpoint/supportedTokens",
    )
    .iter()
    .find_map(|token| text(token, "/pageIdToken/pageId"));
    Some(AccountInfo {
        name: label(item.get("accountName"))?,
        handle: label(item.get("channelHandle")),
        avatar_url: largest_photo(item.get("accountPhoto")),
        email: label(item.get("accountByline")),
        page_id: page_id.map(str::to_owned),
        has_channel: item["hasChannel"] == true,
        is_selected: item["isSelected"] == true,
    })
}

fn parse_accounts(body: &Value) -> Vec<AccountInfo> {
    find_all(body, "accountItem")
        .into_iter()
        .filter_map(map_account)
        .collect()
}

fn mark_selected(mut accounts: Vec<AccountInfo>, page_id: Option<&str>) -> Vec<AccountInfo> {
    if let Some(page_id) = page_id
        && accounts
            .iter()
            .any(|a| a.page_id.as_deref() == Some(page_id))
    {
        for account in &mut accounts {
            account.is_selected = account.page_id.as_deref() == Some(page_id);
        }
    }
    accounts
}

/// The stored brand account is gone when YouTube lists accounts and it is not among them.
fn is_stale(accounts: &[AccountInfo], page_id: &str) -> bool {
    !accounts.is_empty()
        && !accounts
            .iter()
            .any(|a| a.page_id.as_deref() == Some(page_id))
}

/// Every identity of the account (main and brand accounts).
pub async fn accounts() -> Result<Vec<AccountInfo>> {
    if web_session::is_signed_in() {
        return Ok(vec![web::info().await?]);
    }
    let page_id = auth::page_id();
    let body = post_as(
        &TV_ACCOUNT,
        "account/accounts_list",
        json!({
            "accountReadMask": {
                "returnOwner": true,
                "returnBrandAccounts": true,
                "returnPersonaAccounts": false,
            },
            "callCircumstance": "SWITCHING_USERS_FULL",
        }),
        RequestOptions::default(),
    )
    .await?;
    let accounts = parse_accounts(&body);
    if let Some(page_id) = &page_id
        && auth::page_id().as_ref() == Some(page_id)
        && is_stale(&accounts, page_id)
    {
        auth::select_page_id(None);
    }
    Ok(mark_selected(accounts, page_id.as_deref()))
}

/// The selected identity.
pub async fn info() -> Result<AccountInfo> {
    let accounts = accounts().await?;
    let selected = accounts.iter().position(|a| a.is_selected).unwrap_or(0);
    accounts.into_iter().nth(selected).ok_or(Error::NotFound)
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum TileKind {
    Playlist,
    Video,
}

#[derive(Clone, Debug, PartialEq)]
struct Tile {
    id: String,
    title: String,
    lines: Vec<Value>,
    cover: Option<Cover>,
    overlay: Option<String>,
}

fn is_artwork_host(url: &str) -> bool {
    url.contains(".googleusercontent.com") || url.contains("yt3.ggpht.com")
}

/// Rewrites the `=wN-hN` / `=sN` size of an artwork url to a 512 px square.
fn square_url(url: &str) -> String {
    if !is_artwork_host(url) {
        return url.to_owned();
    }
    let base = match url.rsplit_once('=') {
        Some((base, size)) if size.starts_with(['w', 's']) => base,
        _ => url,
    };
    format!("{base}=w{COVER_SIZE}-h{COVER_SIZE}-l90-rj")
}

fn cover_from_thumbnail(thumbnail: Option<&Value>) -> Option<Cover> {
    let thumbnail = thumbnail?;
    let inner = at(thumbnail, "/musicThumbnailRenderer/thumbnail").unwrap_or(thumbnail);
    let entries: Vec<(&str, u32, u32)> = list(inner, "/thumbnails")
        .iter()
        .filter_map(|entry| {
            let side = |name: &str| {
                entry[name]
                    .as_u64()
                    .and_then(|v| u32::try_from(v).ok())
                    .unwrap_or(0)
            };
            Some((text(entry, "/url")?, side("width"), side("height")))
        })
        .collect();
    let size = |&(_, width, height): &(&str, u32, u32)| width.max(height);
    let square = entries
        .iter()
        .filter(|(url, width, height)| (*width > 0 && width == height) || is_artwork_host(url))
        .max_by_key(|entry| size(entry));
    if let Some((url, _, _)) = square {
        let url = square_url(url);
        return Some(Cover {
            url,
            width: Some(COVER_SIZE),
            height: Some(COVER_SIZE),
        });
    }
    let &(url, width, height) = entries.iter().max_by_key(|entry| size(entry))?;
    Some(Cover {
        url: url.to_owned(),
        width: Some(width),
        height: Some(height),
    })
}

fn video_cover(video_id: &str) -> Cover {
    Cover {
        url: format!("https://i.ytimg.com/vi/{video_id}/hqdefault.jpg"),
        width: Some(480),
        height: Some(360),
    }
}

fn map_tile(tile: &Value) -> Option<(TileKind, Tile)> {
    let kind = match text(tile, "/contentType")? {
        "TILE_CONTENT_TYPE_PLAYLIST" => TileKind::Playlist,
        "TILE_CONTENT_TYPE_VIDEO" => TileKind::Video,
        _ => return None,
    };
    let browse_id = (kind == TileKind::Playlist)
        .then(|| text(tile, "/onSelectCommand/browseEndpoint/browseId"))
        .flatten()
        .map(|id| id.strip_prefix("VL").unwrap_or(id));
    let id = browse_id.or_else(|| text(tile, "/contentId"))?.to_owned();
    let metadata = at(tile, "/metadata/tileMetadataRenderer");
    let header = at(tile, "/header/tileHeaderRenderer");
    let track_header = at(tile, "/header/trackTileHeaderRenderer");
    let title = label(metadata.and_then(|m| m.get("title")))
        .or_else(|| label(track_header.and_then(|h| h.get("title"))))?;
    let cover = cover_from_thumbnail(header.or(track_header).and_then(|h| h.get("thumbnail")));
    let overlay = header
        .and_then(|h| h.get("thumbnailOverlays"))
        .and_then(|overlays| find(overlays, "thumbnailOverlayTimeStatusRenderer"))
        .and_then(|overlay| label(overlay.get("text")))
        .or_else(|| label(track_header.and_then(|h| h.get("duration"))));
    let lines = match metadata {
        Some(metadata) => list(metadata, "/lines")
            .iter()
            .flat_map(|line| list(line, "/lineRenderer/items"))
            .filter_map(|item| at(item, "/lineItemRenderer/text").cloned())
            .collect(),
        None => at(tile, "/onLongPressCommand/showMenuCommand/subtitle")
            .cloned()
            .into_iter()
            .collect(),
    };
    Some((
        kind,
        Tile {
            id,
            title,
            lines,
            cover,
            overlay,
        },
    ))
}

fn parse_tiles(body: &Value, kind: TileKind) -> Vec<Tile> {
    find_all(body, "tileRenderer")
        .into_iter()
        .filter_map(map_tile)
        .filter_map(|(found, tile)| (found == kind).then_some(tile))
        .collect()
}

fn line_text(tile: &Tile, index: usize) -> Option<String> {
    label(tile.lines.get(index))
}

fn line_browse_id(tile: &Tile, index: usize) -> Option<&str> {
    text(
        tile.lines.get(index)?,
        "/runs/0/navigationEndpoint/browseEndpoint/browseId",
    )
}

fn token(value: Option<&Value>, pointer: &str) -> Option<String> {
    let token = text(value?, pointer)?.trim();
    (!token.is_empty()).then(|| token.to_owned())
}

/// The token of the next page, wherever YouTube put it this time.
fn continuation_token(body: &Value) -> Option<String> {
    let command = "/continuationCommand/token";
    token(
        find(body, "continuationItemRenderer").and_then(|i| i.get("continuationEndpoint")),
        command,
    )
    .or_else(|| token(find(body, "continuationCommand"), "/token"))
    .or_else(|| token(find(body, "continuationEndpoint"), command))
    .or_else(|| token(find(body, "nextContinuationData"), "/continuation"))
    .or_else(|| token(find(body, "reloadContinuationData"), "/continuation"))
}

fn duration_ms(value: &str) -> Option<u64> {
    let parts: Vec<&str> = value.trim().split(':').collect();
    if !(2..=3).contains(&parts.len())
        || parts
            .iter()
            .any(|p| p.is_empty() || p.len() > 3 || !p.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    let numbers: Vec<u64> = parts.iter().filter_map(|p| p.parse().ok()).collect();
    let (hours, minutes, seconds) = match numbers[..] {
        [minutes, seconds] => (0, minutes, seconds),
        [hours, minutes, seconds] if minutes <= 59 => (hours, minutes, seconds),
        _ => return None,
    };
    let total = hours * 3600 + minutes * 60 + seconds;
    (seconds <= 59 && total > 0).then_some(total * 1000)
}

fn to_track(tile: Tile) -> Track {
    let artist = line_text(&tile, 0).map(|name| {
        let name = name
            .strip_suffix(" - Topic")
            .map(str::to_owned)
            .unwrap_or(name);
        TrackArtist {
            id: line_browse_id(&tile, 0).map(str::to_owned),
            name,
        }
    });
    Track {
        artists: artist.into_iter().collect(),
        duration_ms: tile.overlay.as_deref().and_then(duration_ms).unwrap_or(0),
        cover: Some(tile.cover.unwrap_or_else(|| video_cover(&tile.id))),
        id: tile.id,
        title: tile.title,
        ..Track::default()
    }
}

fn song_count(subtitle: &str) -> Option<u32> {
    let words: Vec<&str> = subtitle.split_whitespace().collect();
    words.windows(2).find_map(|pair| {
        let unit = pair[1].trim_end_matches('s');
        matches!(unit, "song" | "video" | "track")
            .then(|| pair[0].replace(',', "").parse().ok())
            .flatten()
    })
}

/// The TV subtitle ("Auto playlist • 5 songs") is kept as the one "artist" of the release.
fn to_release(tile: Tile) -> Release {
    let subtitle = line_text(&tile, 0);
    Release {
        track_count: subtitle.as_deref().and_then(song_count),
        artists: subtitle
            .map(|name| TrackArtist { id: None, name })
            .into_iter()
            .collect(),
        id: tile.id,
        title: tile.title,
        cover: tile.cover,
        ..Release::default()
    }
}

async fn browse(body: Value) -> Result<Value> {
    post_as(&TV_ACCOUNT, "browse", body, RequestOptions::default()).await
}

/// Follows continuations until there is none, a page adds nothing, or `max_pages`.
async fn browse_tiles<F>(
    browse_id: &str,
    kind: TileKind,
    max_pages: usize,
    mut request: impl FnMut(Value) -> F,
) -> Result<(Value, Vec<Tile>, bool)>
where
    F: Future<Output = Result<Value>>,
{
    let first = request(json!({ "browseId": browse_id })).await?;
    let mut tiles = Vec::new();
    let mut seen = HashSet::new();
    let mut collect = |page: &Value| {
        let before = tiles.len();
        tiles.extend(
            parse_tiles(page, kind)
                .into_iter()
                .filter(|t| seen.insert(t.id.clone())),
        );
        tiles.len() > before
    };
    collect(&first);
    let mut next = continuation_token(&first);
    let mut pages = 1;
    let mut complete = true;
    while let Some(token) = next {
        if pages >= max_pages {
            complete = false;
            log::warn!("tv browse {browse_id} stopped at {max_pages} pages");
            break;
        }
        let page = request(json!({ "continuation": token })).await?;
        pages += 1;
        next = if collect(&page) {
            continuation_token(&page)
        } else {
            None
        };
    }
    Ok((first, tiles, complete))
}

fn liked_page(page: &Value) -> (Vec<Track>, Option<String>) {
    let mut seen = HashMap::new();
    let tracks: Vec<Track> = parse_tiles(page, TileKind::Video)
        .into_iter()
        .filter(|tile| seen.insert(tile.id.clone(), ()).is_none())
        .map(to_track)
        .collect();
    let next = continuation_token(page).filter(|_| !tracks.is_empty());
    (tracks, next)
}

/// One page of liked songs; pass the returned token back for the next one.
pub async fn liked(continuation: Option<String>) -> Result<(Vec<Track>, Option<String>)> {
    if web_session::is_signed_in() {
        return web::liked(continuation).await;
    }
    let body = match continuation {
        Some(token) => json!({ "continuation": token }),
        None => json!({ "browseId": LIKED_BROWSE_ID }),
    };
    Ok(liked_page(&browse(body).await?))
}

/// The account's playlists; empty when signed out.
pub async fn playlists() -> Result<Vec<Release>> {
    if web_session::is_signed_in() {
        return web::playlists().await;
    }
    if !auth::is_signed_in() {
        return Ok(Vec::new());
    }
    let (_, tiles, _) = browse_tiles(
        PLAYLISTS_BROWSE_ID,
        TileKind::Playlist,
        MAX_LIST_PAGES,
        browse,
    )
    .await?;
    Ok(tiles.into_iter().map(to_release).collect())
}

/// `LM`, `LL`, `WL`, `SE`, `SS`: account-only system playlists that cannot be shared or saved.
pub fn is_personal_system_playlist(playlist_id: &str) -> bool {
    let id = playlist_id.trim().to_ascii_uppercase();
    matches!(
        id.strip_prefix("VL").unwrap_or(&id),
        "LM" | "LL" | "WL" | "SE" | "SS"
    )
}

fn playlist_author(entity: &Value) -> Option<String> {
    const LABELS: [&str; 5] = ["Auto playlist", "Playlist", "Album", "EP", "Single"];
    let is_meta = |line: &str| {
        let lower = line.to_lowercase();
        let count = lower.starts_with(|c: char| c.is_ascii_digit())
            && ["song", "songs", "video", "videos", "track", "tracks"]
                .iter()
                .any(|unit| lower.split_whitespace().count() <= 3 && lower.ends_with(unit));
        let year = lower.len() == 4 && lower.bytes().all(|b| b.is_ascii_digit());
        count
            || year
            || lower.starts_with("updated ")
            || matches!(lower.as_str(), "private" | "public" | "unlisted")
    };
    list(entity, "/bylines")
        .iter()
        .flat_map(|line| list(line, "/lineRenderer/items"))
        .filter_map(|item| label(item.pointer("/lineItemRenderer/text")))
        .find(|text| text != "\u{2022}" && !LABELS.contains(&text.as_str()) && !is_meta(text))
}

fn collection(playlist_id: &str, first: &Value, tiles: Vec<Tile>) -> Option<CollectionDetails> {
    let entity = find(first, "entityMetadataRenderer")?;
    let title = label(entity.get("title"))?;
    let tracks: Vec<Track> = tiles.into_iter().map(to_track).collect();
    Some(CollectionDetails {
        id: playlist_id.to_owned(),
        title,
        author: playlist_author(entity),
        cover: tracks.first().and_then(|track| track.cover.clone()),
        track_count: u32::try_from(tracks.len()).ok(),
        tracks,
        ..CollectionDetails::default()
    })
}

/// One of the account's playlists with all its tracks.
pub async fn playlist(playlist_id: impl AsRef<str>) -> Result<CollectionDetails> {
    Ok(playlist_pages(playlist_id, MAX_TRACK_PAGES).await?.0)
}

/// One page of an account playlist, for checking a mutation without reading the whole list.
pub async fn playlist_page(playlist_id: impl AsRef<str>) -> Result<CollectionDetails> {
    Ok(playlist_pages(playlist_id, 1).await?.0)
}

/// Up to `max_pages` pages of an account playlist, and whether the end was reached.
pub async fn playlist_pages(
    playlist_id: impl AsRef<str>,
    max_pages: usize,
) -> Result<(CollectionDetails, bool)> {
    let playlist_id = playlist_id.as_ref();
    if web_session::is_signed_in() {
        return web::playlist_pages(playlist_id, max_pages).await;
    }
    let browse_id = if playlist_id.starts_with("VL") {
        playlist_id.to_owned()
    } else {
        format!("VL{playlist_id}")
    };
    let (first, tiles, complete) =
        browse_tiles(&browse_id, TileKind::Video, max_pages.max(1), browse).await?;
    let details = collection(playlist_id, &first, tiles).ok_or(Error::NotFound)?;
    Ok((details, complete))
}

#[cfg(test)]
mod tests;
