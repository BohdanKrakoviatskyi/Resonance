//! Word-timed lyrics of NetEase Cloud Music, whose catalogue covers a lot of western music too.
//! Port of `lyrics_words.rs`.
//!
//! A YRC line is `[lineStart,lineLength](wordStart,wordLength,0)Word (…)next …`. Title, artist
//! and length all have to agree: wrong word timing is worse than none.

use std::time::Duration;

use serde_json::Value;

use super::{
    lrc::with_ends,
    matching::{Speed, Wanted, duration_fit, strip_noise},
};
use crate::{
    innertube::{self, Error, Result, json::text},
    models::{LyricLine, LyricWord, Lyrics},
    soundcloud::read_limited,
};

const SEARCH: &str = "https://music.163.com/api/search/get";
const LYRIC: &str = "https://music.163.com/api/song/lyric";
const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const SOURCE: &str = "NetEase";
const MAX_BODY: usize = 2 << 20;
const TIMEOUT: Duration = Duration::from_secs(6);
const FEWEST_LINES: usize = 4;

fn has_cjk(text: &str) -> bool {
    text.chars()
        .any(|c| matches!(c, '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}'))
}

/// "作词 : Name" or "Composer : Name" at the top of a text.
fn is_credit(line: &str) -> bool {
    let Some((label, _)) = line.split_once([':', '：']) else {
        return false;
    };
    let label = label.trim().to_lowercase();
    const LABELS: [&str; 13] = [
        "lyrics",
        "lyricist",
        "lyrics by",
        "songwriter",
        "songwriters",
        "composer",
        "composed by",
        "producer",
        "produced by",
        "arranger",
        "written by",
        "artist",
        "album",
    ];
    LABELS.contains(&label.as_str()) || (label.chars().count() <= 8 && has_cjk(&label))
}

fn parse_yrc(source: &str) -> Vec<LyricLine> {
    let mut lines = Vec::new();
    for row in source.lines().map(str::trim) {
        // the other rows are JSON
        let Some((head, mut rest)) = row.strip_prefix('[').and_then(|row| row.split_once(']'))
        else {
            continue;
        };
        let Some(start_ms) = head.split(',').next().and_then(|n| n.trim().parse().ok()) else {
            continue;
        };
        let mut words = Vec::new();
        while let Some((_, after)) = rest.split_once('(') {
            let Some((stamp, after)) = after.split_once(')') else {
                break;
            };
            let end = after.find('(').unwrap_or(after.len());
            let (word, next) = after.split_at(end);
            let numbers: Vec<u64> = stamp
                .split(',')
                .filter_map(|number| number.trim().parse().ok())
                .collect();
            if let [start, length, ..] = numbers[..]
                && !word.is_empty()
            {
                words.push(LyricWord {
                    start_ms: start,
                    end_ms: start + length.max(1),
                    text: word.to_owned(),
                });
            }
            rest = next;
        }
        let full: String = words.iter().map(|word| word.text.as_str()).collect();
        let full = full.trim();
        if !full.is_empty() && !is_credit(full) {
            lines.push(LyricLine {
                start_ms,
                end_ms: 0,
                text: full.to_owned(),
                words,
            });
        }
    }
    with_ends(lines)
}

