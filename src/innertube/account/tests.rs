use std::cell::Cell;
use std::collections::VecDeque;
use std::sync::Mutex;

use super::*;
use crate::innertube::{Error, Result, catalog::Transport, profiles::Profile};

fn account_item(name: &str, page_id: Option<&str>, selected: bool) -> Value {
    let mut tokens = vec![json!({ "accountStateToken": { "hasChannel": true } })];
    tokens.extend(page_id.map(|id| json!({ "pageIdToken": { "pageId": id } })));
    json!({ "accountItem": {
        "accountName": { "simpleText": name },
        "accountPhoto": { "thumbnails": [
            { "url": "//yt3.ggpht.com/small", "width": 48 },
            { "url": "//yt3.ggpht.com/large", "width": 108 },
        ] },
        "isSelected": selected,
        "hasChannel": true,
        "serviceEndpoint": { "selectActiveIdentityEndpoint": { "supportedTokens": tokens } },
    } })
}

fn selected(accounts: &[AccountInfo]) -> Vec<&str> {
    accounts
        .iter()
        .filter(|a| a.is_selected)
        .map(|a| a.name.as_str())
        .collect()
}

#[test]
fn reads_accounts_and_keeps_the_stored_brand_account() {
    let body = json!({ "contents": [{ "accountSectionListRenderer": { "contents": [{
        "accountItemSectionRenderer": { "contents": [
            account_item("Main", None, true),
            account_item("Music", Some("111"), false),
            account_item("Videos", Some("222"), false),
        ] } }] } }] });
    let accounts = parse_accounts(&body);
    let ids: Vec<_> = accounts.iter().map(|a| a.page_id.as_deref()).collect();
    assert_eq!(ids, [None, Some("111"), Some("222")]);
    assert_eq!(
        accounts[0].avatar_url.as_deref(),
        Some("https://yt3.ggpht.com/large")
    );
    assert_eq!(
        selected(&mark_selected(accounts.clone(), Some("111"))),
        ["Music"]
    );
    for page_id in [None, Some("missing")] {
        assert_eq!(
            selected(&mark_selected(accounts.clone(), page_id)),
            ["Main"]
        );
    }
    assert!(is_stale(&accounts, "gone"));
    assert!(!is_stale(&accounts, "222"));
    assert!(!is_stale(&[], "222"));
}

fn line(text: Value) -> Value {
    json!({ "lineRenderer": { "items": [{ "lineItemRenderer": { "text": text } }] } })
}

fn tile_body() -> Value {
    let art = "https://yt3.googleusercontent.com/art=w226-h226-l90-rj";
    let thumbnail = json!({ "thumbnails": [{ "url": art, "width": 226, "height": 226 }] });
    json!({ "contents": { "gridRenderer": { "items": [
        { "tileRenderer": {
            "contentId": "1xYeWxVxIDs",
            "contentType": "TILE_CONTENT_TYPE_PLAYLIST",
            "onSelectCommand": { "browseEndpoint": { "browseId": "VLLM" } },
            "header": { "tileHeaderRenderer": { "thumbnail": thumbnail } },
            "metadata": { "tileMetadataRenderer": {
                "title": { "runs": [{ "text": "Liked Music" }] },
                "lines": [line(json!({ "simpleText": "Auto playlist \u{2022} 5 songs" }))],
            } },
        } },
        { "tileRenderer": {
            "contentId": "P5hasfXdq0c",
            "contentType": "TILE_CONTENT_TYPE_VIDEO",
            "header": { "tileHeaderRenderer": { "thumbnailOverlays": [
                { "thumbnailOverlayTimeStatusRenderer": { "text": { "simpleText": "2:31" } } },
            ] } },
            "metadata": { "tileMetadataRenderer": {
                "title": { "simpleText": "chrome hearts" },
                "lines": [line(json!({ "runs": [{
                    "text": "kai angel",
                    "navigationEndpoint": { "browseEndpoint": { "browseId": "UC0CiS13gPRytHV77E7SWYrg" } },
                }] }))],
            } },
        } },
        { "tileRenderer": {
            "contentId": "qf7dgFr0PEs",
            "contentType": "TILE_CONTENT_TYPE_VIDEO",
            "header": { "trackTileHeaderRenderer": {
                "title": { "simpleText": "01" },
                "duration": { "simpleText": "1:04" },
                "thumbnail": thumbnail,
            } },
            "onLongPressCommand": { "showMenuCommand": { "subtitle": { "simpleText": "17 SEVENTEEN - Topic" } } },
        } },
    ] } } })
}

