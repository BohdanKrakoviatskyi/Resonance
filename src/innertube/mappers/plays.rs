//! Play and view counts (`plays.ts`).

use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use super::pattern;
use crate::innertube::json::str_of;

// youtube music writes counts in english (every request asks hl=en): "1.6B plays",
// "884M views", "735K views", "1,234 plays", "1 play"; the accessibility label spells
// the unit out: "1.6 billion plays"
static COUNT: LazyLock<Option<Regex>> = LazyLock::new(|| {
    pattern(
        r"(?i)^([0-9][0-9,]*(?:\.[0-9]+)?)\s*(k|m|b|thousand|million|billion)?\s+(?:plays?|views?)$",
    )
});

/// The number in "1.6B plays", as rounded as the text; `None` for any other text.
pub fn parse_play_count(text: &str) -> Option<u64> {
    let captures = COUNT.as_ref()?.captures(text.trim())?;
    let value: f64 = captures.get(1)?.as_str().replace(',', "").parse().ok()?;
    let multiplier = match captures.get(2).map(|unit| unit.as_str().to_lowercase()) {
        Some(unit) => match unit.as_str() {
            "k" | "thousand" => 1e3,
            "m" | "million" => 1e6,
            _ => 1e9,
        },
        None => 1.0,
    };
    value
        .is_finite()
        .then(|| (value * multiplier).round() as u64)
}

/// True for a run that is a count, which is never an artist or an album.
pub fn is_play_count_text(text: &str) -> bool {
    parse_play_count(text).is_some()
}

/// The first count among the runs of a row.
pub fn plays_from_runs(runs: &[&Value]) -> Option<u64> {
    runs.iter()
        .find_map(|run| str_of(run, "text").and_then(parse_play_count))
}
