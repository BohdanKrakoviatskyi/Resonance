//! Ports of `packages/ytmusic/test/{plays,audioVariant,collection,track,search}.test.ts`.

use std::io::Read;

use serde_json::{Value, json};

use super::{
    artist::map_artist_details,
    audio_variant::*,
    collection::{
        map_album_details, map_browse_tracks, map_browse_tracks_occurrences, map_playlist_details,
        map_playlist_details_with, track_count_from,
    },
    plays::parse_play_count,
    queue::{get_queue_items, map_radio_track},
    search::{map_innertube_search_result, map_search_response},
    shelf::{map_shelf, map_two_row_item},
    track::{fallback_artists_from_runs, map_innertube_track},
};
use crate::models::{AudioVariant, SearchResult, Track, TrackArtist};

pub(crate) fn fixture(name: &str) -> Value {
    let path = format!(
        "{}/tests/fixtures/{name}.json.gz",
        env!("CARGO_MANIFEST_DIR")
    );
    let file = std::fs::File::open(&path).unwrap();
    let mut text = String::new();
    flate2::read::GzDecoder::new(file)
        .read_to_string(&mut text)
        .unwrap();
    serde_json::from_str(&text).unwrap()
}

fn tracks_of(results: Vec<SearchResult>) -> Vec<Track> {
    results
        .into_iter()
        .filter_map(|result| match result {
            SearchResult::Track(track) => Some(track),
            _ => None,
        })
        .collect()
}

fn credit(id: Option<&str>, name: &str) -> TrackArtist {
    TrackArtist {
        id: id.map(str::to_owned),
        name: name.to_owned(),
    }
}

#[test]
fn every_constant_pattern_compiles() {
    assert_eq!(
        crate::innertube::catalog::version_tags::VERSION_PATTERNS.len(),
        15
    );
    for source in crate::innertube::catalog::junk::JUNK_SOURCES {
        assert!(super::pattern(source).is_some(), "{source}");
    }
}

#[test]
fn reads_the_counts_youtube_music_writes() {
    for (text, count) in [
        ("1.6B plays", 1_600_000_000),
        ("884M views", 884_000_000),
        ("735K views", 735_000),
        ("1,234 plays", 1234),
        ("1 play", 1),
        ("3.7 billion plays", 3_700_000_000),
        ("54 million plays", 54_000_000),
    ] {
        assert_eq!(parse_play_count(text), Some(count), "{text}");
    }
    for text in [
        "The Weeknd",
        "2020",
        "3:20",
        "1.2M monthly audience",
        "Song",
    ] {
        assert_eq!(parse_play_count(text), None, "{text}");
    }
}

#[test]
fn puts_the_plays_on_top_songs_and_the_full_list() {
    let artist = map_artist_details("UClYV6hHlupm_S_ObS1W-DYw", &fixture("artist")).unwrap();
    let plays: Vec<_> = artist.tracks.iter().take(3).map(|t| t.plays).collect();
    assert_eq!(
        plays,
        [
            Some(1_600_000_000),
            Some(3_400_000_000),
            Some(4_100_000_000)
        ]
    );
    assert!(artist.verified && artist.cover.is_some());
    assert!(!artist.albums.is_empty() && !artist.singles.is_empty());

    let songs = map_browse_tracks(
        &fixture("artist-songs"),
        &[credit(Some("UClYV6hHlupm_S_ObS1W-DYw"), "The Weeknd")],
        false,
    );
    assert_eq!(songs[0].plays, Some(1_600_000_000));
    for track in &songs {
        assert!(track.plays.is_some());
        assert!(!track.artists_line().contains("plays"));
        assert!(!track.artists_line().contains("views"));
    }
}

#[test]
fn puts_the_plays_on_album_rows() {
    let album = map_album_details("MPREb_TH6Wut5eTMQ", &fixture("album")).unwrap();
    let plays: Vec<_> = album.tracks.iter().take(2).map(|t| t.plays).collect();
    assert_eq!(plays, [Some(54_000_000), Some(79_000_000)]);
}

#[test]
fn puts_plays_on_song_results_and_views_on_video_results() {
    let songs = tracks_of(map_search_response(&fixture("search-songs")));
    assert_eq!(songs[0].plays, Some(3_700_000_000));
    assert_eq!(songs[1].plays, Some(124_000_000));
    let videos = tracks_of(map_search_response(&fixture("search-videos")));
    let plays: Vec<_> = videos.iter().take(3).map(|t| t.plays).collect();
    assert_eq!(
        plays,
        [Some(1_000_000_000), Some(735_000), Some(884_000_000)]
    );
}

