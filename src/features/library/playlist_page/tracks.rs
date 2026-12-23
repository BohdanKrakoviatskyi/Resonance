//! Search and sort of a track list (`trackSearch.ts`, `TrackSort.tsx`).

use std::cmp::Ordering;

use gpui::SharedString;
use unicode_normalization::{UnicodeNormalization as _, char::is_combining_mark};

use crate::{i18n::t, models::Track};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum TrackSort {
    #[default]
    Default,
    Added,
    Title,
    Duration,
    Popularity,
}

impl TrackSort {
    pub fn label(self) -> SharedString {
        t(match self {
            Self::Default => "track_sort.default",
            Self::Added => "track_sort.added",
            Self::Title => "track_sort.title",
            Self::Duration => "track_sort.duration",
            Self::Popularity => "track_sort.popularity",
        })
    }

    /// "By date added" only when some track has a date.
    pub fn options(tracks: &[Track]) -> Vec<Self> {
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

    /// Stable; `Default` keeps the source order.
    pub fn apply(self, tracks: &[Track]) -> Vec<Track> {
        let mut sorted = tracks.to_vec();
        match self {
            Self::Default => {}
            // newest first, undated last
            Self::Added => sorted.sort_by(|a, b| b.added_at.cmp(&a.added_at)),
            Self::Title => sorted.sort_by_cached_key(|track| TitleKey(fold(&track.title))),
            Self::Duration => sorted.sort_by_key(|track| track.duration_ms),
            Self::Popularity => sorted.sort_by_key(|track| std::cmp::Reverse(track.plays)),
        }
        sorted
    }
}

/// `localeCompare` with `numeric`: runs of digits compare as numbers.
#[derive(PartialEq, Eq)]
struct TitleKey(String);

impl PartialOrd for TitleKey {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for TitleKey {
    fn cmp(&self, other: &Self) -> Ordering {
        let (mut a, mut b) = (self.0.as_str(), other.0.as_str());
        loop {
            let (Some(x), Some(y)) = (a.chars().next(), b.chars().next()) else {
                return a.len().cmp(&b.len());
            };
            if x.is_ascii_digit() && y.is_ascii_digit() {
                let digits = |s: &str| s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
                let (n, m) = (digits(a), digits(b));
                let (left, right) = (
                    a[..n].trim_start_matches('0'),
                    b[..m].trim_start_matches('0'),
                );
                let order = left.len().cmp(&right.len()).then_with(|| left.cmp(right));
                if order != Ordering::Equal {
                    return order;
                }
                (a, b) = (&a[n..], &b[m..]);
            } else {
                if x != y {
                    return x.cmp(&y);
                }
                (a, b) = (&a[x.len_utf8()..], &b[y.len_utf8()..]);
            }
        }
    }
}

/// Case and accents folded, typographic apostrophes and dashes made plain.
fn fold(text: &str) -> String {
    text.nfkd()
        .filter(|c| !is_combining_mark(*c))
        .map(|c| match c {
            '\u{2018}' | '\u{2019}' | '\u{02BC}' | '`' | '\u{00B4}' => '\'',
            '\u{2010}'..='\u{2015}' | '\u{2212}' => '-',
            other => other,
        })
        .flat_map(char::to_lowercase)
        .collect()
}

/// Indices of the tracks holding every word of `query` in title, artists or album.
pub(super) fn filter(tracks: &[Track], query: &str) -> Vec<usize> {
    let query = fold(query);
    let words: Vec<&str> = query.split_whitespace().collect();
    if words.is_empty() {
        return (0..tracks.len()).collect();
    }
    tracks
        .iter()
        .enumerate()
        .filter(|(_, track)| {
            let album = track
                .album
                .as_ref()
                .map_or("", |album| album.title.as_str());
            let haystack = fold(&format!("{} {} {album}", track.title, track.artists_line()));
            words.iter().all(|word| haystack.contains(word))
        })
        .map(|(index, _)| index)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(title: &str, duration_ms: u64) -> Track {
        Track {
            id: title.into(),
            title: title.into(),
            duration_ms,
            ..Default::default()
        }
    }

    #[test]
    fn searches_folded_words_and_sorts_numbers() {
        let tracks = [
            track("Song 10", 3),
            track("Café del Mar", 1),
            track("song 2", 2),
        ];
        assert_eq!(filter(&tracks, "mar cafe"), [1]);
        assert_eq!(filter(&tracks, "  "), [0, 1, 2]);
        let titles = |sort: TrackSort| {
            sort.apply(&tracks)
                .into_iter()
                .map(|track| track.title)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            titles(TrackSort::Title),
            ["Café del Mar", "song 2", "Song 10"]
        );
        assert_eq!(
            titles(TrackSort::Duration),
            ["Café del Mar", "song 2", "Song 10"]
        );
        assert!(!TrackSort::options(&tracks).contains(&TrackSort::Added));
    }
}
