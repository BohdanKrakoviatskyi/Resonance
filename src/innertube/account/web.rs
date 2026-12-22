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
        catalog::{self, Transport, extract_continuation_token},
        client::post_with_cookies,
        json::{find, object, walk_records},
        mappers::{collection::track_count_from, shelf::map_two_row_item},
        profiles::Profile,
        web_session,
    },
    models::{CollectionDetails, Release, SearchResult, Track, TrackArtist},
};

const LIKED: &str = "VLLM";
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

/// One page of liked songs and the token of the next.
pub(super) async fn liked(continuation: Option<String>) -> Result<(Vec<Track>, Option<String>)> {
    match continuation {
        Some(token) => catalog::more_tracks_with(&Account, &token).await,
        None => {
            let page = catalog::playlist_with(&Account, LIKED).await?;
            Ok((page.tracks, page.continuation))
        }
    }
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

/// A playlist with all its tracks: only the account may read the further pages of a private one.
pub(super) async fn playlist(playlist_id: &str) -> Result<CollectionDetails> {
    let mut playlist = catalog::playlist_with(&Account, playlist_id).await?;
    let mut next = playlist.continuation.take();
    for _ in 1..MAX_TRACK_PAGES {
        let Some(token) = next else { break };
        let (tracks, after) = catalog::more_tracks_with(&Account, &token).await?;
        playlist.tracks.extend(tracks);
        next = after;
    }
    Ok(playlist)
}

#[cfg(test)]
mod tests {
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
}