#[test]
fn puts_the_views_on_radio_tracks() {
    let queue = fixture("get-queue");
    let plays: Vec<_> = queue["queueDatas"]
        .as_array()
        .unwrap()
        .iter()
        .map(|data| map_radio_track(&data["content"]).and_then(|t| t.plays))
        .collect();
    assert_eq!(
        plays,
        [Some(1_000_000_000), Some(2_200_000_000), Some(884_000_000)]
    );
    let next = fixture("next");
    let first = map_radio_track(&get_queue_items(&next)[0]).unwrap();
    assert_eq!(first.plays, Some(1_000_000_000));
}

fn row(renderer: Value) -> Value {
    let mut base = json!({ "playlistItemData": { "videoId": "abcdefghijk" } });
    for part in renderer.as_array().cloned().unwrap_or(vec![renderer]) {
        base.as_object_mut()
            .unwrap()
            .extend(part.as_object().unwrap().clone());
    }
    json!({ "musicResponsiveListItemRenderer": base })
}

#[test]
fn tells_premium_unreleased_and_music_video_rows_apart() {
    let greyed =
        json!({ "musicItemRendererDisplayPolicy": "MUSIC_ITEM_RENDERER_DISPLAY_POLICY_GREY_OUT" });
    let play = json!({ "overlay": { "musicItemThumbnailOverlayRenderer": { "content": {
        "musicPlayButtonRenderer": { "playNavigationEndpoint": { "watchEndpoint": { "videoId": "abcdefghijk" } } } } } } });
    let menu = json!({ "menu": { "menuRenderer": { "items": [] } } });
    let icon = json!({ "overlay": { "musicItemThumbnailOverlayRenderer": { "content": {
        "musicPlayButtonRenderer": { "playIcon": { "iconType": "PLAY_ARROW" } } } } } });
    let not_out = row(json!([greyed, icon]));
    let premium = Some(AudioVariant::PremiumOnly);

    assert_eq!(audio_variant_of(&row(json!([greyed, play, menu]))), premium);
    assert_eq!(audio_variant_of(&row(json!([greyed, menu]))), premium);
    assert_eq!(audio_variant_of(&not_out), None);
    let video = json!({ "navigationEndpoint": { "watchEndpoint": { "videoId": "abcdefghijk",
        "watchEndpointMusicSupportedConfigs": { "watchEndpointMusicConfig": { "musicVideoType": "MUSIC_VIDEO_TYPE_OMV" } } } } });
    assert_eq!(
        audio_variant_of(&row(video)),
        Some(AudioVariant::MusicVideo)
    );
    assert_eq!(audio_variant_of(&row(json!({}))), None);

    let upsell = json!({ "flexColumns": [{ "text": { "runs": [{ "text": "Keep", "navigationEndpoint": {
        "showDialogCommand": { "panelLoadingStrategy": { "requestTemplate": { "panelId": "PApremium_upsell" } } } } }] } }] });
    assert!(is_premium_upsell_row(&row(json!([greyed, upsell]))));
    assert!(!is_premium_upsell_row(&not_out));
    assert!(!is_premium_upsell_row(&row(json!([upsell, play]))));

    assert!(is_unplayable_row(&not_out));
    for playable in [
        row(json!({})),
        row(json!([play, menu])),
        row(json!([greyed, menu])),
        row(json!([greyed, play])),
    ] {
        assert!(!is_unplayable_row(&playable));
    }
}

#[test]
fn reads_the_song_count_of_a_header() {
    let runs = |text: &str| json!({ "runs": [{ "text": text }] });
    let count = |text: &str| track_count_from(Some(&runs(text)));
    assert_eq!(count("4 songs • 15 minutes"), Some(4));
    assert_eq!(count("1 song • 3 minutes, 32 seconds"), Some(1));
    assert_eq!(count("1,204 tracks"), Some(1204));
    assert_eq!(count("12,345 views"), None);
    assert_eq!(track_count_from(None), None);
}

fn fallback(runs: &[Value]) -> Vec<TrackArtist> {
    fallback_artists_from_runs(&runs.iter().collect::<Vec<_>>())
}

fn text(value: &str) -> Value {
    json!({ "text": value })
}

fn link(browse_id: &str, page_type: &str) -> Value {
    json!({ "browseEndpoint": { "browseId": browse_id, "browseEndpointContextSupportedConfigs": {
        "browseEndpointContextMusicConfig": { "pageType": page_type } } } })
}

