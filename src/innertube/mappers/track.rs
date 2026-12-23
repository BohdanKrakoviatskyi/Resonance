//! A `musicResponsiveListItemRenderer` row as a [`Track`] (`track.ts`).

use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use super::{
    pattern,
    plays::{is_play_count_text, plays_from_runs},
    text::{get_text, is_artist_page, runs, runs_to_album, runs_to_artists},
    thumbnail::{cover_from_thumbnail, video_thumbnail_cover},
};
use crate::{
    innertube::json::{items, object, record, str_of, walk_records},
    models::{Track, TrackArtist},
};

const FLEX: (&str, &str) = ("flexColumns", "musicResponsiveListItemFlexColumnRenderer");
const FIXED: (&str, &str) = ("fixedColumns", "musicResponsiveListItemFixedColumnRenderer");
const UNKNOWN_ARTIST: &str = "Unknown Artist";

const RESULT_TYPE_LABELS: [&str; 10] = [
    "song", "video", "episode", "podcast", "single", "ep", "album", "playlist", "artist", "profile",
];

static ARTIST_JOINERS: LazyLock<Option<Regex>> =
    LazyLock::new(|| pattern(r"(?i)^\s*(?:,|&|and|x|feat\.?|ft\.?)\s*$"));
static ARTIST_SPLIT: LazyLock<Option<Regex>> = LazyLock::new(|| pattern(r"\s*(?:,|\s&\s)\s*"));

pub fn has_explicit_badge(value: &Value) -> bool {
    match value {
        Value::Array(entries) => entries.iter().any(has_explicit_badge),
        Value::Object(map) => {
            record(value, &["musicInlineBadgeRenderer", "icon"])
                .and_then(|icon| str_of(icon, "iconType"))
                == Some("MUSIC_EXPLICIT_BADGE")
                || map.values().any(has_explicit_badge)
        }
        _ => false,
    }
}

/// "3:05" or "1:02:03"; `None` for anything else and for zero.
pub fn parse_duration_ms(value: &str) -> Option<u64> {
    let parts: Vec<&str> = value.trim().split(':').collect();
    let numeric = |part: &&str| {
        (1..=3).contains(&part.len()) && part.bytes().all(|byte| byte.is_ascii_digit())
    };
    if !(2..=3).contains(&parts.len()) || !parts.iter().all(numeric) {
        return None;
    }
    let numbers: Vec<u64> = parts.iter().filter_map(|part| part.parse().ok()).collect();
    let (hours, minutes, seconds) = match numbers[..] {
        [minutes, seconds] => (0, minutes, seconds),
        [hours, minutes, seconds] if minutes <= 59 => (hours, minutes, seconds),
        _ => return None,
    };
    if seconds > 59 {
        return None;
    }
    let total = hours * 3600 + minutes * 60 + seconds;
    (total > 0).then_some(total * 1000)
}

/// The first duration among the runs, 0 when there is none.
pub fn duration_from_runs(runs: &[&Value]) -> u64 {
    runs.iter()
        .find_map(|run| str_of(run, "text").and_then(parse_duration_ms))
        .unwrap_or(0)
}

fn column_runs<'a>(
    renderer: &'a Value,
    (key, column): (&str, &str),
    index: usize,
) -> Vec<&'a Value> {
    runs(column_text(renderer, (key, column), index))
}

fn column_text<'a>(
    renderer: &'a Value,
    (key, column): (&str, &str),
    index: usize,
) -> Option<&'a Value> {
    record(items(renderer, key).get(index)?, &[column, "text"])
}

fn all_runs<'a>(renderer: &'a Value, columns: (&str, &str)) -> Vec<&'a Value> {
    (0..items(renderer, columns.0).len())
        .flat_map(|index| column_runs(renderer, columns, index))
        .collect()
}

fn watch_video_id(endpoint: Option<&Value>) -> Option<&str> {
    str_of(object(endpoint?, "watchEndpoint")?, "videoId")
}

fn video_id<'a>(renderer: &'a Value, title_run: Option<&'a Value>) -> Option<&'a str> {
    if let Some(id) = object(renderer, "playlistItemData").and_then(|data| str_of(data, "videoId"))
    {
        return Some(id);
    }
    let play_button = record(
        renderer,
        &[
            "overlay",
            "musicItemThumbnailOverlayRenderer",
            "content",
            "musicPlayButtonRenderer",
        ],
    );
    watch_video_id(title_run.and_then(|run| run.get("navigationEndpoint")))
        .or_else(|| {
            watch_video_id(play_button.and_then(|button| button.get("playNavigationEndpoint")))
        })
        .or_else(|| watch_video_id(renderer.get("onTap")))
        .or_else(|| watch_video_id(renderer.get("navigationEndpoint")))
}