#[test]
fn maps_playlist_video_and_album_track_tiles() {
    let body = tile_body();
    let playlist = to_release(parse_tiles(&body, TileKind::Playlist).remove(0));
    assert_eq!(
        (playlist.id.as_str(), playlist.title.as_str()),
        ("LM", "Liked Music")
    );
    assert_eq!(playlist.track_count, Some(5));
    assert_eq!(
        playlist.cover.unwrap().url,
        "https://yt3.googleusercontent.com/art=w512-h512-l90-rj"
    );

    let (tracks, next) = liked_page(&body);
    assert_eq!(next, None);
    assert_eq!(tracks.len(), 2);
    assert_eq!(
        (tracks[0].id.as_str(), tracks[0].duration_ms),
        ("P5hasfXdq0c", 151_000)
    );
    assert_eq!(tracks[0].artists[0].name, "kai angel");
    assert_eq!(tracks[0].artist_id(), Some("UC0CiS13gPRytHV77E7SWYrg"));
    assert!(tracks[0].cover_url().contains("/vi/P5hasfXdq0c/"));
    assert_eq!(
        (tracks[1].title.as_str(), tracks[1].duration_ms),
        ("01", 64_000)
    );
    assert_eq!(tracks[1].artists_line(), "17 SEVENTEEN");
}

#[test]
fn playlist_author_skips_labels_counts_and_years() {
    let byline = |texts: &[&str]| {
        let items: Vec<_> = texts
            .iter()
            .map(|t| json!({ "lineItemRenderer": { "text": { "simpleText": t } } }))
            .collect();
        json!({ "bylines": [{ "lineRenderer": { "items": items } }] })
    };
    let dot = "\u{2022}";
    let author = |texts: &[&str]| playlist_author(&byline(texts));
    assert_eq!(
        author(&["Auto playlist", dot, "whiteheartemoji", dot, "23 songs"]).as_deref(),
        Some("whiteheartemoji")
    );
    assert_eq!(
        author(&["17 SEVENTEEN", dot, "2 songs", dot, "2026"]).as_deref(),
        Some("17 SEVENTEEN")
    );
    assert_eq!(author(&["Playlist", dot, "5 songs"]), None);
    assert!(is_personal_system_playlist("VLlm") && !is_personal_system_playlist("PLabc"));
}

fn video(index: usize) -> Value {
    json!({ "tileRenderer": {
        "contentType": "TILE_CONTENT_TYPE_VIDEO",
        "contentId": format!("video{index}"),
        "metadata": { "tileMetadataRenderer": { "title": { "simpleText": format!("Song {index}") } } },
    } })
}

async fn load(total: usize, max_pages: usize, calls: &Cell<usize>) -> Vec<Tile> {
    browse_tiles("VLLM", TileKind::Video, max_pages, |body| {
        calls.set(calls.get() + 1);
        let start: usize = body["continuation"]
            .as_str()
            .map_or(0, |t| t.parse().unwrap());
        let end = (start + 15).min(total);
        let mut page = json!({ "contents": (start..end).map(video).collect::<Vec<_>>() });
        if end < total {
            page["continuations"] =
                json!([{ "nextContinuationData": { "continuation": end.to_string() } }]);
        }
        async move { Ok(page) }
    })
    .await
    .unwrap()
    .1
}

#[tokio::test]
async fn follows_every_page_up_to_the_limit() {
    let calls = Cell::new(0);
    let tiles = load(1677, 500, &calls).await;
    assert_eq!((tiles.len(), calls.get()), (1677, 112));
    assert_eq!(tiles.last().unwrap().id, "video1676");
    calls.set(0);
    assert_eq!((load(1677, 50, &calls).await.len(), calls.get()), (750, 50));
}

#[tokio::test]
async fn stops_when_a_page_brings_nothing_new() {
    let calls = Cell::new(0);
    let (_, tiles) = browse_tiles("VLLM", TileKind::Video, 500, |_| {
        calls.set(calls.get() + 1);
        let page = json!({
            "contents": [video(0)],
            "continuations": [{ "nextContinuationData": { "continuation": "same" } }],
        });
        async move { Ok(page) }
    })
    .await
    .unwrap();
    assert_eq!((tiles.len(), calls.get()), (1, 2));
}

struct Mock {
    calls: Mutex<Vec<(String, Value)>>,
    answers: Mutex<VecDeque<Result<Value>>>,
}

