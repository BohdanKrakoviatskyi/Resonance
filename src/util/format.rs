//! Durations and counts as the original writes them.

use crate::i18n::t;

/// "3:05"; minutes are not split into hours.
pub fn duration(ms: u64) -> String {
    format!("{}:{:02}", ms / 60_000, ms % 60_000 / 1000)
}

/// "1 hr 12 min" above an hour, else "41 min 5 sec" (`formatTotalDuration`).
pub fn total_duration(ms: u64) -> String {
    let minutes = ms / 60_000;
    if minutes > 60 {
        format!(
            "{} {} {} {}",
            minutes / 60,
            t("playlist.hr"),
            minutes % 60,
            t("playlist.min")
        )
    } else {
        let seconds = ms % 60_000 / 1000;
        format!(
            "{minutes} {} {seconds} {}",
            t("playlist.min"),
            t("playlist.sec")
        )
    }
}

/// `Intl.NumberFormat("en", { notation: "compact", maximumFractionDigits: 1 })`: "3.7M".
pub fn compact_count(count: u64) -> String {
    const UNITS: [&str; 4] = ["K", "M", "B", "T"];
    if count < 1000 {
        return count.to_string();
    }
    let mut value = count as f64 / 1000.;
    let mut unit = 0;
    while unit + 1 < UNITS.len() && (value * 10.).round() / 10. >= 1000. {
        value /= 1000.;
        unit += 1;
    }
    let text = format!("{:.1}", (value * 10.).round() / 10.);
    format!(
        "{}{}",
        text.strip_suffix(".0").unwrap_or(&text),
        UNITS[unit]
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations() {
        assert_eq!(duration(185_999), "3:05");
        assert_eq!(duration(3_723_000), "62:03");
    }

    #[test]
    fn compact_counts() {
        assert_eq!(compact_count(999), "999");
        assert_eq!(compact_count(1_000), "1K");
        assert_eq!(compact_count(3_700_000), "3.7M");
        assert_eq!(compact_count(999_999), "1M");
        assert_eq!(compact_count(1_600_000_000), "1.6B");
    }
}
