//! The account of [`web_session`]: the same answers through YouTube Music's web client.
//! Port of the library part of `yt/music_api.rs`.

use std::collections::HashSet;

use serde_json::{Value, json};

use super::{
    AccountInfo, MAX_LIST_PAGES, MAX_TRACK_PAGES, is_personal_system_playlist, label, largest_photo,
};
use crate::{
    innertube::{
        Error, Result,
        catalog::{self, Transport, collections, extract_continuation_token},
        client::post_with_cookies,
        json::{find, object, walk_records},
        mappers::{collection::track_count_from, shelf::map_two_row_item},
        profiles::Profile,
        web_session,
    },
    models::{CollectionDetails, Release, SearchResult, Track, TrackArtist},
};

const LIKED: &str = "VLLM";
const LIKED_FALLBACK: &str = "FEmusic_liked_videos";
const PLAYLISTS: &str = "FEmusic_liked_playlists";

/// YouTube Music as the signed-in account. Refused cookies are renewed once.
struct Account;

impl Transport for Account {
    async fn send(
        &self,
        profile: &'static Profile,
        endpoint: &str,
        body: Value,
        query: &str,
    ) -> Result<Value> {
        let mut renewed = false;
        loop {
            let cookies = web_session::cookies().ok_or(Error::SignInRequired)?;
            let answer = post_with_cookies(profile, endpoint, &body, query, &cookies).await;
            if answer != Err(Error::SignInRequired) || renewed {
                return answer;
            }
            if !web_session::renew(&cookies).await {
                return answer;
            }
            renewed = true;
        }
    }
}

fn parse_account(body: &Value) -> Option<AccountInfo> {
    let header = find(body, "activeAccountHeaderRenderer")?;
    let handle = label(header.get("channelHandle"));
    Some(AccountInfo {
        name: label(header.get("accountName")).or_else(|| handle.clone())?,
        handle,
        avatar_url: largest_photo(header.get("accountPhoto")),
        email: label(header.get("email")),
        has_channel: true,
        is_selected: true,
        ..AccountInfo::default()
    })
}

fn menu() -> Value {
    json!({ "deviceOutputType": "BROWSER_UNKNOWN" })
}

/// Whose `cookies` are; [`Error::SignInRequired`] when nobody's.
pub(in crate::innertube) async fn who(cookies: &str) -> Result<AccountInfo> {
    let profile = &crate::innertube::profiles::WEB_REMIX;
    let body = post_with_cookies(profile, "account/account_menu", &menu(), "", cookies).await?;
    parse_account(&body).ok_or(Error::SignInRequired)
}

/// The signed-in account; without a connection, as last seen.
pub(super) async fn info() -> Result<AccountInfo> {
    let info = match Account.post("account/account_menu", menu()).await {
        Ok(body) => parse_account(&body).ok_or(Error::SignInRequired)?,
        Err(error @ Error::Network(_)) => return web_session::known().ok_or(error),
        Err(error) => return Err(error),
    };
    if let Some(cookies) = web_session::cookies() {
        web_session::remember(&cookies, &info);
    }
    Ok(info)
}

async fn liked_with(
    transport: &impl Transport,
    continuation: Option<String>,
) -> Result<(Vec<Track>, Option<String>)> {
    match continuation {
        Some(token) => catalog::more_tracks_with(transport, &token).await,
        None => match catalog::playlist_with(transport, LIKED).await {
            Ok(page) if !page.tracks.is_empty() => Ok((page.tracks, page.continuation)),
            _ => catalog::browse_tracks_with(transport, LIKED_FALLBACK).await,
        },
    }
}

/// One page of liked songs and the token of the next.
pub(super) async fn liked(continuation: Option<String>) -> Result<(Vec<Track>, Option<String>)> {
    liked_with(&Account, continuation).await
}

