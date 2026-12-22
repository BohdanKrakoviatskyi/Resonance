//! In-page search and sorting of a track list (`trackSearch.ts`, `TrackSort.tsx`).

use std::cmp::Ordering;

use unicode_normalization::{UnicodeNormalization as _, char::is_combining_mark};

use crate::models::Track;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum SortOption {
    #[default]
    Default,
    Added,
    Title,
    Duration,
    Popularity,
}

impl SortOption {
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Default => "track_sort.default",
            Self::Added => "track_sort.added",
            Self::Title => "track_sort.title",
            Self::Duration => "track_sort.duration",
            Self::Popularity => "track_sort.popularity",
        }
    }

    /// "By date added" only when some track has a date.
    pub(crate) fn available(tracks: &[Track]) -> Vec<Self> {
        let dated = tracks.iter().any(|track| track.added_at.is_some());
        [
            Self::Default,
            Self::Added,
            Self::Title,
            Self::Duration,
            Self::Popularity,
        ]
        .into_iter()
        .filter(|option| *option != Self::Added || dated)
        .collect()
    }
}

/// Case and accent insensitive, with typographic apostrophes and dashes folded.
fn normalize(text: &str) -> String {
    text.nfkd()
        .filter(|c| !is_combining_mark(*c))
        .map(|c| match c {
            '\u{2018}' | '\u{2019}' | '\u{02bc}' | '`' | '\u{00b4}' => '\'',
            '\u{2010}'..='\u{2015}' | '\u{2212}' => '-',
            c => c,
        })
        .flat_map(char::to_lowercase)
        .collect()
}

/// Digit runs compare as numbers (`localeCompare` with `numeric`).
fn natural(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let number = |chars: &mut std::iter::Peekable<std::str::Chars>| {
                    let mut value: u128 = 0;
                    while let Some(digit) = chars.peek().and_then(|c| c.to_digit(10)) {
                        value = value.saturating_mul(10).saturating_add(digit.into());
                        chars.next();
                    }
                    value
                };
                match number(&mut a).cmp(&number(&mut b)) {
                    Ordering::Equal => {}
                    other => return other,
                }
            }
            (Some(x), Some(y)) if x == y => {
                a.next();
                b.next();
            }
            (x, y) => return x.cmp(&y),
        }
    }
}

/// Stable; `Default` keeps the source order.
pub(crate) fn sort(tracks: &mut [Track], option: SortOption) {
    match option {
        SortOption::Default => {}
        // RFC 3339 in UTC sorts as text; newest first, undated last
        SortOption::Added => tracks.sort_by(|a, b| b.added_at.cmp(&a.added_at)),
        SortOption::Title => {
            tracks.sort_by(|a, b| natural(&normalize(&a.title), &normalize(&b.title)));
        }
        SortOption::Duration => tracks.sort_by_key(|track| track.duration_ms),
        SortOption::Popularity => {
            tracks.sort_by_key(|track| std::cmp::Reverse(track.plays.unwrap_or(0)));
        }
    }
}

/// Indices of the tracks that hold every word of the query.
pub(crate) fn matches(tracks: &[Track], query: &str) -> Vec<usize> {
    let query = normalize(query);
    let words: Vec<_> = query.split_whitespace().collect();
    tracks
        .iter()
        .enumerate()
        .filter(|(_, track)| {
            let album = track
                .album
                .as_ref()
                .map_or("", |album| album.title.as_str());
            let text = normalize(&format!("{} {} {album}", track.title, track.artists_line()));
            words.iter().all(|word| text.contains(word))
        })
        .map(|(index, _)| index)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(title: &str) -> Track {
        Track {
            title: title.into(),
            ..Default::default()
        }
    }

    #[test]
    fn folds_accents_and_sorts_numbers() {
        let mut tracks = vec![track("Track 10"), track("Éclair"), track("Track 2")];
        assert_eq!(matches(&tracks, "eclair"), vec![1]);
        assert_eq!(matches(&tracks, "2 track"), vec![2]);
        sort(&mut tracks, SortOption::Title);
        let titles: Vec<_> = tracks.iter().map(|t| t.title.as_str()).collect();
        assert_eq!(titles, ["Éclair", "Track 2", "Track 10"]);
        assert!(!SortOption::available(&tracks).contains(&SortOption::Added));
    }
}
