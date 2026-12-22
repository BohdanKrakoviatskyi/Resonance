//! Audience counts in any locale spelling (`monthlyListeners.ts`).

use std::sync::LazyLock;

use regex::Regex;

use super::pattern;

const VERIFIED_THRESHOLD: u64 = 50_000;

static ATTACHED: LazyLock<Option<Regex>> =
    LazyLock::new(|| pattern(r"([0-9][0-9.,]*)([KMBkmb])(?-u:\b)"));
static WORDED: LazyLock<Option<Regex>> = LazyLock::new(|| {
    pattern(
        r"(?i)([0-9.,\s]+)\s+(millions?|billions?|thousands?|млрд|млн|тыс|mln|bln)(?:\s|$|[.,])",
    )
});
static PLAIN: LazyLock<Option<Regex>> = LazyLock::new(|| pattern(r"([0-9.,\s]+)"));
static COMMA_GROUPS: LazyLock<Option<Regex>> =
    LazyLock::new(|| pattern(r"^[0-9]{1,3}(,[0-9]{3})+(\.[0-9]+)?$"));
static DOT_GROUPS: LazyLock<Option<Regex>> =
    LazyLock::new(|| pattern(r"^[0-9]{1,3}(\.[0-9]{3})+$"));

fn matches(pattern: &Option<Regex>, text: &str) -> bool {
    pattern
        .as_ref()
        .is_some_and(|pattern| pattern.is_match(text))
}

/// The number at the start of `text`, like `Number.parseFloat`.
fn leading_number(text: &str) -> Option<f64> {
    let mut dot = false;
    let end = text
        .find(|c: char| {
            let digit = c.is_ascii_digit();
            let first_dot = c == '.' && !dot;
            dot |= c == '.';
            !(digit || first_dot)
        })
        .unwrap_or(text.len());
    text[..end].parse().ok()
}

fn parse_amount(raw: &str) -> Option<f64> {
    let compact: String = raw.chars().filter(|c| !c.is_whitespace()).collect();
    let dot = compact.rfind('.');
    let comma = compact.rfind(',');
    match (dot, comma) {
        (Some(dot), Some(comma)) => {
            let (decimal, thousands) = if dot > comma { ('.', ',') } else { (',', '.') };
            leading_number(&compact.replace(thousands, "").replacen(decimal, ".", 1))
        }
        (None, Some(_)) if matches(&COMMA_GROUPS, &compact) => {
            leading_number(&compact.replace(',', ""))
        }
        (None, Some(_)) => leading_number(&compact.replace(',', ".")),
        (Some(_), None) if matches(&DOT_GROUPS, &compact) => {
            leading_number(&compact.replace('.', ""))
        }
        (Some(_), None) => leading_number(&compact),
        (None, None) => leading_number(&compact).map(f64::trunc),
    }
}

fn multiplier(suffix: &str) -> f64 {
    match suffix {
        "k" | "thousand" | "thousands" | "тыс" => 1e3,
        "m" | "million" | "millions" | "mln" | "млн" => 1e6,
        "b" | "billion" | "billions" | "bln" | "млрд" => 1e9,
        _ => 1.0,
    }
}

/// "1.2M monthly audience" → 1200000.
pub fn parse_monthly_listeners_count(value: &str) -> Option<u64> {
    let captures = [&ATTACHED, &WORDED, &PLAIN]
        .into_iter()
        .find_map(|pattern| pattern.as_ref()?.captures(value))?;
    let number = captures.get(1)?.as_str().trim();
    if !number.bytes().any(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let suffix = captures
        .get(2)
        .map_or_else(String::new, |suffix| suffix.as_str().trim().to_lowercase());
    let amount = parse_amount(number)?;
    amount
        .is_finite()
        .then(|| (amount * multiplier(&suffix)).round() as u64)
}

pub fn is_verified_artist(monthly_listeners: Option<&str>) -> bool {
    monthly_listeners
        .and_then(parse_monthly_listeners_count)
        .is_some_and(|count| count >= VERIFIED_THRESHOLD)
}
