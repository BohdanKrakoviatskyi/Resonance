//! The "top result" card of a search (`card.ts`).

use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use super::{
    pattern,
    plays::{is_play_count_text, plays_from_runs},
    text::{
        as_year, get_text, is_artist_page, is_music_artist, page_type, runs, runs_to_album,
        runs_to_artists,
    },
    thumbnail::cover_from_thumbnail,
    track::{duration_from_runs, has_explicit_badge, parse_duration_ms},
};
use crate::{
    innertube::json::{items, object, record, str_of},
    models::{SearchResult, Track, TrackArtist},
};

static MONTHLY: LazyLock<Option<Regex>> = LazyLock::new(|| pattern(r"(?i)monthly"));

fn endpoint_from<'a>(
    card: &'a Value,
    title_run: Option<&'a Value>,
    kind: &str,
    id_key: &str,
) -> Option<&'a Value> {
    let mut candidates = vec![
        card.get("onTap"),
        title_run.and_then(|run| run.get("navigationEndpoint")),
        card.get("navigationEndpoint"),
    ];
    let play_button = record(
        card,
        &[
            "thumbnailOverlay",
            "musicItemThumbnailOverlayRenderer",
            "content",
            "musicPlayButtonRenderer",
        ],
    );
    candidates.push(play_button.and_then(|button| button.get("playNavigationEndpoint")));
    for button in items(card, "buttons") {
        let renderer = object(button, "buttonRenderer");
        candidates.push(renderer.and_then(|renderer| renderer.get("command")));
        candidates.push(renderer.and_then(|renderer| renderer.get("navigationEndpoint")));
    }
    candidates
        .into_iter()
        .flatten()
        .filter_map(|candidate| object(candidate, kind))
        .find(|endpoint| str_of(endpoint, id_key).is_some())
}

fn plain_subtitle_artist(runs: &[&Value]) -> Vec<TrackArtist> {
    runs.iter()
        .map(|run| str_of(run, "text").map_or("", str::trim))
        .find(|text| {
            !text.is_empty()
                && *text != "•"
                && !["video", "song", "episode"].contains(&text.to_lowercase().as_str())
                && !is_play_count_text(text)
                && !MONTHLY
                    .as_ref()
                    .is_some_and(|monthly| monthly.is_match(text))
                && parse_duration_ms(text).is_none()
        })
        .map(|name| TrackArtist {
            id: None,
            name: name.to_owned(),
        })
        .into_iter()
        .collect()
}

/// A `musicCardShelfRenderer`, wrapped or bare.
pub fn map_card_shelf(raw: &Value) -> Option<SearchResult> {
    let card = object(raw, "musicCardShelfRenderer").or_else(|| {
        (raw.get("title").is_some() && (raw.get("onTap").is_some() || raw.get("buttons").is_some()))
            .then_some(raw)
    })?;
    let title_run = runs(card.get("title")).first().copied();
    let title = get_text(card.get("title"))?;

    let browse = endpoint_from(card, title_run, "browseEndpoint", "browseId");
    let watch = endpoint_from(card, title_run, "watchEndpoint", "videoId");
    let kind = page_type(browse);
    let browse_id = browse.and_then(|browse| str_of(browse, "browseId"));
    let subtitle = runs(card.get("subtitle"));
    let is_artist = is_music_artist(kind);
    let cover = cover_from_thumbnail(card.get("thumbnail"), is_artist);

    if let Some(id) = browse_id.map(str::to_owned) {
        match kind {
            Some("MUSIC_PAGE_TYPE_ARTIST") => {
                return Some(SearchResult::Artist {
                    id,
                    name: title,
                    cover,
                });
            }
            Some("MUSIC_PAGE_TYPE_ALBUM") => {
                return Some(SearchResult::Album {
                    id,
                    title,
                    artists: runs_to_artists(&subtitle, is_music_artist),
                    year: subtitle
                        .iter()
                        .find_map(|run| str_of(run, "text").and_then(as_year)),
                    cover,
                });
            }
            Some("MUSIC_PAGE_TYPE_PLAYLIST") => {
                let author = subtitle
                    .iter()
                    .map(|run| str_of(run, "text").map_or("", str::trim))
                    .find(|text| !text.is_empty())
                    .map(str::to_owned);
                return Some(SearchResult::Playlist {
                    id,
                    title,
                    author,
                    cover,
                });
            }
            _ => {}
        }
    }

    let video_id = str_of(watch?, "videoId")?;
    let mut artists = runs_to_artists(&subtitle, is_artist_page);
    if artists.is_empty() {
        artists = plain_subtitle_artist(&subtitle);
    }
    if artists.is_empty() {
        artists.push(TrackArtist {
            id: None,
            name: "Unknown".to_owned(),
        });
    }
    Some(SearchResult::Track(Track {
        id: video_id.to_owned(),
        title,
        artists,
        album: runs_to_album(&subtitle),
        duration_ms: duration_from_runs(&subtitle),
        cover,
        explicit: has_explicit_badge(card),
        plays: plays_from_runs(&subtitle),
        ..Track::default()
    }))
}
