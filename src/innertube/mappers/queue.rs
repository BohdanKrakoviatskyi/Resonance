//! Watch queue rows: radio, track details and `music/get_queue` (`queue.ts`).

use serde_json::Value;

use super::{
    plays::{is_play_count_text, plays_from_runs},
    text::{
        as_year, get_text, is_artist_page, is_music_artist, runs, runs_to_album, runs_to_artists,
    },
    thumbnail::cover_from_thumbnail,
    track::{has_explicit_badge, parse_duration_ms},
};
use crate::{
    innertube::json::{items, object, record, str_of},
    models::{Track, TrackArtist},
};

const UNKNOWN_ARTIST: &str = "Unknown Artist";

fn panel_renderer(raw: &Value) -> Option<&Value> {
    object(raw, "playlistPanelVideoRenderer")
}

fn byline_of(renderer: &Value) -> Option<&Value> {
    ["longBylineText", "shortBylineText", "bylineText"]
        .into_iter()
        .find_map(|key| object(renderer, key))
}

fn is_user_channel(page_type: Option<&str>) -> bool {
    page_type == Some("MUSIC_PAGE_TYPE_USER_CHANNEL")
}

/// The rows of a `next` answer's queue.
pub fn get_queue_items(response: &Value) -> &[Value] {
    let single = record(
        response,
        &["contents", "singleColumnMusicWatchNextResultsRenderer"],
    );
    let tabs = single
        .and_then(|single| {
            record(
                single,
                &["tabbedRenderer", "watchNextTabbedResultsRenderer"],
            )
        })
        .map_or(&[][..], |watch| items(watch, "tabs"));
    for tab in tabs {
        let panel = record(
            tab,
            &[
                "tabRenderer",
                "content",
                "musicQueueRenderer",
                "content",
                "playlistPanelRenderer",
            ],
        )
        .map_or(&[][..], |panel| items(panel, "contents"));
        if !panel.is_empty() {
            return panel;
        }
    }
    let direct = single
        .and_then(|single| object(single, "playlistPanelRenderer"))
        .map_or(&[][..], |panel| items(panel, "contents"));
    if !direct.is_empty() {
        return direct;
    }
    record(
        response,
        &[
            "contents",
            "twoColumnWatchNextResults",
            "playlist",
            "playlist",
        ],
    )
    .map_or(&[][..], |playlist| items(playlist, "contents"))
}

/// One row per asked id of `music/get_queue`; a song with a video comes wrapped.
pub fn get_queue_data_items(response: &Value) -> Vec<&Value> {
    items(response, "queueDatas")
        .iter()
        .filter_map(|data| {
            let content = object(data, "content")?;
            Some(
                record(
                    content,
                    &["playlistPanelVideoWrapperRenderer", "primaryRenderer"],
                )
                .unwrap_or(content),
            )
        })
        .collect()
}

/// The selected row, else the row of `video_id`.
pub fn get_track_item<'a>(response: &'a Value, video_id: &str) -> Option<&'a Value> {
    let rows = get_queue_items(response);
    rows.iter()
        .find(|row| {
            panel_renderer(row)
                .and_then(|row| row.get("selected"))
                .and_then(Value::as_bool)
                == Some(true)
        })
        .or_else(|| {
            rows.iter().find(|row| {
                panel_renderer(row).and_then(|row| str_of(row, "videoId")) == Some(video_id)
            })
        })
}

fn plain_artist(runs: &[&Value], byline: Option<&Value>) -> TrackArtist {
    let name = runs
        .iter()
        .map(|run| str_of(run, "text").map_or("", str::trim))
        .find(|text| {
            !text.is_empty() && *text != "•" && as_year(text).is_none() && !is_play_count_text(text)
        })
        .map(str::to_owned)
        .or_else(|| get_text(byline))
        .unwrap_or_else(|| UNKNOWN_ARTIST.to_owned());
    TrackArtist { id: None, name }
}

/// Id, title and the fields every queue row shows.
fn base_track(renderer: &Value) -> Option<Track> {
    let id = str_of(renderer, "videoId")?;
    let title = get_text(renderer.get("title"))?;
    let byline = runs(byline_of(renderer));
    Some(Track {
        id: id.to_owned(),
        title,
        album: runs_to_album(&byline),
        cover: cover_from_thumbnail(renderer.get("thumbnail"), false),
        explicit: has_explicit_badge(renderer),
        // the byline of a video row carries its views: "The Weeknd • 1B views • 2020"
        plays: plays_from_runs(&byline),
        ..Track::default()
    })
}

/// A radio or `music/get_queue` row, wrapped in `playlistPanelVideoRenderer` or not.
pub fn map_radio_track(raw: &Value) -> Option<Track> {
    let renderer = panel_renderer(raw).or_else(|| Some(raw).filter(|raw| raw.is_object()))?;
    let mut track = base_track(renderer)?;
    let byline = byline_of(renderer);
    track.artists = runs_to_artists(&runs(byline), is_artist_page);
    if track.artists.is_empty() {
        let name = get_text(byline).map_or_else(
            || UNKNOWN_ARTIST.to_owned(),
            |text| {
                let first = text.split('•').next().map_or("", str::trim);
                if first.is_empty() {
                    text.clone()
                } else {
                    first.to_owned()
                }
            },
        );
        track.artists = vec![TrackArtist { id: None, name }];
    }
    let duration = get_text(renderer.get("lengthText"))
        .or_else(|| get_text(renderer.get("duration")))
        .unwrap_or_default();
    track.duration_ms = parse_duration_ms(&duration).unwrap_or(0);
    Some(track)
}

/// The row of a track page, with its release year.
pub fn map_track_details(raw: &Value) -> Option<Track> {
    let renderer = panel_renderer(raw)?;
    let mut track = base_track(renderer)?;
    let byline = byline_of(renderer);
    let byline_runs = runs(byline);
    track.artists = runs_to_artists(&byline_runs, is_music_artist);
    if track.artists.is_empty() {
        track.artists = runs_to_artists(&byline_runs, is_user_channel);
    }
    if track.artists.is_empty() {
        track.artists = vec![plain_artist(&byline_runs, byline)];
    }
    track.release_date = byline_runs
        .iter()
        .filter_map(|run| str_of(run, "text"))
        .find(|text| as_year(text).is_some())
        .map(str::to_owned);
    track.duration_ms = get_text(renderer.get("lengthText"))
        .and_then(|text| parse_duration_ms(&text))
        .unwrap_or(0);
    Some(track)
}