impl Mock {
    fn new(answers: impl IntoIterator<Item = Result<Value>>) -> Self {
        Self {
            calls: Mutex::new(Vec::new()),
            answers: Mutex::new(answers.into_iter().collect()),
        }
    }

    fn calls(&self) -> Vec<(String, Value)> {
        self.calls.lock().unwrap().clone()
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
            .unwrap_or(Err(Error::NotFound))
    }
}

fn playlist_row(video_id: &str, set_video_id: Option<&str>) -> Value {
    let mut data = json!({ "videoId": video_id });
    if let Some(set_video_id) = set_video_id {
        data["setVideoId"] = json!(set_video_id);
    }
    json!({ "musicResponsiveListItemRenderer": {
        "playlistItemData": data,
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

fn unplayable(error: Error) -> String {
    match error {
        Error::Unplayable(message) => message,
        other => panic!("expected Unplayable, got {other:?}"),
    }
}

#[tokio::test]
async fn likes_and_unlikes_with_confirmed_answers() {
    for (answer, liked, endpoint) in [
        (json!({ "status": "STATUS_SUCCEEDED" }), true, "like/like"),
        (json!({ "responseContext": {} }), false, "like/removelike"),
    ] {
        let mock = Mock::new([Ok(answer)]);
        web::set_song_liked_with(&mock, " AAAAAAAAAAA ", liked)
            .await
            .unwrap();
        let calls = mock.calls();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0, endpoint);
        assert_eq!(
            calls[0].1,
            json!({ "target": { "videoId": "AAAAAAAAAAA" } })
        );
    }
}

#[tokio::test]
async fn rejects_failed_or_unconfirmed_likes() {
    for (answer, expected) in [
        (json!({ "error": {} }), "rejected"),
        (json!({ "status": "STATUS_FAILED" }), "did not confirm"),
        (json!({}), "no confirmation"),
    ] {
        let mock = Mock::new([Ok(answer)]);
        let error = web::set_song_liked_with(&mock, "AAAAAAAAAAA", true)
            .await
            .unwrap_err();
        assert!(unplayable(error).contains(expected));
    }
    let mock = Mock::new([Err(Error::SignInRequired)]);
    assert_eq!(
        web::set_song_liked_with(&mock, "AAAAAAAAAAA", true).await,
        Err(Error::SignInRequired)
    );
}

#[tokio::test]
async fn adding_a_track_already_in_the_playlist_is_rejected() {
    let mock = Mock::new([Ok(playlist_body(vec![playlist_row(
        "AAAAAAAAAAA",
        Some("ITEM_1"),
    )]))]);
    let error = web::edit_playlist_with(&mock, "VLPLx", "AAAAAAAAAAA", None, true)
        .await
        .unwrap_err();
    assert!(unplayable(error).contains("already in"));
    let calls = mock.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0, "browse");
    assert_eq!(calls[0].1["browseId"], "VLPLx");
}

#[tokio::test]
async fn adds_a_track_to_a_playlist() {
    let mock = Mock::new([
        Ok(playlist_body(vec![playlist_row(
            "BBBBBBBBBBB",
            Some("ITEM_1"),
        )])),
        Ok(json!({ "playlistEditResults": [{
            "playlistEditVideoAddedResultData": { "videoId": "AAAAAAAAAAA" }
        }] })),
    ]);
    web::edit_playlist_with(&mock, " VLPLx ", "AAAAAAAAAAA", None, true)
        .await
        .unwrap();
    let calls = mock.calls();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0].0, "browse");
    assert_eq!(calls[0].1["browseId"], "VLPLx");
    assert_eq!(calls[1].0, "browse/edit_playlist");
    assert_eq!(
        calls[1].1,
        json!({
            "playlistId": "PLx",
            "actions": [{ "action": "ACTION_ADD_VIDEO", "addedVideoId": "AAAAAAAAAAA" }]
        })
    );
}

#[tokio::test]
async fn removing_requires_the_playlist_entry_id() {
    for set_video_id in [None, Some("   ")] {
        let mock = Mock::new([]);
        let error = web::edit_playlist_with(&mock, "PLx", "AAAAAAAAAAA", set_video_id, false)
            .await
            .unwrap_err();
        assert!(unplayable(error).contains("entry ID"));
        assert!(mock.calls().is_empty());
    }
}

#[tokio::test]
async fn removing_rejects_a_changed_playlist_item() {
    for rows in [
        vec![playlist_row("AAAAAAAAAAA", Some("OTHER"))],
        vec![playlist_row("BBBBBBBBBBB", Some("ITEM_1"))],
    ] {
        let mock = Mock::new([Ok(playlist_body(rows))]);
        let error = web::edit_playlist_with(&mock, "PLx", "AAAAAAAAAAA", Some("ITEM_1"), false)
            .await
            .unwrap_err();
        assert!(unplayable(error).contains("changed"));
        let calls = mock.calls();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0, "browse");
    }
}

