//! Runs, texts and browse endpoints (`text.ts`).

use serde_json::Value;

use crate::{
    innertube::json::{items, object, record, str_of},
    models::{AlbumRef, TrackArtist},
};

/// The objects of `value.runs`.
pub fn runs(value: Option<&Value>) -> Vec<&Value> {
    value.map_or_else(Vec::new, |value| {
        items(value, "runs")
            .iter()
            .filter(|run| run.is_object())
            .collect()
    })
}

/// `simpleText`, or the runs joined; `None` when blank.
pub fn get_text(value: Option<&Value>) -> Option<String> {
    let value = value?;
    if let Some(simple) = str_of(value, "simpleText").map(str::trim)
        && !simple.is_empty()
    {
        return Some(simple.to_owned());
    }
    let joined: String = runs(Some(value))
        .iter()
        .filter_map(|run| str_of(run, "text"))
        .collect();
    Some(joined.trim().to_owned()).filter(|text| !text.is_empty())
}

pub fn browse_endpoint(value: &Value) -> Option<&Value> {
    record(value, &["navigationEndpoint", "browseEndpoint"])
}

pub fn page_type(endpoint: Option<&Value>) -> Option<&str> {
    let config = record(
        endpoint?,
        &[
            "browseEndpointContextSupportedConfigs",
            "browseEndpointContextMusicConfig",
        ],
    )?;
    str_of(config, "pageType")
}

pub fn run_page_type(run: &Value) -> Option<&str> {
    page_type(browse_endpoint(run))
}

pub fn is_artist_page(page_type: Option<&str>) -> bool {
    matches!(
        page_type,
        Some("MUSIC_PAGE_TYPE_ARTIST" | "MUSIC_PAGE_TYPE_USER_CHANNEL")
    )
}

/// Only real artist pages, no channels.
pub fn is_music_artist(page_type: Option<&str>) -> bool {
    page_type == Some("MUSIC_PAGE_TYPE_ARTIST")
}

/// The runs linking to a page `accept` takes.
pub fn runs_to_artists(runs: &[&Value], accept: fn(Option<&str>) -> bool) -> Vec<TrackArtist> {
    runs.iter()
        .filter_map(|run| {
            let endpoint = browse_endpoint(run);
            let name = str_of(run, "text").map_or("", str::trim);
            let id = endpoint.and_then(|endpoint| str_of(endpoint, "browseId"))?;
            (accept(page_type(endpoint)) && !name.is_empty()).then(|| TrackArtist {
                id: Some(id.to_owned()),
                name: name.to_owned(),
            })
        })
        .collect()
}

pub fn runs_to_album(runs: &[&Value]) -> Option<AlbumRef> {
    let run = runs
        .iter()
        .find(|run| run_page_type(run) == Some("MUSIC_PAGE_TYPE_ALBUM"))?;
    let endpoint = object(run, "navigationEndpoint")?.get("browseEndpoint")?;
    Some(AlbumRef {
        id: str_of(endpoint, "browseId")?.to_owned(),
        title: str_of(run, "text")?.to_owned(),
    })
}

/// A run of exactly four digits.
pub fn as_year(text: &str) -> Option<u32> {
    (text.len() == 4 && text.bytes().all(|byte| byte.is_ascii_digit()))
        .then(|| text.parse().ok())
        .flatten()
}

pub fn year_from_runs(value: Option<&Value>) -> Option<u32> {
    runs(value)
        .iter()
        .find_map(|run| str_of(run, "text").and_then(as_year))
}