fn artist_run(name: &str, id: &str) -> Value {
    json!({ "text": name, "navigationEndpoint": link(id, "MUSIC_PAGE_TYPE_ARTIST") })
}

#[test]
fn reads_unlinked_artists_of_a_subtitle() {
    let dot = text(" • ");
    let runs = [
        text("Song"),
        dot.clone(),
        text("ROLDOZZZER"),
        dot.clone(),
        text("100 лет"),
        dot.clone(),
        text("2:43"),
    ];
    assert_eq!(fallback(&runs), [credit(None, "ROLDOZZZER")]);
    let several = [
        text("Song"),
        dot.clone(),
        text("VILLIAN, madk1d & Aarne"),
        dot.clone(),
        text("2:07"),
    ];
    let names: Vec<_> = fallback(&several).into_iter().map(|a| a.name).collect();
    assert_eq!(names, ["VILLIAN", "madk1d", "Aarne"]);
    let mixed = [
        text("Song"),
        dot.clone(),
        artist_run("VILLIAN", "UC123"),
        text(" & "),
        text("Aarne"),
        dot.clone(),
        text("2:07"),
    ];
    assert_eq!(
        fallback(&mixed),
        [credit(Some("UC123"), "VILLIAN"), credit(None, "Aarne")]
    );
    assert_eq!(fallback(&[text("2hollis")]), [credit(None, "2hollis")]);
    assert_eq!(
        fallback(&[text("Song"), dot, text("2:43")])[0].name,
        "Unknown Artist"
    );
}

fn column(runs: Value) -> Value {
    json!({ "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": runs } } })
}

#[test]
fn does_not_show_the_song_label_as_the_artist() {
    let row = json!({ "musicResponsiveListItemRenderer": { "flexColumns": [
        column(json!([{ "text": "YOU", "navigationEndpoint": { "watchEndpoint": { "videoId": "abc123" } } }])),
        column(json!([text("Song"), text(" • "), text("ROLDOZZZER"), text(" • "), text("1:33")])),
    ] } });
    let track = map_innertube_track(&row, &[]).unwrap();
    assert_eq!(track.artists, [credit(None, "ROLDOZZZER")]);
    assert_eq!(track.duration_ms, 93_000);
}

fn song_row() -> Value {
    json!({ "musicResponsiveListItemRenderer": {
        "playlistItemData": { "videoId": "4NRXx6U8ABQ" },
        "flexColumns": [
            column(json!([text("Blinding Lights")])),
            column(json!([
                artist_run("The Weeknd", "UClYV6hHlupm_S_ObS1W-DYw"), text(" • "),
                { "text": "After Hours", "navigationEndpoint": link("MPREb_x", "MUSIC_PAGE_TYPE_ALBUM") },
                text(" • "), text("3:21")
            ])),
        ],
        "thumbnail": { "musicThumbnailRenderer": { "thumbnail": { "thumbnails": [
            { "url": "https://lh3.googleusercontent.com/abc=w60-h60-l90-rj", "width": 60, "height": 60 } ] } } }
    } })
}

fn sections(contents: Value) -> Value {
    json!({ "contents": { "tabbedSearchResultsRenderer": { "tabs": [
        { "tabRenderer": { "content": { "sectionListRenderer": { "contents": contents } } } } ] } } })
}

#[test]
fn maps_cards_with_linked_and_plain_artists() {
    let card = json!({ "musicCardShelfRenderer": {
        "title": { "runs": [text("Smells Like Teen Spirit")] },
        "subtitle": { "runs": [text("Video"), text(" • "), artist_run("Nirvana", "UCn"), text(" • "), text("4:39")] },
        "onTap": { "watchEndpoint": { "videoId": "hTWKbfoikeg" } } } });
    let Some(SearchResult::Track(track)) = map_innertube_search_result(&card, &[]) else {
        panic!("a track");
    };
    assert_eq!(track.id, "hTWKbfoikeg");
    assert_eq!(track.artists, [credit(Some("UCn"), "Nirvana")]);
    assert_eq!((track.duration_ms, track.explicit), (279_000, false));

    let card = json!({ "musicCardShelfRenderer": {
        "title": { "runs": [text("In the End")] },
        "subtitle": { "runs": [text("Video"), text(" • "), text("Linkin Park"), text(" • "), text("3:39")] },
        "thumbnailOverlay": { "musicItemThumbnailOverlayRenderer": { "content": { "musicPlayButtonRenderer": {
            "playNavigationEndpoint": { "watchEndpoint": { "videoId": "eVTXPUF4Oz4" } } } } } } } });
    let Some(SearchResult::Track(track)) = map_innertube_search_result(&card, &[]) else {
        panic!("a track");
    };
    assert_eq!(track.artists, [credit(None, "Linkin Park")]);
    assert_eq!(track.duration_ms, 219_000);
}

