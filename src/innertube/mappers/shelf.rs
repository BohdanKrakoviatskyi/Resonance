//! Titled rows of `FEmusic_home` and `FEmusic_charts` (no original file).

use std::collections::HashSet;

use serde_json::Value;

use super::{
    plays::plays_from_runs,
    search::{map_innertube_search_result, result_key},
    text::{
        browse_endpoint, get_text, is_artist_page, is_music_artist, page_type, runs, runs_to_album,
        runs_to_artists, year_from_runs,
    },
    thumbnail::{cover_from_thumbnail, video_thumbnail_cover},
    track::{fallback_artists_from_runs, has_explicit_badge},
};
use crate::{
    innertube::json::{items, object, record, str_of},
    models::{SearchResult, Shelf, Track},
};

/// A square card: a song or video, artist, album or playlist.
pub fn map_two_row_item(raw: &Value) -> Option<SearchResult> {
    let item = object(raw, "musicTwoRowItemRenderer")?;
    let title = get_text(item.get("title"))?;
    let subtitle = runs(item.get("subtitle"));
    let thumbnail = item.get("thumbnailRenderer");

    if let Some(video_id) = record(item, &["navigationEndpoint", "watchEndpoint"])
        .and_then(|watch| str_of(watch, "videoId"))
    {
        let mut artists = runs_to_artists(&subtitle, is_artist_page);
        if artists.is_empty() {
            artists = fallback_artists_from_runs(&subtitle);
        }
        return Some(SearchResult::Track(Track {
            id: video_id.to_owned(),
            title,
            artists,
            album: runs_to_album(&subtitle),
            cover: cover_from_thumbnail(thumbnail, false)
                .or_else(|| Some(video_thumbnail_cover(video_id))),
            explicit: has_explicit_badge(item),
            plays: plays_from_runs(&subtitle),
            ..Track::default()
        }));
    }

    let endpoint = browse_endpoint(item);
    let id = str_of(endpoint?, "browseId")?.to_owned();
    match page_type(endpoint)? {
        "MUSIC_PAGE_TYPE_ARTIST" | "MUSIC_PAGE_TYPE_USER_CHANNEL" => Some(SearchResult::Artist {
            id,
            name: title,
            cover: cover_from_thumbnail(thumbnail, true),
        }),
        "MUSIC_PAGE_TYPE_ALBUM" => Some(SearchResult::Album {
            id,
            title,
            artists: runs_to_artists(&subtitle, is_music_artist),
            year: year_from_runs(item.get("subtitle")),
            cover: cover_from_thumbnail(thumbnail, false),
        }),
        "MUSIC_PAGE_TYPE_PLAYLIST" => Some(SearchResult::Playlist {
            id,
            title,
            author: get_text(item.get("subtitle")),
            cover: cover_from_thumbnail(thumbnail, false),
        }),
        _ => None,
    }
}

/// A carousel or list shelf; `None` for other sections and for shelves with nothing to show.
pub fn map_shelf(section: &Value) -> Option<Shelf> {
    let (title, contents) = if let Some(carousel) = object(section, "musicCarouselShelfRenderer") {
        let header = record(
            carousel,
            &["header", "musicCarouselShelfBasicHeaderRenderer"],
        )?;
        (get_text(header.get("title"))?, items(carousel, "contents"))
    } else {
        let shelf = object(section, "musicShelfRenderer")?;
        (get_text(shelf.get("title"))?, items(shelf, "contents"))
    };
    let mut seen = HashSet::new();
    let items: Vec<SearchResult> = contents
        .iter()
        .filter_map(|raw| map_two_row_item(raw).or_else(|| map_innertube_search_result(raw, &[])))
        .filter(|result| seen.insert(result_key(result)))
        .collect();
    (!items.is_empty()).then_some(Shelf { title, items })
}
