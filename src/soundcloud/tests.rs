//! Parsing of invented SoundCloud answers.

use std::collections::HashSet;

use serde_json::json;
use url::Url;

use super::*;
use crate::{innertube::Error, soundcloud::media::Piece};

fn url(address: &str) -> Url {
    Url::parse(address).unwrap()
}

#[test]
fn reads_a_track() {
    let track = parse_track(&json!({
        "id": 42,
        "title": " Song ",
        "duration": 30_000,
        "full_duration": 180_000,
        "artwork_url": "https://i1.sndcdn.com/artworks-invented-large.jpg",
        "permalink_url": "https://soundcloud.com/someone/song",
        "playback_count": 7,
        "policy": "SNIP",
        "publisher_metadata": { "artist": "Performer", "explicit": true },
        "user": { "username": "Uploader" }
    }))
    .unwrap();
    assert_eq!((track.id.as_str(), track.title.as_str()), ("sc:42", "Song"));
    assert_eq!(track.artists[0].name, "Performer");
    assert_eq!(track.duration_ms, 180_000);
    assert_eq!(
        track.cover_url(),
        "https://i1.sndcdn.com/artworks-invented-t500x500.jpg"
    );
    assert!(track.explicit && !track.unavailable);
    assert_eq!(native_id(&track.id), Some(42));
    assert_eq!(native_id("dQw4w9WgXcQ"), None);
    // long playlists list the rest by id only
    assert_eq!(parse_track(&json!({ "id": 43, "kind": "track" })), None);
}

#[test]
fn search_leaves_out_blocked_tracks() {
    let answer = json!({ "collection": [
        { "id": 1, "title": "Blocked", "policy": "BLOCK" },
        { "id": 2, "title": "Free", "policy": "ALLOW" }
    ] });
    let ids: Vec<_> = playable(&answer)
        .into_iter()
        .map(|track| track.id)
        .collect();
    assert_eq!(ids, ["sc:2"]);
}

