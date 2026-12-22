//! Artist pages and their discography (`artist.ts`).

use std::{collections::HashSet, sync::LazyLock};

use regex::Regex;
use serde_json::Value;

use super::{
    collection::{map_browse_tracks, microformat_cover},
    monthly_listeners::{is_verified_artist, parse_monthly_listeners_count},
    pattern,
    text::{browse_endpoint, get_text, page_type, runs, year_from_runs},
    thumbnail::cover_from_thumbnail,
    track::has_explicit_badge,
};
use crate::{
    innertube::json::{find_object, items, object, record, str_of, trimmed, walk_records},
    models::{ArtistDetails, Release, ReleaseType, TrackArtist},
};

static LISTENERS: LazyLock<Option<Regex>> = LazyLock::new(|| {
    pattern(
        r"(?i)[0-9.,]+[KMB]?\s*(?:monthly (?:audience|listeners)|слушателей за месяц|слухачів за місяць)",
    )
});

/// A page behind a "more" link.
#[derive(Clone, Debug, PartialEq)]
pub struct ArtistBrowse {
    pub browse_id: String,
    pub params: Option<String>,
}

/// The full discography pages an artist page links to.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DiscographyBrowses {
    pub albums: Option<ArtistBrowse>,
    pub singles: Option<ArtistBrowse>,
}

#[derive(Clone, Copy, PartialEq)]
enum ReleaseShelf {
    Albums,
    Singles,
}

fn browse_of(endpoint: &Value) -> Option<ArtistBrowse> {
    Some(ArtistBrowse {
        browse_id: str_of(endpoint, "browseId")?.to_owned(),
        params: str_of(endpoint, "params").map(str::to_owned),
    })
}

fn artist_header(body: &Value) -> Option<&Value> {
    [
        "musicImmersiveHeaderRenderer",
        "musicVisualHeaderRenderer",
        "musicHeaderRenderer",
        "musicResponsiveHeaderRenderer",
    ]
    .into_iter()
    .find_map(|key| find_object(body, key))
}

fn monthly_listeners(header: &Value) -> Option<String> {
    if let Some(direct) = get_text(header.get("monthlyListenerCount")) {
        return Some(direct);
    }
    let label = record(
        header,
        &["monthlyListenerCount", "accessibility", "accessibilityData"],
    )
    .and_then(|data| trimmed(data, "label"));
    if let Some(label) = label {
        return Some(label.to_owned());
    }
    ["subtitle", "secondSubtitle"].into_iter().find_map(|key| {
        let text = get_text(header.get(key))?;
        let found = LISTENERS.as_ref()?.find(&text)?;
        Some(found.as_str().to_owned())
    })
}

fn subscribers(header: &Value) -> Option<u64> {
    let button = record(header, &["subscriptionButton", "subscribeButtonRenderer"])?;
    parse_monthly_listeners_count(&get_text(button.get("subscriberCountText"))?)
}

fn release_item(raw: &Value) -> Option<Release> {
    let item = object(raw, "musicTwoRowItemRenderer")?;
    let endpoint = runs(item.get("title"))
        .first()
        .and_then(|run| browse_endpoint(run))
        .or_else(|| browse_endpoint(item));
    let title = get_text(item.get("title"))?;
    if page_type(endpoint) != Some("MUSIC_PAGE_TYPE_ALBUM") {
        return None;
    }
    Some(Release {
        id: str_of(endpoint?, "browseId")?.to_owned(),
        title,
        year: year_from_runs(item.get("subtitle")),
        cover: cover_from_thumbnail(item.get("thumbnailRenderer"), false),
        explicit: has_explicit_badge(item),
        ..Release::default()
    })
}

fn single_type(raw: &Value) -> ReleaseType {
    let item = object(raw, "musicTwoRowItemRenderer");
    let first = runs(item.and_then(|item| item.get("subtitle")))
        .first()
        .and_then(|run| str_of(run, "text"))
        .map(|text| text.trim().to_lowercase());
    if first.as_deref() == Some("ep") {
        ReleaseType::Ep
    } else {
        ReleaseType::Single
    }
}

fn carousel_header(carousel: &Value) -> Option<&Value> {
    record(
        carousel,
        &["header", "musicCarouselShelfBasicHeaderRenderer"],
    )
}