fn set_video_id(renderer: &Value) -> Option<String> {
    if let Some(id) = object(renderer, "playlistItemData")
        .and_then(|data| str_of(data, "setVideoId"))
        .map(str::trim)
        .filter(|id| !id.is_empty())
    {
        return Some(id.to_owned());
    }
    let mut items = Vec::new();
    walk_records(renderer, &mut |record| {
        if let Some(item) = record.get("menuServiceItemRenderer") {
            items.push(item);
        }
        false
    });
    items.into_iter().find_map(|item| {
        let actions = item
            .pointer("/serviceEndpoint/playlistEditEndpoint/actions")
            .or_else(|| {
                item.pointer(
                    "/menuServiceItemRenderer/serviceEndpoint/playlistEditEndpoint/actions",
                )
            })
            .and_then(Value::as_array)?;
        actions.iter().find_map(|action| {
            action
                .get("setVideoId")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|id| !id.is_empty())
                .map(str::to_owned)
        })
    })
}

fn segment_text(segment: &[&Value]) -> String {
    let joined: String = segment
        .iter()
        .filter_map(|run| str_of(run, "text"))
        .collect();
    joined.trim().to_owned()
}

/// The artists of a subtitle whose names link nowhere ("Song • A, B • 2:07").
pub fn fallback_artists_from_runs(runs: &[&Value]) -> Vec<TrackArtist> {
    let mut segments: Vec<Vec<&Value>> = vec![Vec::new()];
    for &run in runs {
        if str_of(run, "text").map(str::trim) == Some("\u{2022}") {
            segments.push(Vec::new());
        } else if let Some(last) = segments.last_mut() {
            last.push(run);
        }
    }
    segments.retain(|segment| !segment_text(segment).is_empty());
    if segments.len() > 1
        && RESULT_TYPE_LABELS.contains(&segment_text(&segments[0]).to_lowercase().as_str())
    {
        segments.remove(0);
    }
    let unknown = || {
        vec![TrackArtist {
            id: None,
            name: UNKNOWN_ARTIST.to_owned(),
        }]
    };
    let Some(segment) = segments.first() else {
        return unknown();
    };
    let text = segment_text(segment);
    if parse_duration_ms(&text).is_some() || is_play_count_text(&text) {
        return unknown();
    }
    let mut artists = Vec::new();
    for &run in segment {
        let text = str_of(run, "text").map_or("", str::trim);
        if text.is_empty()
            || ARTIST_JOINERS
                .as_ref()
                .is_some_and(|joiner| joiner.is_match(text))
        {
            continue;
        }
        let linked = runs_to_artists(&[run], is_artist_page);
        if !linked.is_empty() {
            artists.extend(linked);
            continue;
        }
        let Some(split) = ARTIST_SPLIT.as_ref() else {
            continue;
        };
        artists.extend(
            split
                .split(text)
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .map(|name| TrackArtist {
                    id: None,
                    name: name.to_owned(),
                }),
        );
    }
    if artists.is_empty() {
        unknown()
    } else {
        artists
    }
}

/// A list row (wrapped in `musicResponsiveListItemRenderer` or not) that plays a video.
pub fn map_innertube_track(raw: &Value, fallback_artists: &[TrackArtist]) -> Option<Track> {
    let renderer = object(raw, "musicResponsiveListItemRenderer")
        .or_else(|| Some(raw).filter(|raw| raw.is_object()))?;
    let title_column = column_text(renderer, FLEX, 0);
    let title = get_text(title_column).or_else(|| get_text(renderer.get("title")))?;
    let id = video_id(renderer, runs(title_column).first().copied())?;
    if id.is_empty() {
        return None;
    }

    let mut metadata = all_runs(renderer, FLEX);
    let row_artists = runs_to_artists(&metadata, is_artist_page);
    let artists = if !row_artists.is_empty() {
        row_artists
    } else if !fallback_artists.is_empty() {
        fallback_artists.to_vec()
    } else {
        fallback_artists_from_runs(&column_runs(renderer, FLEX, 1))
    };
    let album = runs_to_album(&metadata);
    let plays = plays_from_runs(&metadata);
    metadata.extend(all_runs(renderer, FIXED));

    Some(Track {
        id: id.to_owned(),
        set_video_id: set_video_id(renderer),
        title,
        artists,
        album,
        duration_ms: duration_from_runs(&metadata),
        cover: cover_from_thumbnail(renderer.get("thumbnail"), false)
            .or_else(|| Some(video_thumbnail_cover(id))),
        explicit: has_explicit_badge(renderer),
        plays,
        ..Track::default()
    })
}
