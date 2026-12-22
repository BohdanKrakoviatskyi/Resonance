//! Search: three requests merged for songs, two for the other kinds (`search.ts`).

use std::collections::{HashMap, HashSet};

use serde_json::json;

use super::{
    ranking::{is_junk_video, matches_query_well},
    same_recording::without_repeated_recordings,
    transport::{Live, Transport},
};
use crate::{
    innertube::{
        Result,
        mappers::search::{map_search_response, result_key},
    },
    models::{SearchResult, SearchType, Track},
};

/// The filter chips of YouTube Music's search.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchFilter {
    Track,
    Video,
    Artist,
    Album,
    Playlist,
}

impl SearchFilter {
    fn params(self) -> &'static str {
        match self {
            Self::Track => "EgWKAQIIAWoKEAkQBRAKEAMQBA%3D%3D",
            Self::Video => "EgWKAQIQAWoKEAkQBRAKEAMQBA%3D%3D",
            Self::Artist => "EgWKAQIgAWoKEAkQBRAKEAMQBA%3D%3D",
            Self::Album => "EgWKAQIYAWoKEAkQBRAKEAMQBA%3D%3D",
            Self::Playlist => "EgWKAQIoAWoKEAkQBRAKEAMQBA%3D%3D",
        }
    }
}

async fn raw(
    transport: &impl Transport,
    query: &str,
    filter: Option<SearchFilter>,
) -> Result<Vec<SearchResult>> {
    let mut body = json!({ "query": query });
    if let Some(filter) = filter {
        body["params"] = filter.params().into();
    }
    Ok(map_search_response(&transport.post("search", body).await?))
}

/// One InnerTube search: every hit of its first page, in page order.
pub async fn search_raw(query: &str, filter: Option<SearchFilter>) -> Result<Vec<SearchResult>> {
    raw(&Live, query, filter).await
}

fn only_tracks(results: Vec<SearchResult>) -> Vec<Track> {
    results
        .into_iter()
        .filter_map(|result| match result {
            SearchResult::Track(track) => Some(track),
            _ => None,
        })
        .collect()
}

fn matches(query: &str, track: &Track) -> bool {
    let artists: Vec<&str> = track.artists.iter().map(|a| a.name.as_str()).collect();
    matches_query_well(query, &track.title, &artists)
}

/// Keeps the first of each hit; a track without a duration takes its twin from the song search.
#[derive(Default)]
struct Collector {
    enrichment: HashMap<String, Track>,
    seen: HashSet<(u8, String)>,
    results: Vec<SearchResult>,
}

impl Collector {
    fn add(&mut self, item: SearchResult) {
        if !self.seen.insert(result_key(&item)) {
            return;
        }
        let item = match item {
            SearchResult::Track(track) => {
                SearchResult::Track(match self.enrichment.get(&track.id) {
                    Some(detailed) if detailed.duration_ms > 0 && track.duration_ms == 0 => {
                        detailed.clone()
                    }
                    _ => track,
                })
            }
            other => other,
        };
        self.results.push(item);
    }
}

async fn tracks_and_mixed(
    transport: &impl Transport,
    query: &str,
    include_mixed: bool,
) -> Result<Vec<SearchResult>> {
    let (mixed, tracks, videos) = futures::join!(
        raw(transport, query, None),
        raw(transport, query, Some(SearchFilter::Track)),
        raw(transport, query, Some(SearchFilter::Video)),
    );
    if let (Err(first), Err(_), Err(_)) = (&mixed, &tracks, &videos) {
        return Err(first.clone());
    }
    let mixed = mixed.unwrap_or_default();
    let tracks = only_tracks(tracks.unwrap_or_default());
    let videos = only_tracks(videos.unwrap_or_default());

    let mut collector = Collector {
        enrichment: tracks
            .iter()
            .chain(&videos)
            .map(|track| (track.id.clone(), track.clone()))
            .collect(),
        ..Collector::default()
    };
    let top = mixed.first().cloned();
    let (good, rest): (Vec<Track>, Vec<Track>) =
        tracks.into_iter().partition(|track| matches(query, track));

    if include_mixed
        && let Some(top) = top.as_ref()
        && !matches!(top, SearchResult::Track(_))
    {
        collector.add(top.clone());
    }
    good.into_iter()
        .for_each(|track| collector.add(SearchResult::Track(track)));
    if include_mixed {
        mixed.into_iter().for_each(|item| collector.add(item));
    } else if let Some(SearchResult::Track(top)) = top
        && matches(query, &top)
        && !is_junk_video(&top.title, query)
    {
        collector.add(SearchResult::Track(top));
    }
    videos
        .into_iter()
        .filter(|video| !is_junk_video(&video.title, query) && matches(query, video))
        .for_each(|video| collector.add(SearchResult::Track(video)));
    rest.into_iter()
        .for_each(|track| collector.add(SearchResult::Track(track)));
    Ok(collector.results)
}

async fn typed(
    transport: &impl Transport,
    query: &str,
    filter: SearchFilter,
    is_kind: fn(&SearchResult) -> bool,
) -> Result<Vec<SearchResult>> {
    let (mixed, typed) = futures::join!(
        raw(transport, query, None),
        raw(transport, query, Some(filter)),
    );
    if let (Err(first), Err(_)) = (&mixed, &typed) {
        return Err(first.clone());
    }
    let mut collector = Collector::default();
    if let Some(top) = mixed.unwrap_or_default().into_iter().next()
        && is_kind(&top)
    {
        collector.add(top);
    }
    typed
        .unwrap_or_default()
        .into_iter()
        .filter(|item| is_kind(item))
        .for_each(|item| collector.add(item));
    Ok(collector.results)
}

/// The merged search of the original, repeated recordings included.
pub async fn search_catalog(
    transport: &impl Transport,
    query: &str,
    kind: SearchType,
) -> Result<Vec<SearchResult>> {
    match kind {
        SearchType::All => tracks_and_mixed(transport, query, true).await,
        SearchType::Track => tracks_and_mixed(transport, query, false).await,
        SearchType::Artist => {
            typed(transport, query, SearchFilter::Artist, |item| {
                matches!(item, SearchResult::Artist { .. })
            })
            .await
        }
        SearchType::Album => {
            typed(transport, query, SearchFilter::Album, |item| {
                matches!(item, SearchResult::Album { .. })
            })
            .await
        }
        SearchType::Playlist => {
            typed(transport, query, SearchFilter::Playlist, |item| {
                matches!(item, SearchResult::Playlist { .. })
            })
            .await
        }
    }
}

/// A search as the app shows it: merged, one copy of each recording (`clientCatalog.search`).
pub async fn search(query: &str, kind: SearchType) -> Result<Vec<SearchResult>> {
    Ok(without_repeated_recordings(
        search_catalog(&Live, query, kind).await?,
    ))
}