/// The playlist cards of a library page.
fn cards(body: &Value) -> Vec<Release> {
    let mut found = Vec::new();
    walk_records(body, &mut |record| {
        let Some(card) = object(record, "musicTwoRowItemRenderer") else {
            return false;
        };
        if let Some(SearchResult::Playlist {
            id,
            title,
            author,
            cover,
        }) = map_two_row_item(record)
        {
            let id = id.strip_prefix("VL").unwrap_or(&id);
            if !is_personal_system_playlist(id) {
                found.push(Release {
                    id: id.to_owned(),
                    title,
                    artists: author
                        .map(|name| TrackArtist { id: None, name })
                        .into_iter()
                        .collect(),
                    cover,
                    track_count: track_count_from(card.get("subtitle")),
                    ..Release::default()
                });
            }
        }
        true
    });
    found
}

async fn playlists_with(transport: &impl Transport) -> Result<Vec<Release>> {
    let mut body = transport
        .post("browse", json!({ "browseId": PLAYLISTS }))
        .await?;
    let (mut seen, mut all) = (HashSet::new(), Vec::new());
    for _ in 0..MAX_LIST_PAGES {
        let before = all.len();
        all.extend(
            cards(&body)
                .into_iter()
                .filter(|card| seen.insert(card.id.clone())),
        );
        let Some(token) = extract_continuation_token(&body).filter(|_| all.len() > before) else {
            break;
        };
        // a grid's token is the old style: it goes in the url, not only the body
        let query = format!("&ctoken={token}&continuation={token}");
        let page = transport
            .send(
                &crate::innertube::profiles::WEB_REMIX,
                "browse",
                json!({ "continuation": token }),
                &query,
            )
            .await;
        // the pages so far are the answer
        match page {
            Ok(page) => body = page,
            Err(error) => {
                log::warn!("account playlists: {error}");
                break;
            }
        }
    }
    Ok(all)
}

/// The account's playlists, without the system ones.
pub(super) async fn playlists() -> Result<Vec<Release>> {
    playlists_with(&Account).await
}

async fn playlist_pages_with(
    transport: &impl Transport,
    playlist_id: &str,
    max_pages: usize,
) -> Result<(CollectionDetails, bool)> {
    let mut playlist = collections::playlist_with_occurrences(transport, playlist_id).await?;
    let mut next = playlist.continuation.take();
    let mut pages = 1;
    while let Some(token) = next {
        if pages >= max_pages {
            return Ok((playlist, false));
        }
        let (tracks, after) = collections::more_tracks_with_occurrences(transport, &token).await?;
        playlist.tracks.extend(tracks);
        next = after;
        pages += 1;
    }
    Ok((playlist, true))
}

async fn full_playlist_with(
    transport: &impl Transport,
    playlist_id: &str,
) -> Result<CollectionDetails> {
    Ok(playlist_pages_with(transport, playlist_id, MAX_TRACK_PAGES)
        .await?
        .0)
}

/// A playlist with all its tracks: only the account may read the further pages of a private one.
pub(super) async fn playlist(playlist_id: &str) -> Result<CollectionDetails> {
    full_playlist_with(&Account, playlist_id).await
}

/// One page of a playlist, for checking a mutation without reading the whole list.
pub(super) async fn playlist_page(playlist_id: &str) -> Result<CollectionDetails> {
    Ok(playlist_pages_with(&Account, playlist_id, 1).await?.0)
}

/// Up to `max_pages` pages of a playlist, and whether the end was reached.
pub(super) async fn playlist_pages(
    playlist_id: &str,
    max_pages: usize,
) -> Result<(CollectionDetails, bool)> {
    playlist_pages_with(&Account, playlist_id, max_pages.max(1)).await
}

fn is_valid_video_id(id: &str) -> bool {
    id.len() == 11
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
}

