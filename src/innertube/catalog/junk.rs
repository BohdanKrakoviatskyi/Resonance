//! Upload noise in titles (`shared/media/matching/junk.ts`).

use std::sync::LazyLock;

use regex::Regex;

use super::{phonetic::normalize_track_string, version_tags::VERSION_PATTERNS};
use crate::innertube::mappers::pattern;

pub(crate) const JUNK_SOURCES: [&str; 9] = [
    r"(?i)\.(?:mp3|wav|flac|m4a|aac|ogg)(?-u:\b)",
    r"(?i)(?:\(|\[|\{)?\s*(?:tgk|tg|t\.me|vk\.com|soundcloud\.com|soundcloud|instagram\.com|instagram|insta|inst|twitter\.com|x\.com)\s*[:/]?\s*[^)\]}]+(?:\)|\]|\})?",
    r"(?i)@[A-Za-z0-9_.-]+",
    r"(?i)(?:\(|\[|\{)?\s*(?:prod(?:uced)?\s+by|beat\s+by|prod(?-u:\b)\.?|beat(?-u:\b)\.?)\s*[:/]?\s*[^)\]}]+(?:\)|\]|\})?",
    r"(?i)(?:\(|\[|\{)\s*(?:free\s*(?:dl|download)|download(?:\s*link)?|free\s*beat|link\s+in\s+(?:bio|desc(?:ription)?)|out\s+now|stream\s+now|buy\s+now|premiere|exclusive|clip\s+officiel|official\s+video|official\s+audio|official\s+music\s+video|music\s+video|lyric\s+video|visualizer|official\s+visualizer|audio\s+visualizer|og\s+version|og\s+beat|full\s+version|hq|hd|4k)[^)\]}]*[)\]}]",
    r"(?i)\s*[(\[{]\s*(?:remaster(?:ed)?(?:\s*[0-9]{4})?|ремастеринг(?:\s*[0-9]{4})?|deluxe(?:\s+edition)?|anniversary(?:\s+edition)?|original\s+mix|album\s+version|single\s+version|ost|soundtrack|из\s+(?:телесериала|фильма|к/ф)[^)\]}]*)[^)\]}]*[)\]}]",
    r"(?i)\s*[-–—|]\s*(?:out\s+now|premiere|exclusive|free\s*dl|official\s*video|visualizer|audio|remaster(?:ed)?|ремастеринг|prod\s+by[^\s]+).*$",
    r"\*+[^*]+\*+",
    r"\(\s*\)|\[\s*\]|\{\s*\}",
];

static JUNK: LazyLock<Vec<Regex>> =
    LazyLock::new(|| JUNK_SOURCES.into_iter().filter_map(pattern).collect());
static FEATURING: LazyLock<Option<Regex>> =
    LazyLock::new(|| pattern(r"(?i)[(\[{]?\s*(?:feat\.?|ft\.?|with)\s+[^)\]}]+[)\]}]?"));
static SUFFIX: LazyLock<Option<Regex>> = LazyLock::new(|| {
    pattern(
        r"(?i)\s*[-–—]\s*(?:mono|stereo|remaster(?:ed)?(?:\s*[0-9]{4})?|ремастеринг|live(?:\s+at[^)]+)?|acoustic|instrumental|radio\s+edit|single\s+version|original\s+mix|album\s+version)(?-u:\b).*$",
    )
});

pub fn strip_junk(value: &str) -> String {
    let stripped = JUNK.iter().fold(value.to_owned(), |result, junk| {
        junk.replace_all(&result, "").into_owned()
    });
    stripped.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The title without featured artists, version words and upload noise, normalized.
pub fn clean_base_title(value: &str) -> String {
    let mut result = strip_junk(value);
    for pattern in [&FEATURING, &SUFFIX].into_iter().filter_map(|p| p.as_ref()) {
        result = pattern.replace_all(&result, "").into_owned();
    }
    for (_, version) in VERSION_PATTERNS.iter() {
        // the originals are not global: only the first mention goes
        result = version.replace(&result, "").into_owned();
    }
    normalize_track_string(&result)
}