#[test]
fn maps_song_and_artist_rows() {
    let Some(SearchResult::Track(track)) = map_innertube_search_result(&song_row(), &[]) else {
        panic!("a track");
    };
    assert_eq!(track.title, "Blinding Lights");
    assert_eq!(track.album.unwrap().title, "After Hours");
    assert_eq!(track.duration_ms, 201_000);
    let cover = track.cover.unwrap();
    assert_eq!(
        cover.url,
        "https://lh3.googleusercontent.com/abc=w512-h512-l90-rj"
    );
    assert_eq!((cover.width, cover.height), (Some(512), Some(512)));

    let artist = json!({ "musicResponsiveListItemRenderer": {
        "navigationEndpoint": link("UClY", "MUSIC_PAGE_TYPE_ARTIST"),
        "flexColumns": [column(json!([text("The Weeknd")]))] } });
    assert_eq!(
        map_innertube_search_result(&artist, &[]),
        Some(SearchResult::Artist {
            id: "UClY".into(),
            name: "The Weeknd".into(),
            cover: None
        })
    );
}

#[test]
fn gives_songs_inside_an_artist_card_its_artist_and_dedupes() {
    let card_song = json!({ "musicResponsiveListItemRenderer": { "flexColumns": [
        column(json!([{ "text": "ДИНАСТИЯ", "navigationEndpoint": { "watchEndpoint": { "videoId": "abc123DEF45" } } }])),
        column(json!([text("Song"), text(" • "), text("2:31")])),
    ] } });
    let response = sections(json!([
        { "musicCardShelfRenderer": {
            "title": { "runs": [artist_run("madk1d", "UCmadk1d")] },
            "subtitle": { "runs": [text("Artist")] },
            "contents": [card_song] } },
        { "musicShelfRenderer": { "contents": [song_row(), song_row()] } },
    ]));
    let tracks = tracks_of(map_search_response(&response));
    let ids: Vec<_> = tracks.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, ["abc123DEF45", "4NRXx6U8ABQ"]);
    assert_eq!(tracks[0].artists, [credit(Some("UCmadk1d"), "madk1d")]);
    assert_eq!(tracks[0].duration_ms, 151_000);
    assert_ne!(tracks[1].artists[0].id.as_deref(), Some("UCmadk1d"));
}

#[test]
fn maps_two_row_cards_and_shelves() {
    let two_row = |title: &str, subtitle: Value, endpoint: Value| {
        json!({ "musicTwoRowItemRenderer": { "title": { "runs": [text(title)] },
            "subtitle": { "runs": subtitle }, "navigationEndpoint": endpoint } })
    };
    let album = two_row(
        "Starboy",
        json!([
            text("Album"),
            text(" • "),
            artist_run("The Weeknd", "UC1"),
            text("2016")
        ]),
        link("MPREb_1", "MUSIC_PAGE_TYPE_ALBUM"),
    );
    assert!(matches!(
        map_two_row_item(&album),
        Some(SearchResult::Album { year: Some(2016), artists, .. }) if artists.len() == 1
    ));
    let video = two_row(
        "Live",
        json!([text("Band"), text(" • "), text("1M views")]),
        json!({ "watchEndpoint": { "videoId": "abcdefghijk" } }),
    );
    let section = json!({ "musicCarouselShelfRenderer": {
        "header": { "musicCarouselShelfBasicHeaderRenderer": { "title": { "runs": [text("Picks")] } } },
        "contents": [album, video, album] } });
    let shelf = map_shelf(&section).unwrap();
    assert_eq!(shelf.title, "Picks");
    assert_eq!(shelf.items.len(), 2);
    assert_eq!(
        map_shelf(&json!({ "musicTastebuilderShelfRenderer": {} })),
        None
    );
}

fn playlist_row(video_id: &str, set_video_id: Option<&str>) -> Value {
    let mut data = json!({ "videoId": video_id });
    if let Some(set_video_id) = set_video_id {
        data["setVideoId"] = json!(set_video_id);
    }
    json!({ "musicResponsiveListItemRenderer": {
        "playlistItemData": data,
        "flexColumns": [column(json!([text("Song")]))],
    } })
}

