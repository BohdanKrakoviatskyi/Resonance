//! Lyrics of a video: `next` names the lyrics page (`MPLYt…`), `browse` answers it.
//!
//! The web client gets plain text. The mobile music client gets line timings, but only when
//! YouTube has turned them on for the current anonymous session. It is asked once, with the
//! session the rest of the app uses; without timings the plain text is shown.

use serde_json::{Value, json};

use super::{
    Error, Result,
    json::{find, find_all, list, text},
    RequestOptions, post, post_as,
    profiles::Profile,
};
use crate::models::{LyricLine, Lyrics};

/// YouTube Music for Android: timed lyrics. No authorization.
pub static ANDROID_MUSIC: Profile = Profile {
    name: "ANDROID_MUSIC",
    version: "7.21.50",
    id: "21",
    origin: "https://music.youtube.com",
    user_agent: Some("com.google.android.apps.youtube.music/7.21.50 (Linux; U; Android 14) gzip"),
    context: &[("osName", "Android"), ("osVersion", "14")],
    android_sdk: Some(34),
    accepts_oauth: false,
};

/// A shorter text is a placeholder, not lyrics.
pub(crate) const FEWEST_WRITTEN_LINES: usize = 3;

pub(crate) fn written_lines(lyrics: &Lyrics) -> usize {
    lyrics
        .lines
        .iter()
        .filter(|line| {
            let text = line.text.trim();
            !text.is_empty() && text != "♪"
        })
        .count()
}

fn browse_id_of(next: &Value) -> Option<&str> {
    find_all(next, "browseEndpoint")
        .into_iter()
        .filter_map(|endpoint| text(endpoint, "/browseId"))
        .find(|id| id.starts_with("MPLYt"))
}

fn runs_text(value: &Value) -> String {
    list(value, "/runs")
        .iter()
        .filter_map(|run| text(run, "/text"))
        .collect()
}

/// The plain lyrics of a web answer as untimed lines.
fn plain_lyrics(page: &Value) -> Option<Lyrics> {
    let shelf = find(page, "musicDescriptionShelfRenderer")?;
    let body = shelf.get("description").map(runs_text).unwrap_or_default();
    let body = body.trim();
    if body.is_empty() {
        return None;
    }
    let lines = body
        .lines()
        .map(|line| LyricLine {
            text: line.trim_end().to_owned(),
            ..LyricLine::default()
        })
        .collect();
    let source = shelf
        .get("footer")
        .map(runs_text)
        .filter(|source| !source.is_empty());
    Some(Lyrics {
        lines,
        synced: false,
        source,
    })
}

fn milliseconds(value: &Value, pointer: &str) -> Option<u64> {
    let found = value.pointer(pointer)?;
    found.as_u64().or_else(|| found.as_str()?.parse().ok())
}

/// Lines of a mobile answer, sorted by start; a missing end is left at zero.
fn timed_lyrics(page: &Value) -> Option<Lyrics> {
    let data = find(page, "lyricsData")?;
    let mut lines: Vec<LyricLine> = list(data, "/timedLyricsData")
        .iter()
        .filter_map(|line| {
            let start_ms = milliseconds(line, "/cueRange/startTimeMilliseconds")?;
            let end_ms = milliseconds(line, "/cueRange/endTimeMilliseconds").unwrap_or(0);
            let text = text(line, "/lyricLine")?.trim().to_owned();
            Some(LyricLine {
                start_ms,
                end_ms,
                text,
                words: Vec::new(),
            })
        })
        .collect();
    if lines.is_empty() {
        return None;
    }
    lines.sort_by_key(|line| line.start_ms);
    for line in &mut lines {
        if line.text == "♪" {
            line.text.clear();
        }
    }
    let source = text(data, "/sourceMessage").map(str::to_owned);
    Some(Lyrics {
        lines,
        synced: true,
        source,
    })
}

async fn fetch_timed(browse_id: &str) -> Option<Lyrics> {
    let body = json!({ "browseId": browse_id });
    let page = post_as(&ANDROID_MUSIC, "browse", body, RequestOptions::default())
        .await
        .ok()?;
    timed_lyrics(&page)
}

fn usable_timed(timed: Option<Lyrics>) -> Option<Lyrics> {
    timed.filter(|lyrics| written_lines(lyrics) >= FEWEST_WRITTEN_LINES)
}

