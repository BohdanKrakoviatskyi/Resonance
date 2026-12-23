//! Ports of `packages/ytmusic/test/{catalog,continuation,channelUploads,search}.test.ts`,
//! and live checks against YouTube (`cargo test -- --ignored`).

use parking_lot::Mutex;
use serde_json::{Value, json};

use super::{
    catalog::{artist_with, radio_from, track_with, tracks_with},
    channel_uploads::{channel_id_of_artist, map_channel_uploads},
    collections::{browse_tracks_with, more_tracks_with, playlist_with},
    continuation::extract_continuation_token,
    ranking::{is_junk_video, matches_query_well},
    search::search_catalog,
    shelves::{charts_with, home_with},
    transport::Transport,
    *,
};
use crate::{
    innertube::{Error, Result, mappers::tests::fixture, profiles::Profile},
    models::{ReleaseType, SearchResult, SearchType, Track, TrackArtist},
};

struct Fake<F> {
    answer: F,
    calls: Mutex<Vec<(String, Value)>>,
}

fn fake<F: Fn(&str, &Value) -> Result<Value> + Sync>(answer: F) -> Fake<F> {
    Fake {
        answer,
        calls: Mutex::new(Vec::new()),
    }
}

impl<F: Fn(&str, &Value) -> Result<Value> + Sync> Transport for Fake<F> {
    async fn send(
        &self,
        _profile: &'static Profile,
        endpoint: &str,
        body: Value,
        _query: &str,
    ) -> Result<Value> {
        self.calls.lock().push((endpoint.to_owned(), body.clone()));
        (self.answer)(endpoint, &body)
    }
}

fn link(browse_id: &str, page_type: &str) -> Value {
    json!({ "browseEndpoint": { "browseId": browse_id, "browseEndpointContextSupportedConfigs": {
        "browseEndpointContextMusicConfig": { "pageType": page_type } } } })
}

fn weeknd() -> Value {
    json!({ "text": "The Weeknd", "navigationEndpoint": link("UCweeknd", "MUSIC_PAGE_TYPE_ARTIST") })
}

fn panel(video_id: &str, title: &str, selected: bool) -> Value {
    json!({ "playlistPanelVideoRenderer": {
        "videoId": video_id, "selected": selected,
        "title": { "runs": [{ "text": title }] },
        "longBylineText": { "runs": [weeknd(), { "text": " • " }, { "text": "2020" }] },
        "lengthText": { "runs": [{ "text": "3:20" }] } } })
}

fn next(items: Vec<Value>) -> Value {
    json!({ "contents": { "singleColumnMusicWatchNextResultsRenderer": { "tabbedRenderer": {
        "watchNextTabbedResultsRenderer": { "tabs": [ { "tabRenderer": { "content": {
            "musicQueueRenderer": { "content": { "playlistPanelRenderer": { "contents": items } } } } } } ] } } } } })
}

fn song(video_id: &str, title: &str) -> Value {
    let column = |runs: Value| json!({ "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": runs } } });
    json!({ "musicResponsiveListItemRenderer": {
        "playlistItemData": { "videoId": video_id },
        "flexColumns": [column(json!([{ "text": title }])), column(json!([weeknd(), { "text": "3:20" }]))] } })
}

fn search_page(rows: Vec<Value>) -> Value {
    json!({ "contents": { "tabbedSearchResultsRenderer": { "tabs": [ { "tabRenderer": { "content": {
        "sectionListRenderer": { "contents": [ { "musicShelfRenderer": { "contents": rows } } ] } } } } ] } } })
}

fn titles(tracks: &[Track]) -> Vec<&str> {
    tracks.iter().map(|t| t.title.as_str()).collect()
}

