//! A `search` answer as results (`search.ts`).

use std::collections::HashSet;

use serde_json::Value;

use super::{
    card::map_card_shelf,
    text::{browse_endpoint, get_text, is_music_artist, page_type, runs, runs_to_artists},
    thumbnail::cover_from_thumbnail,
    track::map_innertube_track,
};
use crate::{
    innertube::json::{items, object, record, str_of},
    models::{SearchResult, TrackArtist},
};

/// Kind and id of a result: two hits with the same key are the same thing.
pub fn result_key(result: &SearchResult) -> (u8, String) {
    match result {
        SearchResult::Track(track) => (0, track.id.clone()),
        SearchResult::Artist { id, .. } => (1, id.clone()),
        SearchResult::Album { id, .. } => (2, id.clone()),
        SearchResult::Playlist { id, .. } => (3, id.clone()),
    }
}

/// An artist, album or playlist row: a browse endpoint and no video.
fn map_list_row(raw: &Value) -> Option<SearchResult> {
    let renderer = object(raw, "musicResponsiveListItemRenderer")?;
    let endpoint = browse_endpoint(renderer);
    let column_text = |index: usize| {
        record(
            items(renderer, "flexColumns").get(index)?,
            &["musicResponsiveListItemFlexColumnRenderer", "text"],
        )
    };
    let title = get_text(column_text(0))?;
    let id = str_of(endpoint?, "browseId")?.to_owned();
    let metadata = runs(column_text(1));
    let thumbnail = renderer.get("thumbnail");
    match page_type(endpoint)? {
        "MUSIC_PAGE_TYPE_ARTIST" => Some(SearchResult::Artist {
            id,
            name: title,
            cover: cover_from_thumbnail(thumbnail, true),
        }),
        "MUSIC_PAGE_TYPE_ALBUM" => Some(SearchResult::Album {
            id,
            title,
            artists: runs_to_artists(&metadata, is_music_artist),
            year: metadata
                .iter()
                .find_map(|run| str_of(run, "text").and_then(super::text::as_year)),
            cover: cover_from_thumbnail(thumbnail, false),
        }),
        "MUSIC_PAGE_TYPE_PLAYLIST" => Some(SearchResult::Playlist {
            id,
            title,
            author: metadata
                .iter()
                .map(|run| str_of(run, "text").map_or("", str::trim))
                .find(|text| !text.is_empty())
                .map(str::to_owned),
            cover: cover_from_thumbnail(thumbnail, false),
        }),
        _ => None,
    }
}

pub fn map_innertube_search_result(
    raw: &Value,
    fallback_artists: &[TrackArtist],
) -> Option<SearchResult> {
    map_card_shelf(raw)
        .or_else(|| map_innertube_track(raw, fallback_artists).map(SearchResult::Track))
        .or_else(|| map_list_row(raw))
}

fn card_artists(card: Option<SearchResult>) -> Vec<TrackArtist> {
    match card {
        Some(SearchResult::Artist { id, name, .. }) => vec![TrackArtist { id: Some(id), name }],
        Some(SearchResult::Track(track)) => track.artists,
        Some(SearchResult::Album { artists, .. }) => artists,
        _ => Vec::new(),
    }
}

/// The rows of a search page, each with the artists its card lends it.
fn entries(response: &Value) -> Vec<(&Value, Vec<TrackArtist>)> {
    let sections = record(response, &["contents", "tabbedSearchResultsRenderer"])
        .and_then(|results| items(results, "tabs").first())
        .and_then(|tab| record(tab, &["tabRenderer", "content", "sectionListRenderer"]))
        .map_or(&[][..], |list| items(list, "contents"));
    let mut entries = Vec::new();
    for section in sections {
        if let Some(card) = object(section, "musicCardShelfRenderer") {
            let artists = card_artists(map_card_shelf(section));
            entries.push((card, Vec::new()));
            entries.extend(
                items(card, "contents")
                    .iter()
                    .map(|item| (item, artists.clone())),
            );
            continue;
        }
        let shelf = object(section, "musicShelfRenderer")
            .and_then(|shelf| shelf.get("contents"))
            .and_then(Value::as_array);
        let rows = match shelf {
            Some(rows) => rows.as_slice(),
            None => object(section, "itemSectionRenderer")
                .map_or(&[][..], |section| items(section, "contents")),
        };
        entries.extend(rows.iter().map(|item| (item, Vec::new())));
    }
    entries
}

/// Every row of the first page, unmapped.
pub fn get_search_items(response: &Value) -> Vec<&Value> {
    entries(response)
        .into_iter()
        .map(|(item, _)| item)
        .collect()
}

pub fn map_search_response(response: &Value) -> Vec<SearchResult> {
    let mut seen = HashSet::new();
    entries(response)
        .into_iter()
        .filter_map(|(item, artists)| map_innertube_search_result(item, &artists))
        .filter(|result| seen.insert(result_key(result)))
        .collect()
}