#[test]
fn finds_the_client_id() {
    let id = "abcdefghijklmnopqrstuvwxyz012345";
    let page =
        format!(r#"[{{"hydratable":"apiClient","data":{{"id":"{id}","isExpiring":false}}}}]"#);
    assert_eq!(client::id_in_page(&page).as_deref(), Some(id));
    assert_eq!(client::id_in_page("<html></html>"), None);
    let script = format!(r#"x={{client_id:"{id}",y:1}}"#);
    assert_eq!(client::id_in_script(&script).as_deref(), Some(id));
    let html = r#"<script src="https://a-v2.sndcdn.com/assets/0-1a.js"></script><script src="https://example.com/b.js">"#;
    assert_eq!(
        client::script_urls(html),
        ["https://a-v2.sndcdn.com/assets/0-1a.js"]
    );
}

#[test]
fn only_the_api_is_sent_the_client_id() {
    assert!(client::is_api(&url("https://api-v2.soundcloud.com/me")));
    assert!(!client::is_api(&url("http://api-v2.soundcloud.com/me")));
    assert!(!client::is_api(&url(
        "https://api-v2.soundcloud.com.example.org/me"
    )));
    let replaced = client::with_query(
        &url("https://api-v2.soundcloud.com/me?client_id=a&x=1"),
        "client_id",
        "b",
    );
    assert_eq!(replaced.query(), Some("x=1&client_id=b"));
}

#[test]
fn knows_its_links() {
    for link in [
        "https://soundcloud.com/a/sets/b",
        "https://m.soundcloud.com/a",
        "https://on.soundcloud.com/x",
    ] {
        assert!(is_link(&url(link)), "{link}");
    }
    assert!(!is_link(&url("https://notsoundcloud.com/a")));
    let canonical = |link: &str| library::canonical(&url(link));
    assert_eq!(
        canonical("https://m.soundcloud.com/a/sets/b/?si=1#x").as_deref(),
        Some("https://soundcloud.com/a/sets/b")
    );
    assert_eq!(
        canonical("https://soundcloud.com/a/likes").as_deref(),
        Some("https://soundcloud.com/a")
    );
    assert_eq!(canonical("https://soundcloud.com/"), None);
}

#[test]
fn likes_are_tracks_once() {
    let like = |id: u64| json!({ "track": { "id": id, "title": "Song" } });
    let page = json!({ "collection": [like(1), { "playlist": { "id": 9 } }, like(1), like(2)] });
    let tracks = library::liked_tracks(&page, &mut HashSet::new());
    let ids: Vec<_> = tracks.iter().map(|track| track.id.as_str()).collect();
    assert_eq!(ids, ["sc:1", "sc:2"]);
}

#[test]
fn reads_the_playlists_of_an_account() {
    let release = account::release(&json!({ "type": "playlist-like", "playlist": {
        "id": 5,
        "title": "Mix",
        "track_count": 3,
        "user": { "username": "Owner" },
        "tracks": [{ "id": 8 }, {
            "id": 9, "title": "Song", "artwork_url": "https://i1.sndcdn.com/a-large.jpg"
        }]
    } }))
    .unwrap();
    assert_eq!(
        (release.id.as_str(), release.track_count),
        ("sc:playlist:5", Some(3))
    );
    assert_eq!(release.artists[0].name, "Owner");
    assert_eq!(
        release.cover.unwrap().url,
        "https://i1.sndcdn.com/a-t500x500.jpg"
    );
    assert_eq!(account::native_playlist_id(&release.id), Some(5));
    assert_eq!(native_id(&release.id), None);
    assert_eq!(
        account::release(&json!({ "title": "A system playlist" })),
        None
    );
}

#[test]
fn picks_streams_it_can_play() {
    let transcoding = |preset: &str, protocol: &str, mime: &str, snipped: bool| {
        json!({
            "url": format!("https://api-v2.soundcloud.com/media/{preset}/{protocol}"),
            "preset": preset,
            "snipped": snipped,
            "format": { "protocol": protocol, "mime_type": mime }
        })
    };
    let track = json!({ "media": { "transcodings": [
        transcoding("opus_0_0", "hls", "audio/ogg; codecs=\"opus\"", false),
        transcoding("mp3_1_0", "progressive", "audio/mpeg", false),
        transcoding("mp3_1_0", "hls", "audio/mpeg", false),
        transcoding("aac_160k", "ctr-encrypted-hls", "audio/mp4", false),
        transcoding("aac_160k", "hls", "audio/mp4; codecs=\"mp4a.40.2\"", false),
        transcoding("aac_96k", "hls", "audio/mp4", true)
    ] } });
    let choices: Vec<_> = media::choices(&track)
        .into_iter()
        .map(|choice| (choice.mime_type, choice.hls, choice.preview, choice.bitrate))
        .collect();
    let choice = |mime: &str, hls, preview, bitrate| (mime.to_owned(), hls, preview, bitrate);
    assert_eq!(
        choices,
        [
            choice("audio/mp4", true, false, 160_000),
            choice("audio/mpeg", true, false, 0),
            choice("audio/mpeg", false, false, 0),
            choice("audio/mp4", true, true, 96_000),
        ]
    );
}

#[test]
fn reads_an_hls_playlist() {
    let base = url("https://playback.media-streaming.soundcloud.cloud/a/list.m3u8?token=1");
    let playlist = "#EXTM3U\n#EXT-X-VERSION:6\n#EXT-X-TARGETDURATION:10\n\
        #EXT-X-MAP:URI=\"init.mp4\"\n#EXTINF:10.0,\nseg0.m4s\n#EXTINF:5.5,\n/b/seg1.m4s\n#EXT-X-ENDLIST\n";
    let segments = media::parse_segments(&base, playlist.as_bytes()).unwrap();
    let at = |path: &str| Piece {
        url: format!("https://playback.media-streaming.soundcloud.cloud{path}"),
        range: None,
    };
    assert_eq!(segments.init, Some(at("/a/init.mp4")));
    assert_eq!(segments.list[1].piece, at("/b/seg1.m4s"));
    assert_eq!((segments.list[1].start, segments.duration()), (10.0, 15.5));

    let ranges = "#EXTM3U\n#EXT-X-TARGETDURATION:10\n\
        #EXTINF:10,\n#EXT-X-BYTERANGE:100@50\na.mp3\n#EXTINF:10,\n#EXT-X-BYTERANGE:20\na.mp3\n#EXT-X-ENDLIST\n";
    let segments = media::parse_segments(&base, ranges.as_bytes()).unwrap();
    let ranges: Vec<_> = segments
        .list
        .iter()
        .map(|segment| segment.piece.range)
        .collect();
    assert_eq!(ranges, [Some((50, 149)), Some((150, 169))]);

    let encrypted = "#EXTM3U\n#EXT-X-TARGETDURATION:10\n\
        #EXT-X-KEY:METHOD=SAMPLE-AES,URI=\"skd://x\"\n#EXTINF:10,\na.m4s\n#EXT-X-ENDLIST\n";
    for body in [
        encrypted,
        "#EXTM3U\n#EXT-X-TARGETDURATION:10\n#EXT-X-ENDLIST\n",
        "<html>",
    ] {
        assert!(matches!(
            media::parse_segments(&base, body.as_bytes()),
            Err(Error::Parse(_))
        ));
    }
}

#[test]
fn audio_comes_from_soundcloud_only() {
    assert!(media::is_media_url(&url(
        "https://cf-hls-media.sndcdn.com/a"
    )));
    assert!(media::is_media_url(&url(
        "https://playback.media-streaming.soundcloud.cloud/a"
    )));
    assert!(!media::is_media_url(&url(
        "http://cf-hls-media.sndcdn.com/a"
    )));
    assert!(!media::is_media_url(&url(
        "https://sndcdn.com.example.org/a"
    )));
}

/// Needs the network: `cargo test live_soundcloud -- --ignored --nocapture`.
#[tokio::test]
#[ignore = "talks to SoundCloud"]
async fn live_soundcloud() {
    let found = search("lofi").await.unwrap();
    assert!(!found.is_empty());
    let mut played = 0;
    for track in found.iter().take(5) {
        let stream = resolve_stream(native_id(&track.id).unwrap()).await;
        match stream {
            Ok(stream) => {
                let (mime, preview) = (stream.mime_type.clone(), stream.preview);
                let audio = media::download(stream).await.unwrap();
                println!(
                    "{} {mime} preview={preview} {} bytes",
                    track.id,
                    audio.len()
                );
                played += 1;
            }
            Err(error) => println!("{}: {error}", track.id),
        }
    }
    assert!(played > 0);
}

#[test]
fn a_track_with_only_encrypted_streams_is_protected() {
    let track = |protocol: &str| {
        json!({ "media": { "transcodings": [{
            "url": "https://api-v2.soundcloud.com/media/1",
            "preset": "aac_160k",
            "format": { "protocol": protocol, "mime_type": "audio/mp4" },
        }] } })
    };
    let encrypted = track("cbc-encrypted-hls");
    assert!(media::choices(&encrypted).is_empty() && media::is_protected(&encrypted));
    assert!(!media::is_protected(&track("hls")));
    assert!(!media::is_protected(&json!({})));
}

/// Needs the network: `cargo test live_covers -- --ignored --nocapture`.
#[tokio::test]
#[ignore = "talks to SoundCloud"]
async fn live_covers() {
    let query = [("q", "my favorites"), ("limit", "10")];
    let found = client::get("/search/playlists", &query).await.unwrap();
    // as in a list of likes: neither artwork nor tracks
    let mut playlists: Vec<_> = crate::innertube::json::items(&found, "collection")
        .iter()
        .filter_map(account::release)
        .map(|playlist| crate::models::Release {
            cover: None,
            ..playlist
        })
        .collect();
    account::find_covers(&mut playlists).await;
    let covers = playlists.iter().filter(|p| p.cover.is_some()).count();
    println!("{covers} covers of {} playlists", playlists.len());
    assert!(covers * 2 > playlists.len());
}