#[tokio::test]
async fn reads_many_tracks_50_per_request() {
    let transport = fake(|_, body| {
        let ids = body["videoIds"].as_array().unwrap();
        let datas: Vec<Value> = ids
            .iter()
            .enumerate()
            .map(|(index, id)| {
                let id = id.as_str().unwrap();
                let row = panel(id, &format!("song {id}"), false);
                if index == 0 {
                    json!({ "content": { "playlistPanelVideoWrapperRenderer": { "primaryRenderer": row } } })
                } else {
                    json!({ "content": row })
                }
            })
            .collect();
        Ok(json!({ "queueDatas": datas }))
    });
    let ids: Vec<String> = (0..51).map(|i| format!("id{i}")).collect();
    let mut asked = ids.clone();
    asked.push("id0".into());
    let tracks = tracks_with(&transport, &asked).await.unwrap();
    assert_eq!(transport.calls.lock().len(), 2);
    assert_eq!(transport.calls.lock()[0].0, "music/get_queue");
    assert_eq!(
        tracks.iter().map(|t| &t.id).collect::<Vec<_>>(),
        ids.iter().collect::<Vec<_>>()
    );
    assert_eq!(tracks[0].title, "song id0");
    assert_eq!(tracks[0].artists[0].id.as_deref(), Some("UCweeknd"));
    assert_eq!(tracks[0].duration_ms, 200_000);

    let failing = fake(|endpoint, _| Err(Error::http(endpoint, 500)));
    assert!(tracks_with(&failing, &ids[..1]).await.unwrap().is_empty());
}

#[tokio::test]
async fn builds_radio_from_the_queue() {
    let transport = fake(|_, _| {
        Ok(next(vec![
            panel("aaaaaaaaaaa", "Seed", false),
            panel("bbbbbbbbbbb", "One", false),
            panel("ccccccccccc", "Two", false),
            panel("bbbbbbbbbbb", "One again", false),
            panel("ddddddddddd", "Three", false),
        ]))
    });
    let radio = radio_from(&transport, "aaaaaaaaaaa", 3).await.unwrap();
    assert_eq!(titles(&radio), ["One", "Two", "Three"]);
    let (endpoint, body) = transport.calls.lock()[0].clone();
    assert_eq!(endpoint, "next");
    assert_eq!(body["playlistId"], "RDAMVMaaaaaaaaaaa");
    assert_eq!(body["isAudioOnly"], true);
}

#[tokio::test]
async fn resolves_track_details_from_the_selected_row() {
    let transport = fake(|_, _| {
        Ok(next(vec![
            panel("xxxxxxxxxxx", "Other", false),
            panel("aaaaaaaaaaa", "Blinding Lights", true),
        ]))
    });
    let track = track_with(&transport, "aaaaaaaaaaa").await.unwrap();
    assert_eq!(track.title, "Blinding Lights");
    assert_eq!(track.release_date.as_deref(), Some("2020"));
}