#[test]
fn reads_set_video_id_from_playlist_data_and_menu_actions() {
    let direct = playlist_row("AAAAAAAAAAA", Some("ITEM_1"));
    let track = map_innertube_track(&direct, &[]).unwrap();
    assert_eq!(track.set_video_id.as_deref(), Some("ITEM_1"));
    let encoded = serde_json::to_value(&track).unwrap();
    assert_eq!(encoded["setVideoId"], "ITEM_1");
    let decoded: Track = serde_json::from_value(encoded).unwrap();
    assert_eq!(decoded.set_video_id.as_deref(), Some("ITEM_1"));

    let menu = json!({ "musicResponsiveListItemRenderer": {
        "playlistItemData": { "videoId": "AAAAAAAAAAA" },
        "flexColumns": [column(json!([text("Song")]))],
        "menu": { "menuRenderer": { "items": [{
            "menuServiceItemRenderer": {
                "serviceEndpoint": { "playlistEditEndpoint": {
                    "actions": [{ "setVideoId": " ITEM_2 " }]
                } }
            }
        }] } },
    } });
    assert_eq!(
        map_innertube_track(&menu, &[])
            .unwrap()
            .set_video_id
            .as_deref(),
        Some("ITEM_2")
    );

    let nested = json!({ "musicResponsiveListItemRenderer": {
        "playlistItemData": { "videoId": "AAAAAAAAAAA" },
        "flexColumns": [column(json!([text("Song")]))],
        "menu": { "menuRenderer": { "items": [{
            "menuServiceItemRenderer": {
                "menuServiceItemRenderer": {
                    "serviceEndpoint": { "playlistEditEndpoint": {
                        "actions": [{ "setVideoId": "ITEM_3" }]
                    } }
                }
            }
        }] } },
    } });
    assert_eq!(
        map_innertube_track(&nested, &[])
            .unwrap()
            .set_video_id
            .as_deref(),
        Some("ITEM_3")
    );

    let fallback = json!({ "musicResponsiveListItemRenderer": {
        "playlistItemData": { "videoId": "AAAAAAAAAAA", "setVideoId": "  " },
        "flexColumns": [column(json!([text("Song")]))],
        "menu": { "menuRenderer": { "items": [
            { "menuServiceItemRenderer": { "serviceEndpoint": { "playlistEditEndpoint": {
                "actions": [{ "setVideoId": " " }]
            } } } },
            { "menuServiceItemRenderer": { "serviceEndpoint": { "playlistEditEndpoint": {
                "actions": [{ "setVideoId": "ITEM_4" }]
            } } } },
        ] } },
    } });
    assert_eq!(
        map_innertube_track(&fallback, &[])
            .unwrap()
            .set_video_id
            .as_deref(),
        Some("ITEM_4")
    );

    let plain = playlist_row("AAAAAAAAAAA", None);
    assert_eq!(map_innertube_track(&plain, &[]).unwrap().set_video_id, None);
    let blank = playlist_row("AAAAAAAAAAA", Some("  "));
    assert_eq!(map_innertube_track(&blank, &[]).unwrap().set_video_id, None);
}

#[test]
fn keeps_duplicate_playlist_rows_only_when_asked() {
    let body = json!({
        "header": { "musicResponsiveHeaderRenderer": { "title": { "runs": [text("Mix")] } } },
        "contents": { "musicPlaylistShelfRenderer": { "contents": [
            playlist_row("AAAAAAAAAAA", Some("ITEM_1")),
            playlist_row("AAAAAAAAAAA", Some("ITEM_2")),
        ] } },
    });
    let deduped = map_browse_tracks(&body, &[], false);
    assert_eq!(deduped.len(), 1);
    assert_eq!(deduped[0].set_video_id.as_deref(), Some("ITEM_1"));

    let all = map_browse_tracks_occurrences(&body, &[], false);
    let entries: Vec<_> = all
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

    let playlist = map_playlist_details("PLx", &body).unwrap();
    assert_eq!(playlist.tracks.len(), 1);
    let with_occurrences = map_playlist_details_with("PLx", &body, true).unwrap();
    assert_eq!(with_occurrences.tracks.len(), 2);
    assert_eq!(
        with_occurrences.tracks[1].set_video_id.as_deref(),
        Some("ITEM_2")
    );
}