// the artist page's album and single carousels; other carousels are left out
fn release_carousels(body: &Value) -> Vec<(ReleaseShelf, &Value)> {
    let mut found = Vec::new();
    walk_records(body, &mut |record| {
        let Some(carousel) = object(record, "musicCarouselShelfRenderer") else {
            return false;
        };
        let title = carousel_header(carousel)
            .and_then(|header| get_text(header.get("title")))
            .map(|title| title.to_lowercase());
        match title.as_deref() {
            Some("albums") => found.push((ReleaseShelf::Albums, carousel)),
            Some("singles & eps") => found.push((ReleaseShelf::Singles, carousel)),
            _ => {}
        }
        true
    });
    found
}

/// Releases of `raw` items, once each; `singles` marks them single or EP.
fn releases<'a>(
    raw: impl Iterator<Item = &'a Value>,
    singles: bool,
    seen: &mut HashSet<String>,
) -> Vec<Release> {
    raw.filter_map(|raw| {
        let mut release = release_item(raw)?;
        if singles {
            release.release_type = single_type(raw);
        }
        seen.insert(release.id.clone()).then_some(release)
    })
    .collect()
}

pub fn map_artist_details(id: &str, body: &Value) -> Option<ArtistDetails> {
    let header = artist_header(body)?;
    let name = get_text(header.get("title"))?;
    let monthly_listeners = monthly_listeners(header);
    let mut albums = Vec::new();
    let mut singles = Vec::new();
    let mut seen = HashSet::new();
    for (kind, carousel) in release_carousels(body) {
        let contents = items(carousel, "contents").iter();
        match kind {
            ReleaseShelf::Albums => albums.extend(releases(contents, false, &mut seen)),
            ReleaseShelf::Singles => singles.extend(releases(contents, true, &mut seen)),
        }
    }
    let credit = [TrackArtist {
        id: Some(id.to_owned()),
        name: name.clone(),
    }];
    Some(ArtistDetails {
        id: id.to_owned(),
        verified: is_verified_artist(monthly_listeners.as_deref()),
        cover: microformat_cover(body, true)
            .or_else(|| cover_from_thumbnail(header.get("thumbnail"), true)),
        monthly_listeners,
        followers: subscribers(header),
        bio: get_text(header.get("description")),
        tracks: map_browse_tracks(body, &credit, false),
        albums,
        singles,
        name,
    })
}

/// The full songs list behind the top songs shelf.
pub fn artist_top_songs_browse(body: &Value) -> Option<ArtistBrowse> {
    let mut found = None;
    walk_records(body, &mut |record| {
        if found.is_some() {
            return true;
        }
        let Some(shelf) = object(record, "musicShelfRenderer") else {
            return false;
        };
        let endpoint = runs(shelf.get("title"))
            .first()
            .and_then(|run| browse_endpoint(run))
            .or_else(|| {
                crate::innertube::json::record(shelf, &["bottomEndpoint", "browseEndpoint"])
            });
        found = endpoint.and_then(browse_of);
        found.is_some()
    });
    found
}

/// The pages behind the carousels' "more" links: they hold every release.
pub fn artist_discography_browses(body: &Value) -> DiscographyBrowses {
    let mut found = DiscographyBrowses::default();
    for (kind, carousel) in release_carousels(body) {
        let Some(header) = carousel_header(carousel) else {
            continue;
        };
        let endpoint = runs(header.get("title"))
            .first()
            .and_then(|run| browse_endpoint(run))
            .or_else(|| {
                record(header, &["moreContentButton", "buttonRenderer"]).and_then(browse_endpoint)
            });
        if page_type(endpoint) != Some("MUSIC_PAGE_TYPE_ARTIST_DISCOGRAPHY") {
            continue;
        }
        let slot = match kind {
            ReleaseShelf::Albums => &mut found.albums,
            ReleaseShelf::Singles => &mut found.singles,
        };
        if slot.is_none() {
            *slot = endpoint.and_then(browse_of);
        }
    }
    found
}

fn discography_items(body: &Value) -> Vec<&Value> {
    let mut found = Vec::new();
    walk_records(body, &mut |record| {
        let Some(grid) = object(record, "gridRenderer") else {
            return false;
        };
        found.extend(items(grid, "items"));
        true
    });
    found
}

/// Every album of an albums discography page, in its order.
pub fn map_discography_albums(body: &Value) -> Vec<Release> {
    releases(
        discography_items(body).into_iter(),
        false,
        &mut HashSet::new(),
    )
}

/// Every single and EP of a singles discography page, in its order.
pub fn map_discography_singles(body: &Value) -> Vec<Release> {
    releases(
        discography_items(body).into_iter(),
        true,
        &mut HashSet::new(),
    )
}
