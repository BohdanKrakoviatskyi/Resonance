//! Artwork urls and sizes (`thumbnail.ts`).

use std::sync::LazyLock;

use regex::{NoExpand, Regex};
use serde_json::Value;

use super::pattern;
use crate::{
    innertube::json::{items, record, str_of},
    models::Cover,
};

static ARTWORK_HOST: LazyLock<Option<Regex>> =
    LazyLock::new(|| pattern(r"(?i)(?:[a-z0-9_-]+\.googleusercontent\.com|yt3\.ggpht\.com)"));
static WIDTH_HEIGHT: LazyLock<Option<Regex>> =
    LazyLock::new(|| pattern(r"=w[0-9]+-h[0-9]+(?:-[a-zA-Z0-9_-]+)*"));
static SQUARE_SIZE: LazyLock<Option<Regex>> =
    LazyLock::new(|| pattern(r"=s[0-9]+(?:-[a-zA-Z0-9_-]+)*"));

struct Entry<'a> {
    url: &'a str,
    width: u32,
    height: u32,
}

fn is_artwork_host(url: &str) -> bool {
    ARTWORK_HOST.as_ref().is_some_and(|host| host.is_match(url))
}

fn is_square(entry: &Entry) -> bool {
    if entry.width > 0 && entry.height > 0 {
        return entry.width == entry.height || is_artwork_host(entry.url);
    }
    is_artwork_host(entry.url)
}

/// Rewrites an artwork url to a square of `size` px; 0 asks for the original.
pub fn to_square_artwork_url(url: &str, size: u32) -> String {
    if !is_artwork_host(url) {
        return url.to_owned();
    }
    let suffix = if size == 0 {
        "=s0".to_owned()
    } else {
        format!("=w{size}-h{size}-l90-rj")
    };
    for sized in [&WIDTH_HEIGHT, &SQUARE_SIZE] {
        if let Some(sized) = sized.as_ref()
            && sized.is_match(url)
        {
            return sized.replace(url, NoExpand(&suffix)).into_owned();
        }
    }
    format!("{url}{suffix}")
}

fn entries(thumbnail: &Value) -> Vec<Entry<'_>> {
    let inner = record(thumbnail, &["musicThumbnailRenderer", "thumbnail"]).unwrap_or(thumbnail);
    let size = |entry: &Value, key: &str| {
        entry
            .get(key)
            .and_then(Value::as_u64)
            .map_or(0, |size| u32::try_from(size).unwrap_or(0))
    };
    items(inner, "thumbnails")
        .iter()
        .filter_map(|entry| {
            Some(Entry {
                url: str_of(entry, "url")?,
                width: size(entry, "width"),
                height: size(entry, "height"),
            })
        })
        .collect()
}

/// The best square artwork of a thumbnail: 512 px, or the original for an artist.
pub fn cover_from_thumbnail(thumbnail: Option<&Value>, is_artist: bool) -> Option<Cover> {
    let mut entries = entries(thumbnail?);
    entries.sort_by_key(|entry| std::cmp::Reverse(entry.width.max(entry.height)));
    if let Some(square) = entries.iter().find(|entry| is_square(entry)) {
        let size = if is_artist { 0 } else { 512 };
        let dimension = if size == 0 {
            square.width.max(1024)
        } else {
            size
        };
        return Some(Cover {
            url: to_square_artwork_url(square.url, size),
            width: Some(dimension),
            height: Some(dimension),
        });
    }
    let fallback = entries.first()?;
    let url = if is_artist && is_artwork_host(fallback.url) {
        to_square_artwork_url(fallback.url, 0)
    } else {
        fallback.url.to_owned()
    };
    Some(Cover {
        url,
        width: Some(fallback.width).filter(|width| *width > 0),
        height: Some(fallback.height).filter(|height| *height > 0),
    })
}

pub fn video_thumbnail_cover(video_id: &str) -> Cover {
    Cover {
        url: format!("https://i.ytimg.com/vi/{video_id}/hqdefault.jpg"),
        width: Some(480),
        height: Some(360),
    }
}