/// Lower case words without what stands in brackets: "(Remastered 2009)", "[Live]".
fn plain_name(value: &str) -> String {
    let mut depth = 0_u32;
    let mut out = String::new();
    for c in value.to_lowercase().chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            _ if depth > 0 => {}
            _ => out.push(if c.is_alphanumeric() { c } else { ' ' }),
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The share of the words of `want` that are in `have`.
fn share(want: &str, have: &str) -> f64 {
    let have: Vec<&str> = have.split(' ').collect();
    let want: Vec<&str> = want.split(' ').collect();
    want.iter().filter(|word| have.contains(word)).count() as f64 / want.len().max(1) as f64
}

/// `(id, time scale)` of the best song of an answer.
fn pick(
    songs: &[Value],
    title: &str,
    artist: &str,
    duration_ms: u64,
    speed: Speed,
) -> Option<(i64, f64)> {
    let title = plain_name(title);
    let artist = plain_name(artist.split([',', '&']).next().unwrap_or(artist));
    if title.is_empty() {
        return None;
    }
    let mut best: Option<(i64, f64, f64)> = None;
    for song in songs {
        let (Some(id), Some(name)) = (song.get("id").and_then(Value::as_i64), text(song, "/name"))
        else {
            continue;
        };
        let name = plain_name(name);
        let exact = name == title;
        let by_title = if exact {
            1.
        } else {
            share(&title, &name) * 0.7 + share(&name, &title) * 0.3
        };
        let by_artist = !artist.is_empty()
            && innertube::json::list(song, "/artists")
                .iter()
                .filter_map(|found| text(found, "/name").map(plain_name))
                .any(|found| {
                    !found.is_empty() && (artist.contains(&found) || found.contains(&artist))
                });
        let length = song.get("duration").and_then(Value::as_u64).unwrap_or(0);
        let Some((by_duration, scale)) = duration_fit(duration_ms, length, speed) else {
            continue;
        };
        let telling = exact && by_duration >= 1. && title.split(' ').count() >= 3;
        if by_title < 0.6 || !(by_artist || telling) {
            continue;
        }
        let score = by_title * 0.5 + if by_artist { 0.3 } else { 0. } + by_duration * 0.2;
        if score < 0.62 {
            continue;
        }
        // of equal scores the closer length wins, then NetEase's own order
        let apart = if duration_ms > 0 && length > 0 && scale == 1. {
            duration_ms.abs_diff(length) as f64 * 1e-7
        } else {
            0.
        };
        if best.is_none_or(|(_, _, top)| score - apart > top) {
            best = Some((id, scale, score - apart));
        }
    }
    best.map(|(id, scale, _)| (id, scale))
}

async fn get(url: &str, query: &[(&str, &str)]) -> Result<Value> {
    let response = innertube::http()
        .get(url)
        .query(query)
        .header("User-Agent", USER_AGENT)
        .header("Referer", "https://music.163.com/")
        .timeout(TIMEOUT)
        .send()
        .await?;
    if !response.status().is_success() {
        return Err(Error::http("music.163.com", response.status().as_u16()));
    }
    Ok(serde_json::from_slice(
        &read_limited(response, MAX_BODY).await?,
    )?)
}

/// Words when the song has them, else its lines; `None` without a trustworthy match.
pub(super) async fn find(wanted: &Wanted) -> Result<Option<Lyrics>> {
    let clean = strip_noise(&wanted.title);
    let title = if clean.is_empty() {
        &wanted.title
    } else {
        &clean
    };
    let query = format!("{} {title}", wanted.artist);
    let found = get(SEARCH, &[("s", &query), ("type", "1"), ("limit", "15")]).await?;
    let songs = innertube::json::list(&found, "/result/songs");
    let picked = pick(
        songs,
        title,
        &wanted.artist,
        wanted.duration_ms,
        wanted.speed,
    );
    let Some((id, scale)) = picked else {
        return Ok(None);
    };
    let id = id.to_string();
    let answer = get(
        LYRIC,
        &[("id", &id), ("lv", "1"), ("yv", "1"), ("tv", "-1")],
    )
    .await?;
    let mut lines = parse_yrc(text(&answer, "/yrc/lyric").unwrap_or_default());
    if lines.is_empty() {
        lines = super::lrc::parse(text(&answer, "/lrc/lyric").unwrap_or_default());
        lines.retain(|line| !is_credit(&line.text));
    }
    let lyrics = Lyrics {
        lines,
        synced: true,
        source: Some(SOURCE.into()),
    };
    Ok((lyrics.lines.len() >= FEWEST_LINES).then(|| lyrics.scaled(scale)))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn words_are_read_without_credits_and_json() {
        let lines = parse_yrc(
            "{\"t\":0,\"c\":[{\"tx\":\"meta\"}]}\n\
             [0,1000](0,1000,0)作词 : Someone\n\
             [30260,2040](30260,480,0)One (30740,480,0)more (31220,1080,0)time",
        );
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].text, "One more time");
        assert_eq!((lines[0].start_ms, lines[0].end_ms), (30_260, 32_300));
        assert_eq!(lines[0].words.len(), 3);
        assert_eq!(lines[0].words[0].text, "One ");
        assert_eq!(lines[0].words[0].end_ms, 30_740);
    }

    #[test]
    fn only_strict_matches_are_taken() {
        let song = |id: i64, name: &str, length: u64, artist: &str| json!({ "id": id, "name": name, "duration": length, "artists": [{ "name": artist }] });
        let songs = [
            song(1, "One More Time", 320_000, "Daft Punk"),
            song(2, "One More Time", 200_000, "Cover Band"),
            song(3, "One More Time (Live)", 321_500, "Daft Punk"),
        ];
        let id = |title: &str, artist: &str, length: u64| {
            pick(&songs, title, artist, length, Speed::Normal).map(|found| found.0)
        };
        assert_eq!(id("One More Time", "Daft Punk", 320_500), Some(1));
        assert_eq!(
            id("One More Time", "Daft Punk, Romanthony", 320_000),
            Some(1)
        );
        assert_eq!(id("One More Time", "Daft Punk", 400_000), None);
        assert_eq!(id("Other Song", "Daft Punk", 320_000), None);
        assert_eq!(id("One More Time", "Some Uploader", 200_000), Some(2));
        assert_eq!(id("One More", "Some Uploader", 200_000), None);
        let slowed = pick(&songs, "One More Time", "Daft Punk", 384_000, Speed::Slowed);
        assert_eq!(slowed, Some((1, 1.2)));
    }
}