#[tokio::test]
async fn removes_a_track_by_its_playlist_entry_id() {
    let mock = Mock::new([
        Ok(playlist_body(vec![
            playlist_row("AAAAAAAAAAA", Some("ITEM_1")),
            playlist_row("AAAAAAAAAAA", Some("ITEM_2")),
        ])),
        Ok(json!({ "status": "STATUS_SUCCEEDED" })),
    ]);
    web::edit_playlist_with(&mock, "PLx", "AAAAAAAAAAA", Some(" ITEM_2 "), false)
        .await
        .unwrap();
    let calls = mock.calls();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[1].0, "browse/edit_playlist");
    assert_eq!(
        calls[1].1,
        json!({
            "playlistId": "PLx",
            "actions": [{
                "action": "ACTION_REMOVE_VIDEO",
                "setVideoId": "ITEM_2",
                "removedVideoId": "AAAAAAAAAAA"
            }]
        })
    );
}

#[tokio::test]
async fn playlist_edits_require_confirmation() {
    for answer in [
        json!({ "status": "STATUS_SUCCEEDED" }),
        json!({ "playlistEditResults": [{
            "playlistEditVideoAddedResultData": { "videoId": "AAAAAAAAAAA" }
        }] }),
        json!({ "playlistEditResults": [{ "status": "STATUS_SUCCEEDED" }] }),
    ] {
        let mock = Mock::new([Ok(playlist_body(vec![])), Ok(answer)]);
        web::edit_playlist_with(&mock, "PLx", "AAAAAAAAAAA", None, true)
            .await
            .unwrap();
    }
    for answer in [
        json!({ "status": "STATUS_FAILED" }),
        json!({ "playlistEditResults": [] }),
        json!({ "playlistEditResults": [{ "error": {} }] }),
        json!({ "playlistEditResults": [{ "status": "STATUS_FAILED" }] }),
        json!({}),
    ] {
        let mock = Mock::new([Ok(playlist_body(vec![])), Ok(answer)]);
        let error = web::edit_playlist_with(&mock, "PLx", "AAAAAAAAAAA", None, true)
            .await
            .unwrap_err();
        assert!(matches!(error, Error::Unplayable(_)), "{error:?}");
    }
}

#[tokio::test]
async fn validates_video_and_playlist_ids() {
    for video_id in ["", "short", "AAAAAAAAAA!", "AAAAAAAAAAAA", "AAAAAAAAAA "] {
        let mock = Mock::new([]);
        let error = web::set_song_liked_with(&mock, video_id, true)
            .await
            .unwrap_err();
        assert!(
            matches!(error, Error::Unplayable(_)),
            "{video_id}: {error:?}"
        );
        assert!(mock.calls().is_empty());
    }
    let long = "a".repeat(129);
    for playlist_id in ["", "   ", "VL", "PL!", "PL x", long.as_str()] {
        let mock = Mock::new([]);
        let error = web::edit_playlist_with(&mock, playlist_id, "AAAAAAAAAAA", None, true)
            .await
            .unwrap_err();
        assert!(
            matches!(error, Error::Unplayable(_)),
            "{playlist_id}: {error:?}"
        );
        assert!(mock.calls().is_empty());
    }
    let mock = Mock::new([Ok(json!({ "status": "STATUS_SUCCEEDED" }))]);
    web::set_song_liked_with(&mock, "A-B_cD12345", true)
        .await
        .unwrap();
    assert_eq!(mock.calls().len(), 1);

    let id = "a".repeat(128);
    let mock = Mock::new([
        Ok(playlist_body(vec![])),
        Ok(json!({ "status": "STATUS_SUCCEEDED" })),
    ]);
    web::edit_playlist_with(&mock, &id, "AAAAAAAAAAA", None, true)
        .await
        .unwrap();
    assert_eq!(mock.calls()[0].1["browseId"], format!("VL{id}"));
}

#[tokio::test]
async fn mutations_need_a_web_session() {
    assert_eq!(
        set_song_liked("AAAAAAAAAAA", true).await,
        Err(Error::SignInRequired)
    );
    assert_eq!(
        edit_playlist("PLx", "AAAAAAAAAAA", None, true).await,
        Err(Error::SignInRequired)
    );
}