fn require_like_success(data: &Value, action: &str) -> Result<()> {
    if data.get("error").is_some() {
        return Err(Error::Unplayable(format!(
            "YouTube Music rejected the {action} request."
        )));
    }
    match data.get("status").and_then(Value::as_str) {
        Some(status) if status.contains("SUCCEEDED") => Ok(()),
        Some(status) => Err(Error::Unplayable(format!(
            "YouTube Music did not confirm the {action} request (status: {status})."
        ))),
        None if data.get("responseContext").is_some() => Ok(()),
        None => Err(Error::Unplayable(format!(
            "YouTube Music returned no confirmation for the {action} request."
        ))),
    }
}

fn require_mutation_success(data: &Value, operation: &str) -> Result<()> {
    if let Some(status) = data.get("status").and_then(Value::as_str) {
        if status.contains("SUCCEEDED") {
            return Ok(());
        }
        return Err(Error::Unplayable(format!(
            "YouTube Music did not confirm {operation} (status: {status})."
        )));
    }
    let results = data
        .get("playlistEditResults")
        .and_then(Value::as_array)
        .filter(|results| !results.is_empty());
    if let Some(results) = results
        && results.iter().all(|result| {
            result.get("error").is_none()
                && result.get("status").is_none_or(|s| {
                    s.as_str()
                        .is_some_and(|status| status.contains("SUCCEEDED"))
                })
        })
    {
        return Ok(());
    }
    Err(Error::Unplayable(format!(
        "YouTube Music returned no confirmation for {operation}."
    )))
}

pub(super) async fn set_song_liked_with(
    transport: &impl Transport,
    video_id: &str,
    liked: bool,
) -> Result<()> {
    let video_id = video_id.trim();
    if !is_valid_video_id(video_id) {
        return Err(Error::Unplayable("Invalid YouTube video ID.".to_owned()));
    }
    let action = if liked { "like" } else { "removelike" };
    let data = transport
        .post(
            &format!("like/{action}"),
            json!({ "target": { "videoId": video_id } }),
        )
        .await?;
    require_like_success(&data, action)
}

pub(super) async fn edit_playlist_with(
    transport: &impl Transport,
    playlist_id: &str,
    video_id: &str,
    set_video_id: Option<&str>,
    add: bool,
) -> Result<()> {
    let playlist_id = playlist_id.trim();
    let playlist_id = playlist_id.strip_prefix("VL").unwrap_or(playlist_id);
    if playlist_id.is_empty()
        || playlist_id.len() > 128
        || !playlist_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
    {
        return Err(Error::Unplayable(
            "Invalid YouTube Music playlist ID.".to_owned(),
        ));
    }
    let video_id = video_id.trim();
    if !is_valid_video_id(video_id) {
        return Err(Error::Unplayable("Invalid YouTube video ID.".to_owned()));
    }
    let action = if add {
        json!({ "action": "ACTION_ADD_VIDEO", "addedVideoId": video_id })
    } else {
        let set_video_id = set_video_id
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .ok_or_else(|| {
                Error::Unplayable(
                    "This playlist item is missing its YouTube Music entry ID; refresh the playlist and try again."
                        .to_owned(),
                )
            })?;
        json!({
            "action": "ACTION_REMOVE_VIDEO",
            "setVideoId": set_video_id,
            "removedVideoId": video_id
        })
    };
    let data = transport
        .post(
            "browse/edit_playlist",
            json!({ "playlistId": playlist_id, "actions": [action] }),
        )
        .await?;
    require_mutation_success(
        &data,
        if add {
            "adding the track to the playlist"
        } else {
            "removing the track from the playlist"
        },
    )
}

pub async fn set_song_liked(video_id: &str, liked: bool) -> Result<()> {
    if !web_session::is_signed_in() {
        return Err(Error::SignInRequired);
    }
    set_song_liked_with(&Account, video_id, liked).await
}