/// Line-timed lyrics when YouTube gives them, otherwise the plain text, otherwise `NotFound`.
pub async fn fetch(video_id: impl AsRef<str>) -> Result<Lyrics> {
    let video_id = super::audio::to_video_id(video_id.as_ref()).ok_or(Error::NotFound)?;
    let next = post("next", json!({ "videoId": video_id, "isAudioOnly": true })).await?;
    let browse_id = browse_id_of(&next).ok_or(Error::NotFound)?;
    if let Some(lyrics) = usable_timed(fetch_timed(browse_id).await) {
        return Ok(lyrics);
    }
    let page = post("browse", json!({ "browseId": browse_id })).await?;
    plain_lyrics(&page).ok_or(Error::NotFound)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_lyrics_tab() {
        let next = json!({ "tabs": [
            { "tabRenderer": { "endpoint": { "browseEndpoint": { "browseId": "MPREb_album" } } } },
            { "tabRenderer": { "endpoint": { "browseEndpoint": { "browseId": "MPLYt_abc" } } } },
        ] });
        assert_eq!(browse_id_of(&next), Some("MPLYt_abc"));
        assert_eq!(browse_id_of(&json!({})), None);
    }

    #[test]
    fn plain_text_becomes_untimed_lines_with_its_footer() {
        let page = json!({ "contents": { "musicDescriptionShelfRenderer": {
            "description": { "runs": [{ "text": "one\r\ntwo\n\nthree\n" }] },
            "footer": { "runs": [{ "text": "Source: Musixmatch" }] },
        } } });
        let lyrics = plain_lyrics(&page).unwrap();
        let lines: Vec<_> = lyrics.lines.iter().map(|line| line.text.as_str()).collect();
        assert_eq!(lines, ["one", "two", "", "three"]);
        assert!(!lyrics.synced && lyrics.lines.iter().all(|line| line.start_ms == 0));
        assert_eq!(lyrics.source.as_deref(), Some("Source: Musixmatch"));
        assert_eq!(plain_lyrics(&json!({ "messageRenderer": {} })), None);
    }

    #[test]
    fn timings_are_read_only_when_present() {
        let timed = json!({ "timedLyricsModel": { "lyricsData": {
            "sourceMessage": "Source: Musixmatch",
            "timedLyricsData": [{ "lyricLine": "Ooh", "cueRange": {
                "startTimeMilliseconds": "3561", "endTimeMilliseconds": "6401" } }],
        } } });
        let lyrics = timed_lyrics(&timed).unwrap();
        assert!(lyrics.synced);
        assert_eq!(
            (lyrics.lines[0].start_ms, lyrics.lines[0].end_ms),
            (3561, 6401)
        );

        let untimed = json!({ "lyricsData": { "timedLyricsData": [{ "lyricLine": "Ooh" }] } });
        assert_eq!(timed_lyrics(&untimed), None);
    }

    #[test]
    fn android_music_profile_matches_the_timed_lyrics_client() {
        assert_eq!(ANDROID_MUSIC.name, "ANDROID_MUSIC");
        assert_eq!(ANDROID_MUSIC.version, "7.21.50");
        assert_eq!(ANDROID_MUSIC.id, "21");
        assert_eq!(
            ANDROID_MUSIC.user_agent,
            Some("com.google.android.apps.youtube.music/7.21.50 (Linux; U; Android 14) gzip")
        );
        assert_eq!(
            ANDROID_MUSIC.context,
            [("osName", "Android"), ("osVersion", "14")]
        );
        assert_eq!(ANDROID_MUSIC.android_sdk, Some(34));
    }

    #[test]
    fn timed_lines_are_sorted_and_notes_cleared() {
        let page = json!({ "timedLyricsModel": { "lyricsData": {
            "sourceMessage": "Source: Musixmatch",
            "timedLyricsData": [
                { "lyricLine": "Second", "cueRange": { "startTimeMilliseconds": "5000" } },
                { "lyricLine": "First", "cueRange": { "startTimeMilliseconds": "1000" } },
                { "lyricLine": "♪", "cueRange": { "startTimeMilliseconds": "9000" } },
            ],
        } } });
        let lyrics = timed_lyrics(&page).unwrap();
        assert!(lyrics.synced);
        let lines: Vec<_> = lyrics
            .lines
            .iter()
            .map(|line| (line.start_ms, line.text.as_str()))
            .collect();
        assert_eq!(lines, [(1000, "First"), (5000, "Second"), (9000, "")]);
        assert!(lyrics.lines.iter().all(|line| line.end_ms == 0));
    }

    #[test]
    fn falls_back_to_plain_when_timed_has_too_few_lines() {
        let timed = json!({ "timedLyricsModel": { "lyricsData": { "timedLyricsData": [
            { "lyricLine": "one", "cueRange": {
                "startTimeMilliseconds": "1000", "endTimeMilliseconds": "2000" } },
            { "lyricLine": "two", "cueRange": {
                "startTimeMilliseconds": "3000", "endTimeMilliseconds": "4000" } },
        ] } } });
        let plain = json!({ "contents": { "musicDescriptionShelfRenderer": {
            "description": { "runs": [{ "text": "one\ntwo\nthree" }] },
            "footer": { "runs": [{ "text": "Source: Musixmatch" }] },
        } } });
        let chosen = usable_timed(timed_lyrics(&timed))
            .or_else(|| plain_lyrics(&plain))
            .unwrap();
        assert!(!chosen.synced);
        assert_eq!(
            chosen
                .lines
                .iter()
                .map(|line| line.text.as_str())
                .collect::<Vec<_>>(),
            ["one", "two", "three"]
        );
        assert_eq!(chosen.source.as_deref(), Some("Source: Musixmatch"));
    }

    #[tokio::test]
    #[ignore = "network"]
    async fn fetches_lyrics_live() {
        for id in ["dQw4w9WgXcQ", "fJ9rUzIMcZQ", "kPa7bsKwL-c"] {
            let started = std::time::Instant::now();
            let lyrics = fetch(id).await.unwrap();
            println!(
                "{id}: synced={} lines={} source={:?} first={:?} in {:?}",
                lyrics.synced,
                lyrics.lines.len(),
                lyrics.source,
                lyrics
                    .lines
                    .first()
                    .map(|line| (line.start_ms, line.end_ms)),
                started.elapsed()
            );
            assert!(lyrics.lines.len() > 5);
        }
    }

    #[tokio::test]
    #[ignore = "network"]
    async fn plain_web_lyrics_live() {
        let next = post(
            "next",
            json!({ "videoId": "dQw4w9WgXcQ", "isAudioOnly": true }),
        )
        .await
        .unwrap();
        let page = post(
            "browse",
            json!({ "browseId": browse_id_of(&next).unwrap() }),
        )
        .await
        .unwrap();
        let lyrics = plain_lyrics(&page).unwrap();
        println!(
            "plain: lines={} source={:?}",
            lyrics.lines.len(),
            lyrics.source
        );
    }
}