#[tokio::test]
async fn ranks_matching_studio_tracks_first_and_fails_when_all_fail() {
    let transport = fake(|_, body| {
        let songs = body["params"]
            .as_str()
            .is_some_and(|p| p.starts_with("EgWKAQIIA"));
        Ok(search_page(if songs {
            vec![
                song("unrelated01", "Save Your Tears"),
                song("blinding001", "Blinding Lights"),
            ]
        } else {
            Vec::new()
        }))
    });
    let results = search_catalog(&transport, "weeknd blinding lights", SearchType::Track)
        .await
        .unwrap();
    let ids: Vec<_> = results
        .iter()
        .filter_map(|r| match r {
            SearchResult::Track(t) => Some(t.id.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(ids, ["blinding001", "unrelated01"]);

    let blocked = fake(|endpoint, _| Err(Error::http(endpoint, 429)));
    let error = search_catalog(&blocked, "anything", SearchType::All).await;
    assert_eq!(error, Err(Error::http("search", 429)));
}

#[tokio::test]
async fn lists_every_release_from_the_discography_pages() {
    let release = |id: &str, title: &str, kind: &str| {
        json!({ "musicTwoRowItemRenderer": {
            "title": { "runs": [{ "text": title, "navigationEndpoint": link(id, "MUSIC_PAGE_TYPE_ALBUM") }] },
            "subtitle": { "runs": [{ "text": kind }, { "text": " • " }, { "text": "2020" }] } } })
    };
    let carousel = |title: &str, params: &str, items: Value| {
        let mut endpoint = link("MPADUCweeknd", "MUSIC_PAGE_TYPE_ARTIST_DISCOGRAPHY");
        endpoint["browseEndpoint"]["params"] = params.into();
        json!({ "musicCarouselShelfRenderer": { "header": { "musicCarouselShelfBasicHeaderRenderer": {
            "title": { "runs": [{ "text": title, "navigationEndpoint": endpoint }] } } }, "contents": items } })
    };
    let transport = fake(|_, body| {
        let discography = body["browseId"] == "MPADUCweeknd";
        Ok(match (discography, body["params"].as_str()) {
            (true, Some("albums")) => json!({ "contents": { "gridRenderer": { "items": [
                release("MPREb_a1", "After Hours", "Album"),
                release("MPREb_a2", "Starboy", "Album"),
                release("MPREb_a3", "Trilogy", "Album")] } } }),
            (true, _) => json!({ "contents": { "gridRenderer": { "items": [
                release("MPREb_s1", "Blinding Lights", "Single"),
                release("MPREb_s2", "My Dear Melancholy,", "EP")] } } }),
            _ => json!({
                "header": { "musicImmersiveHeaderRenderer": { "title": { "runs": [{ "text": "The Weeknd" }] } } },
                "contents": { "rows": [
                    song("aaaaaaaaaaa", "One"),
                    carousel("Albums", "albums", json!([release("MPREb_a1", "After Hours", "Album")])),
                    carousel("Singles & EPs", "singles", json!([release("MPREb_s1", "Blinding Lights", "Single")])),
                ] } }),
        })
    });
    let artist = artist_with(&transport, "UCweeknd").await.unwrap();
    let albums: Vec<_> = artist.albums.iter().map(|a| a.title.as_str()).collect();
    assert_eq!(albums, ["After Hours", "Starboy", "Trilogy"]);
    let kinds: Vec<_> = artist.singles.iter().map(|s| s.release_type).collect();
    assert_eq!(kinds, [ReleaseType::Single, ReleaseType::Ep]);
    assert_eq!(transport.calls.lock().len(), 3);
}

#[tokio::test]
async fn prefixes_bare_playlist_ids_with_vl() {
    let transport = fake(|_, _| {
        Ok(json!({
            "header": { "musicResponsiveHeaderRenderer": { "title": { "runs": [{ "text": "Mix" }] } } },
            "contents": { "rows": [song("aaaaaaaaaaa", "One")] } }))
    });
    let playlist = playlist_with(&transport, "PLabc").await.unwrap();
    assert_eq!(transport.calls.lock()[0].1["browseId"], "VLPLabc");
    assert_eq!(
        (playlist.id.as_str(), playlist.title.as_str()),
        ("PLabc", "Mix")
    );
    assert_eq!(playlist.tracks[0].id, "aaaaaaaaaaa");
    assert_eq!(playlist.continuation, None);
}

#[tokio::test]
async fn follows_a_generic_shelf_continuation() {
    let transport = fake(|_, _| {
        Ok(json!({
            "header": { "musicResponsiveHeaderRenderer": { "title": { "runs": [{ "text": "Liked" }] } } },
            "contents": { "musicShelfRenderer": {
                "contents": [song("aaaaaaaaaaa", "One")],
                "continuations": [{ "nextContinuationData": { "continuation": "after" } }]
            } }
        }))
    });
    let playlist = playlist_with(&transport, "FEmusic_liked_videos").await.unwrap();
    assert_eq!(playlist.continuation.as_deref(), Some("after"));
}

#[tokio::test]
async fn a_complete_playlist_ignores_the_section_suggestions_token() {
    let transport = fake(|_, _| {
        Ok(json!({
            "header": { "musicResponsiveHeaderRenderer": { "title": { "runs": [{ "text": "Mix" }] } } },
            "contents": {
                "twoColumnBrowseResultsRenderer": {
                    "secondaryContents": {
                        "sectionListRenderer": {
                            "continuations": [{ "nextContinuationData": { "continuation": "suggestions" } }]
                        }
                    }
                }
            },
            "musicPlaylistShelfRenderer": {
                "contents": [song("aaaaaaaaaaa", "One")]
            }
        }))
    });
    let playlist = playlist_with(&transport, "PLx").await.unwrap();
    assert_eq!(playlist.continuation, None);
}

#[tokio::test]
async fn reads_tracks_from_a_headerless_browse_shelf() {
    let transport = fake(|_, body| {
        assert_eq!(body["browseId"], "FEmusic_liked_videos");
        Ok(json!({ "contents": { "musicShelfRenderer": {
            "contents": [song("aaaaaaaaaaa", "One")]
        } } }))
    });
    let (tracks, next) = browse_tracks_with(&transport, "FEmusic_liked_videos").await.unwrap();
    assert_eq!(titles(&tracks), ["One"]);
    assert_eq!(next, None);
}

#[tokio::test]
async fn pages_a_recorded_playlist() {
    let transport = fake(|_, body| {
        Ok(fixture(if body.get("continuation").is_some() {
            "playlist-continuation"
        } else {
            "playlist"
        }))
    });
    let playlist = playlist_with(&transport, "PLx").await.unwrap();
    assert!(!playlist.tracks.is_empty());
    let token = playlist.continuation.unwrap();
    let (tracks, after) = more_tracks_with(&transport, &token).await.unwrap();
    assert!(!tracks.is_empty());
    assert_ne!(after.as_deref(), Some(token.as_str()));

    let old = fake(|_, _| {
        Ok(
            json!({ "continuationContents": { "musicPlaylistShelfContinuation": {
            "contents": [song("aaaaaaaaaaa", "One")],
            "continuations": [{ "nextContinuationData": { "continuation": "after" } }] } } }),
        )
    });
    let (tracks, after) = more_tracks_with(&old, "token").await.unwrap();
    assert_eq!(
        (titles(&tracks), after.as_deref()),
        (vec!["One"], Some("after"))
    );
}

#[tokio::test]
async fn reads_a_recorded_album_by_both_ids() {
    let transport = fake(|_, body| {
        Ok(fixture(if body["browseId"] == "VLOLAK5uy_x" {
            "album-olak"
        } else {
            "album"
        }))
    });
    let album = super::collections::album_with(&transport, "OLAK5uy_x")
        .await
        .unwrap();
    assert!(album.id.starts_with("MPREb_"));
    assert!(!album.tracks.is_empty() && album.cover.is_some());
    assert!(
        album
            .tracks
            .iter()
            .all(|t| t.album.is_some() && !t.unavailable)
    );
}

#[tokio::test]
async fn follows_the_home_continuation_at_most_three_times() {
    let shelf = |title: &str| {
        json!({ "musicCarouselShelfRenderer": {
            "header": { "musicCarouselShelfBasicHeaderRenderer": { "title": { "runs": [{ "text": title }] } } },
            "contents": [song("aaaaaaaaaaa", "One")] } })
    };
    let count = Mutex::new(0);
    let transport = fake(|_, body| {
        let mut count = count.lock();
        *count += 1;
        let list = json!({ "contents": [shelf(&format!("row {count}"))],
            "continuations": [{ "nextContinuationData": { "continuation": format!("t{count}") } }] });
        Ok(if body.get("continuation").is_some() {
            json!({ "continuationContents": { "sectionListContinuation": list } })
        } else {
            json!({ "contents": { "sectionListRenderer": list } })
        })
    });
    let shelves = home_with(&transport).await.unwrap();
    assert_eq!(shelves.len(), 4);
    assert_eq!(shelves[3].title, "row 4");
    assert_eq!(charts_with(&transport).await.unwrap().len(), 1);
}

#[test]
fn finds_continuation_tokens_in_several_shapes() {
    let item = json!({ "continuationItemRenderer": {
        "continuationEndpoint": { "continuationCommand": { "token": " a " } } } });
    assert_eq!(
        extract_continuation_token(&json!({ "contents": [item] })).as_deref(),
        Some("a")
    );
    assert_eq!(
        extract_continuation_token(
            &json!({ "x": { "nextContinuationData": { "continuation": "b" } } })
        )
        .as_deref(),
        Some("b")
    );
    assert_eq!(extract_continuation_token(&json!({})), None);
}

#[test]
fn maps_channel_uploads() {
    let artist = TrackArtist {
        id: Some("UCN7668OKiM_Wkq5Uf2tPozw".into()),
        name: "shadowraze best".into(),
    };
    let body = json!({ "header": { "musicImmersiveHeaderRenderer": { "subscriptionButton": {
        "subscribeButtonRenderer": { "channelId": "UCr-EPKkR9kIDJL0yNkF90Ug" } } } } });
    let id = artist.id.as_deref().unwrap();
    assert_eq!(
        channel_id_of_artist(id, &body).as_deref(),
        Some("UCr-EPKkR9kIDJL0yNkF90Ug")
    );
    assert_eq!(channel_id_of_artist(id, &json!({})).as_deref(), Some(id));
    assert_eq!(channel_id_of_artist("MPLAUCxyz", &json!({})), None);

    let lockup = |id: &str, title: &str, duration: &str| {
        json!({ "lockupViewModel": { "contentId": id, "contentType": "LOCKUP_CONTENT_TYPE_VIDEO",
            "contentImage": { "thumbnailViewModel": { "overlays": [ { "thumbnailBottomOverlayViewModel": {
                "badges": [ { "thumbnailBadgeViewModel": { "text": duration } } ] } } ] } },
            "metadata": { "lockupMetadataViewModel": { "title": { "content": title } } } } })
    };
    let body = json!({ "contents": [
        lockup("PhkYvRQBgzc", "ASTRAL STEP", "2:01"),
        lockup("PhkYvRQBgzc", "ASTRAL STEP", "2:01"),
        lockup("Abc123xyz00", "ASTRAL STEP (FULL)", "1:02:03"),
        { "lockupViewModel": { "contentId": "PLx", "contentType": "LOCKUP_CONTENT_TYPE_PLAYLIST",
            "metadata": { "lockupMetadataViewModel": { "title": { "content": "Mix" } } } } },
    ] });
    let tracks = map_channel_uploads(&body, &artist);
    assert_eq!(titles(&tracks), ["ASTRAL STEP", "ASTRAL STEP (FULL)"]);
    assert_eq!(tracks[0].duration_ms, 121_000);
    assert_eq!(tracks[1].duration_ms, 3_723_000);
    assert_eq!(tracks[0].artists, [artist]);
}

#[test]
fn filters_junk_and_requires_query_tokens() {
    assert!(is_junk_video("Blinding Lights REACTION", "blinding lights"));
    assert!(is_junk_video(
        "Blinding Lights (slowed + reverb)",
        "blinding lights"
    ));
    assert!(!is_junk_video(
        "Blinding Lights (slowed + reverb)",
        "blinding lights slowed"
    ));
    let query = "the weeknd blinding lights";
    assert!(matches_query_well(
        query,
        "Blinding Lights",
        &["The Weeknd"]
    ));
    assert!(!matches_query_well(
        query,
        "Save Your Tears",
        &["The Weeknd"]
    ));
}

#[test]
fn drops_repeated_recordings_but_keeps_other_versions() {
    let track = |id: &str, title: &str, artist: &str, duration_ms: u64| {
        SearchResult::Track(Track {
            id: id.into(),
            title: title.into(),
            artists: vec![TrackArtist {
                id: None,
                name: artist.into(),
            }],
            duration_ms,
            ..Track::default()
        })
    };
    let kept = without_repeated_recordings(vec![
        track("a", "Blinding Lights", "The Weeknd", 200_000),
        track(
            "b",
            "The Weeknd - Blinding Lights (Official Audio)",
            "TheWeekndVEVO",
            203_000,
        ),
        track("c", "Blinding Lights (Remix)", "The Weeknd", 200_000),
        track("d", "Blinding Lights", "The Weeknd", 262_000),
        track("e", "Кино - Группа крови", "Кино", 285_000),
        track("f", "Группа крови", "Виктор Цой", 286_000),
    ]);
    let ids: Vec<_> = kept
        .iter()
        .filter_map(|r| match r {
            SearchResult::Track(t) => Some(t.id.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(ids, ["a", "c", "d", "e"]);
}

/// Every public future can run on the network runtime.
#[test]
fn futures_are_send() {
    fn send<T: Send>(_: T) {}
    send(search("q", SearchType::All));
    send(suggestions("q"));
    send(track("x"));
    send(tracks(Vec::new()));
    send(radio("x"));
    send(album("x"));
    send(playlist("x"));
    send(more_tracks("x"));
    send(artist("x"));
    send(artist_image("x"));
    send(home());
    send(charts());
    send(crate::innertube::playlist::fetch_youtube_playlist("x"));
    send(crate::innertube::playlist::fetch_youtube_video_meta("x"));
}

mod live {
    use super::*;

    const WEEKND: &str = "UClYV6hHlupm_S_ObS1W-DYw";
    const LONG_PLAYLIST: &str = "PLMC9KNkIncKtPzgY-5rmhvj7fax8fdxoj";

    #[tokio::test]
    #[ignore = "network"]
    async fn search_every_kind_and_suggest() {
        crate::runtime::io(async {
            for kind in [
                SearchType::All,
                SearchType::Track,
                SearchType::Artist,
                SearchType::Album,
                SearchType::Playlist,
            ] {
                let results = search("daft punk", kind).await.unwrap();
                assert!(!results.is_empty(), "{kind:?}");
            }
            assert!(!suggestions("daft pu").await.unwrap().is_empty());
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    #[ignore = "network"]
    async fn artist_album_track_and_radio() {
        crate::runtime::io(async {
            let found = artist(WEEKND).await.unwrap();
            assert!(found.tracks.len() > 5, "{}", found.tracks.len());
            assert!(!found.albums.is_empty() && !found.singles.is_empty());
            assert!(found.monthly_listeners.is_some() && found.cover.is_some());
            assert!(artist_image(WEEKND).await.unwrap().is_some());

            let release = album(&found.albums[0].id).await.unwrap();
            assert!(!release.tracks.is_empty() && !release.artists.is_empty());

            let id = found.tracks[0].id.clone();
            assert_eq!(track(&id).await.unwrap().id, id);
            let mix = radio(&id).await.unwrap();
            assert!(mix.len() > 10, "{}", mix.len());
            let many = tracks(mix.iter().take(3).map(|t| t.id.clone()).collect())
                .await
                .unwrap();
            assert_eq!(many.len(), 3);
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    #[ignore = "network"]
    async fn playlist_with_continuation() {
        crate::runtime::io(async {
            let first = playlist(LONG_PLAYLIST).await.unwrap();
            assert!(!first.tracks.is_empty() && !first.title.is_empty());
            let token = first.continuation.expect("a long playlist");
            let (more, _) = more_tracks(&token).await.unwrap();
            assert!(!more.is_empty());
            assert_ne!(more[0].id, first.tracks[0].id);
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    #[ignore = "network"]
    async fn home_and_charts() {
        crate::runtime::io(async {
            let home = home().await.unwrap();
            for shelf in &home {
                println!("home: {} ({})", shelf.title, shelf.items.len());
            }
            assert!(home.len() > 2);
            let charts = charts().await.unwrap();
            for shelf in &charts {
                println!("charts: {} ({})", shelf.title, shelf.items.len());
            }
            assert!(!charts.is_empty());
        })
        .await
        .unwrap();
    }
}
