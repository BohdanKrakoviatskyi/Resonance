//! "remix", "slowed", "live" and the like (`shared/media/matching/versionTags.ts`).
//!
//! `(?-u:\b)` is JavaScript's ASCII word boundary, kept as the original behaves.

use std::{collections::BTreeSet, sync::LazyLock};

use regex::Regex;

use crate::innertube::mappers::pattern;

const SOURCES: [(&str, &str); 15] = [
    ("remix", r"remix(?:ed)?|ремикс|rmx"),
    ("vip", r"vip|v\.i\.p\.?"),
    ("flip", r"flip|флип"),
    ("bootleg", r"bootleg|бутлег"),
    ("mashup", r"mash\s*up|мэшап|мешап"),
    ("edit", r"(?:radio|club|extended)?\s*edit|эдит"),
    ("slowed", r"slowed(?:\s*(?:\+|&|and)\s*reverb)?|слоу"),
    ("reverb", r"reverb|реверб"),
    (
        "sped_up",
        r"sp(?:ed|eed)\s*up|sp(?:ed|eed)up|спид\s*ап|спидап",
    ),
    ("nightcore", r"nightcore|найткор"),
    ("instrumental", r"instrumental|инструментал|inst(?-u:\b)\.?"),
    ("acoustic", r"acoustic|акустика"),
    ("live", r"live(?:\s+at[^)]+)?|лайв|концерт"),
    ("cover", r"cover|кавер"),
    ("bass_boosted", r"bass\s*boost(?:ed)?|басс\s*буст"),
];

pub static VERSION_PATTERNS: LazyLock<Vec<(&str, Regex)>> = LazyLock::new(|| {
    SOURCES
        .iter()
        .filter_map(|(tag, words)| {
            let source = format!(r"(?i)(?-u:\b)({words})(?-u:\b)");
            Some((*tag, pattern(&source)?))
        })
        .collect()
});

pub type Tags = BTreeSet<&'static str>;

pub fn version_tags(value: &str) -> Tags {
    VERSION_PATTERNS
        .iter()
        .filter(|(_, pattern)| pattern.is_match(value))
        .map(|(tag, _)| *tag)
        .collect()
}

#[derive(Debug, PartialEq, Eq)]
pub struct VersionComparison {
    pub matches: bool,
    pub penalty: i32,
    pub bonus: i32,
}

pub fn compare_version_tags(source: &Tags, candidate: &Tags) -> VersionComparison {
    let (matches, penalty, bonus) = if source.is_empty() && candidate.is_empty() {
        (true, 0, 5)
    } else if source.intersection(candidate).next().is_some() {
        (true, 0, 15)
    } else {
        (false, 50, 0)
    };
    VersionComparison {
        matches,
        penalty,
        bonus,
    }
}