pub async fn edit_playlist(
    playlist_id: &str,
    video_id: &str,
    set_video_id: Option<&str>,
    add: bool,
) -> Result<()> {
    if !web_session::is_signed_in() {
        return Err(Error::SignInRequired);
    }
    edit_playlist_with(&Account, playlist_id, video_id, set_video_id, add).await
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::sync::Mutex;

    use super::*;

    fn card(id: &str, title: &str) -> Value {
        json!({ "musicTwoRowItemRenderer": {
            "title": { "runs": [{ "text": title }] },
            "subtitle": { "runs": [{ "text": "Listener" }, { "text": " • " }, { "text": "12 songs" }] },
            "navigationEndpoint": { "browseEndpoint": {
                "browseId": id,
                "browseEndpointContextSupportedConfigs": { "browseEndpointContextMusicConfig": {
                    "pageType": "MUSIC_PAGE_TYPE_PLAYLIST"
                } }
            } }
        } })
    }

    struct Recorded(Mutex<Vec<Value>>);

    impl Transport for Recorded {
        async fn send(&self, _: &'static Profile, _: &str, _: Value, _: &str) -> Result<Value> {
            self.0.lock().unwrap().pop().ok_or(Error::NotFound)
        }
    }

    #[test]
    fn reads_who_is_signed_in() {
        let body = json!({ "actions": [{ "header": { "activeAccountHeaderRenderer": {
            "accountName": { "runs": [{ "text": "Listener" }] },
            "channelHandle": { "runs": [{ "text": "@listener" }] },
            "accountPhoto": { "thumbnails": [{ "url": "https://example.com/a.jpg", "width": 108 }] }
        } } }] });
        let info = parse_account(&body).unwrap();
        assert_eq!(info.name, "Listener");
        assert_eq!(info.handle.as_deref(), Some("@listener"));
        assert_eq!(
            info.avatar_url.as_deref(),
            Some("https://example.com/a.jpg")
        );
        assert_eq!(parse_account(&json!({ "actions": [] })), None);
    }

    #[tokio::test]
    async fn lists_playlists_over_pages() {
        let first = json!({ "gridRenderer": {
            "items": [card("VLLM", "Liked Music"), card("VLPL1", "First")],
            "continuations": [{ "nextContinuationData": { "continuation": "next" } }]
        } });
        let second = json!({ "gridContinuation": {
            "items": [card("VLPL1", "First"), card("VLPL2", "Second"), card("VLSE", "Episodes")]
        } });
        let recorded = Recorded(Mutex::new(vec![second, first]));
        let found = playlists_with(&recorded).await.unwrap();
        let ids: Vec<_> = found.iter().map(|release| release.id.as_str()).collect();
        assert_eq!(ids, ["PL1", "PL2"]);
        assert_eq!(found[0].track_count, Some(12));
    }

    struct Mock {
        calls: Mutex<Vec<(String, Value)>>,
        answers: Mutex<VecDeque<Value>>,
    }

    impl Mock {
        fn new(answers: impl IntoIterator<Item = Value>) -> Self {
            Self {
                calls: Mutex::new(Vec::new()),
                answers: Mutex::new(answers.into_iter().collect()),
            }
        }
    }

    impl Transport for Mock {
        async fn send(
            &self,
            _: &'static Profile,
            endpoint: &str,
            body: Value,
            _: &str,
        ) -> Result<Value> {
            self.calls.lock().unwrap().push((endpoint.to_owned(), body));
            self.answers
                .lock()
                .unwrap()
                .pop_front()
                .ok_or(Error::NotFound)
        }
    }

    fn playlist_row(video_id: &str, set_video_id: &str) -> Value {
        json!({ "musicResponsiveListItemRenderer": {
            "playlistItemData": { "videoId": video_id, "setVideoId": set_video_id },
            "flexColumns": [{ "musicResponsiveListItemFlexColumnRenderer": {
                "text": { "runs": [{ "text": "Song" }] }
            } }],
        } })
    }

    fn playlist_body(rows: Vec<Value>) -> Value {
        json!({
            "header": { "musicResponsiveHeaderRenderer": { "title": { "runs": [{ "text": "Mix" }] } } },
            "contents": { "musicPlaylistShelfRenderer": { "contents": rows } },
        })
    }

    #[tokio::test]
    async fn playlist_keeps_duplicate_videos_with_their_own_set_video_ids() {
        let body = playlist_body(vec![
            playlist_row("AAAAAAAAAAA", "ITEM_1"),
            playlist_row("AAAAAAAAAAA", "ITEM_2"),
        ]);
        let mock = Mock::new([body]);
        let playlist = full_playlist_with(&mock, "PLx").await.unwrap();
        let entries: Vec<_> = playlist
            .tracks
            .iter()
            .map(|track| (track.id.as_str(), track.set_video_id.as_deref()))
            .collect();
        assert_eq!(
            entries,
            [
                ("AAAAAAAAAAA", Some("ITEM_1")),
                ("AAAAAAAAAAA", Some("ITEM_2")),
            ]
        );
    }

    #[tokio::test]
    async fn playlist_keeps_duplicates_across_pages() {
        let first = json!({
            "header": { "musicResponsiveHeaderRenderer": { "title": { "runs": [{ "text": "Mix" }] } } },
            "contents": { "musicPlaylistShelfRenderer": {
                "contents": [
                    playlist_row("AAAAAAAAAAA", "ITEM_1"),
                    { "continuationItemRenderer": { "continuationEndpoint": {
                        "continuationCommand": { "token": "next" }
                    } } },
                ],
            } },
        });
        let second = json!({ "continuationContents": { "musicPlaylistShelfContinuation": {
            "contents": [playlist_row("AAAAAAAAAAA", "ITEM_2")],
        } } });
        let mock = Mock::new([first, second]);
        let playlist = full_playlist_with(&mock, "PLx").await.unwrap();
        let set_ids: Vec<_> = playlist
            .tracks
            .iter()
            .map(|track| track.set_video_id.as_deref())
            .collect();
        assert_eq!(set_ids, [Some("ITEM_1"), Some("ITEM_2")]);
    }

    #[tokio::test]
    async fn playlist_pages_stops_at_the_page_bound() {
        let first = json!({
            "header": { "musicResponsiveHeaderRenderer": { "title": { "runs": [{ "text": "Mix" }] } } },
            "contents": { "musicPlaylistShelfRenderer": {
                "contents": [
                    playlist_row("AAAAAAAAAAA", "ITEM_1"),
                    { "continuationItemRenderer": { "continuationEndpoint": {
                        "continuationCommand": { "token": "next" }
                    } } },
                ],
            } },
        });
        let mock = Mock::new([first]);
        let (playlist, complete) = playlist_pages_with(&mock, "PLx", 1).await.unwrap();
        assert_eq!(playlist.tracks.len(), 1);
        assert!(!complete);
        assert_eq!(mock.calls.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn liked_falls_back_to_liked_videos_when_vllm_is_empty() {
        let empty = playlist_body(vec![]);
        let fallback = json!({
            "contents": { "musicShelfRenderer": {
                "contents": [playlist_row("BBBBBBBBBBB", "ITEM_1")]
            } }
        });
        let mock = Mock::new([empty, fallback]);
        let (tracks, next) = liked_with(&mock, None).await.unwrap();
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].id, "BBBBBBBBBBB");
        assert_eq!(next, None);
        let calls = mock.calls.lock().unwrap();
        assert_eq!(calls[0].1["browseId"], "VLLM");
        assert_eq!(calls[1].1["browseId"], "FEmusic_liked_videos");
    }

    #[tokio::test]
    async fn liked_keeps_one_row_per_video() {
        let body = playlist_body(vec![
            playlist_row("AAAAAAAAAAA", "ITEM_1"),
            playlist_row("AAAAAAAAAAA", "ITEM_2"),
        ]);
        let mock = Mock::new([body]);
        let (tracks, next) = liked_with(&mock, None).await.unwrap();
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].set_video_id.as_deref(), Some("ITEM_1"));
        assert_eq!(next, None);
    }
}
