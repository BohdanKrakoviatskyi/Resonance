//! Whether a catalogue entry is the song that plays. Port of `lib/lyrics-match.ts` and
//! `lib/lyrics-identify.ts`: a weighted score that still refuses other songs and artists.

use std::{collections::HashSet, sync::LazyLock};

use regex::Regex;

use super::lrc::pattern;
use crate::models::Track;

const LOWEST_SCORE: f64 = 0.62;

/// Speed-altered copies ("slowed + reverb", "nightcore"): the original's words, stretched in time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Speed {
    Normal,
    Slowed,
    SpedUp,
}

impl Speed {
    pub fn of(title: &str) -> Self {
        static SLOWED: LazyLock<Regex> = LazyLock::new(|| {
            pattern(r"(?i)(?-u:\b)(?:slowed|slow(?:ed)?\s*\+?\s*reverb|daycore)(?-u:\b)")
        });
        static SPED_UP: LazyLock<Regex> = LazyLock::new(|| {
            pattern(r"(?i)(?-u:\b)(?:sped\s*up|speed\s*up|nightcore|fast(?:er)?\s*version)(?-u:\b)")
        });
        if SLOWED.is_match(title) {
            Self::Slowed
        } else if SPED_UP.is_match(title) {
            Self::SpedUp
        } else {
            Self::Normal
        }
    }

    /// Whether playing `ratio` times as long as the original fits such a copy.
    fn explains(self, ratio: f64) -> bool {
        match self {
            Self::Normal => false,
            Self::Slowed => (1.05..=1.4).contains(&ratio),
            Self::SpedUp => (0.7..=0.96).contains(&ratio),
        }
    }
}

/// A title and an artist to search for.
#[derive(Clone, Debug, PartialEq)]
pub struct Name {
    pub title: String,
    pub artist: String,
}

/// The playing track as the sources are asked for it.
#[derive(Clone, Debug)]
pub struct Wanted {
    pub title: String,
    pub artist: String,
    /// 0 when unknown.
    pub duration_ms: u64,
    pub speed: Speed,
}

impl Wanted {
    pub fn of(track: &Track) -> Self {
        let artist = track.artists_line();
        Self {
            title: track.title.trim().to_owned(),
            artist: artist.trim().trim_end_matches(" - Topic").to_owned(),
            duration_ms: track.duration_ms,
            speed: Speed::of(&track.title),
        }
    }

    /// The names the song may have, likeliest first: titles often hold "Artist - Song".
    pub fn names(&self) -> Vec<Name> {
        static PARTS: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(.+?)\s+[–—-]\s+(.+)$"));
        let title = strip_noise(&self.title);
        let artist = first_artist(&strip_noise(&self.artist));
        let mut names: Vec<Name> = Vec::new();
        let mut add = |title: &str, artist: &str| {
            let name = Name {
                title: strip_noise(title),
                artist: first_artist(&strip_noise(artist)),
            };
            let known = names.iter().any(|known| {
                letters(&known.title) == letters(&name.title)
                    && letters(&known.artist) == letters(&name.artist)
            });
            if !name.title.is_empty() && !name.artist.is_empty() && !known {
                names.push(name);
            }
        };
        if let Some(parts) = PARTS.captures(&title) {
            let (left, right) = (parts[1].trim(), parts[2].trim());
            if letters(right) == letters(&artist) {
                add(left, right);
            } else {
                add(right, left);
                if letters(left) != letters(&artist) {
                    add(right, &artist);
                }
            }
        }
        add(&title, &artist);
        if title != self.title {
            add(&self.title, &artist);
        }
        names
    }
}

/// Lower case letters and digits only.
fn letters(value: &str) -> String {
    tokens(value).concat()
}

fn tokens(value: &str) -> Vec<String> {
    value
        .to_lowercase()
        .replace('ё', "е")
        .split(|c: char| !c.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .map(str::to_owned)
        .collect()
}

fn first_artist(value: &str) -> String {
    static SEPARATOR: LazyLock<Regex> =
        LazyLock::new(|| pattern(r"(?i),|&| feat\.? | ft\.? | featuring | x | и "));
    SEPARATOR
        .split(value)
        .next()
        .unwrap_or_default()
        .trim()
        .to_owned()
}

/// A title without what uploaders add around the name of the song.
pub fn strip_noise(value: &str) -> String {
    static NOISE: LazyLock<Vec<(Regex, &str)>> = LazyLock::new(|| {
        [
            (r"[\p{Extended_Pictographic}\x{FE0F}\x{200D}\x{20E3}]", " "),
            (r"[«»“”„]", " "),
            (r"(?i)\s*[\[(]\s*(?:free(?:\s*(?:dl|download))?|out now|premiere|new|exclusive|explicit|clean|bass\s*boosted)\s*[\])]", " "),
            (r"(?i)(?-u:\b)(?:free\s+download|out\s+now)(?-u:\b)", " "),
            // the same words, the same lyrics
            (r"(?i)\s*[\[(][^\])]*(?-u:\b)(?:remaster(?:ed)?|radio\s+edit|single\s+version|album\s+version|original\s+version|mono|stereo|deluxe|bonus\s+track|edit)(?-u:\b)[^\])]*[\])]", " "),
            (r"(?i)\s+[-–—]\s+(?:(?:\d{4}\s+)?remaster(?:ed)?(?:\s+\d{4})?(?:\s+version)?|radio\s+edit|single\s+version|album\s+version|mono|stereo)\s*$", ""),
            (r"(?i)https?://\S+", " "),
            (r"#\S+", " "),
            (r"\+\S+", " "),
            (r"(?i)\s*[\[(](?:official|lyrics?|audio|music video|visuali[sz]er|4k|hd|mv|prod|slowed|reverb|sped\s*up|speed\s*up|nightcore|alt\s*ver|tgk?|vk|by|feat|ft)(?-u:\b)[^\])]*[\])]", " "),
            (r"(?i)\s*[\[(][^\])]*(?:prod\.?|slowed|reverb|speed\s*up|sped\s*up|nightcore|alt\s*ver|tgk?:|vk:)[^\])]*[\])]", " "),
            (r"(?i)(?-u:\b)(?:prod\.?|tgk?:?|vk:?)\s*[\p{L}\p{N}_.@/-]+", " "),
            (r"(?i)(?-u:\b)(?:ft|feat|featuring)\.?\s+[\p{L}\p{N}&,'’. -]+", " "),
            (r"(?i)\s*[-–—|]\s*(?:official|lyrics?|audio|music video|visuali[sz]er|slowed|sped\s*up|speed\s*up|reverb|nightcore|alt\s*ver)(?-u:\b).*$", ""),
        ]
        .into_iter()
        .map(|(source, with)| (pattern(source), with))
        .collect()
    });
    let mut text = value.to_owned();
    for (noise, with) in NOISE.iter() {
        text = noise.replace_all(&text, *with).into_owned();
    }
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// How much two sets of words have in common; words only `have` holds lower it.
pub(super) fn set_overlap(want: &HashSet<String>, have: &HashSet<String>) -> f64 {
    if want.is_empty() || have.is_empty() {
        return 0.;
    }
    let common = want.intersection(have).count() as f64;
    let (a, b) = (want.len() as f64, have.len() as f64);
    let surplus = (b - a).max(0.);
    (common / a * 0.7 + common / b * 0.3) * (1. - surplus / b * 0.45)
}

fn overlap(want: &str, have: &str) -> f64 {
    let set = |value: &str| tokens(&strip_noise(value)).into_iter().collect();
    set_overlap(&set(want), &set(have))
}

/// How many telling words a title has.
fn title_words(value: &str) -> usize {
    const FILLER: [&str; 27] = [
        "a", "an", "and", "are", "as", "at", "be", "but", "by", "for", "from", "i", "if", "in",
        "is", "it", "me", "my", "of", "on", "or", "the", "to", "up", "we", "you", "your",
    ];
    tokens(&strip_noise(value))
        .into_iter()
        .filter(|token| !FILLER.contains(&token.as_str()))
        .collect::<HashSet<_>>()
        .len()
}

fn artists_match(wanted: &str, candidate: &str) -> bool {
    let (a, b) = (
        letters(&first_artist(wanted)),
        letters(&first_artist(candidate)),
    );
    !a.is_empty() && !b.is_empty() && (a == b || overlap(wanted, candidate) >= 0.65)
}

/// `(score, time scale)` of a length, `None` when it is another recording.
pub(super) fn duration_fit(want_ms: u64, have_ms: u64, speed: Speed) -> Option<(f64, f64)> {
    if want_ms == 0 || have_ms == 0 {
        return Some((0.5, 1.));
    }
    let ratio = want_ms as f64 / have_ms as f64;
    if speed.explains(ratio) {
        return Some((1., ratio));
    }
    match want_ms.abs_diff(have_ms) {
        0..=3_000 => Some((1., 1.)),
        3_001..=8_000 => Some((0.75, 1.)),
        // music videos add an intro or an outro
        8_001..=35_000 => Some((0.35, 1.)),
        _ => None,
    }
}

/// `(score, time scale)`: how surely `title` by `artist` is the wanted song, and what its
/// timestamps have to be multiplied by.
pub fn score(
    name: &Name,
    title: &str,
    artist: &str,
    duration_ms: u64,
    wanted: &Wanted,
) -> Option<(f64, f64)> {
    let (a, b) = (
        letters(&strip_noise(&name.title)),
        letters(&strip_noise(title)),
    );
    if a.is_empty() || b.is_empty() {
        return None;
    }
    let exact = a == b;
    let by_title = if exact {
        1.
    } else {
        overlap(&name.title, title)
    };
    if by_title < 0.6 {
        return None;
    }
    let by_artist = if artists_match(&name.artist, artist) {
        1.
    } else {
        overlap(&name.artist, artist)
    };
    let (by_duration, scale) = duration_fit(wanted.duration_ms, duration_ms, wanted.speed)?;
    // short titles collide across thousands of songs
    if by_artist < 0.3 && !(exact && by_duration >= 1. && title_words(&name.title) >= 3) {
        return None;
    }
    let score = by_title * 0.5 + by_artist * 0.3 + by_duration * 0.2;
    (score >= LOWEST_SCORE).then_some((score, scale))
}

/// The best of `tracks` under any of the names, with its time scale.
pub fn pick<'a>(names: &[Name], tracks: &'a [Track], wanted: &Wanted) -> Option<(&'a Track, f64)> {
    let mut best: Option<(&Track, f64, f64)> = None;
    for name in names {
        for track in tracks {
            let artists = track.artists_line();
            let found = score(name, &track.title, &artists, track.duration_ms, wanted);
            if let Some((score, scale)) = found
                && best.is_none_or(|(_, top, _)| score > top)
            {
                best = Some((track, score, scale));
            }
        }
    }
    best.map(|(track, _, scale)| (track, scale))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wanted(title: &str, artist: &str, seconds: u64) -> Wanted {
        Wanted {
            title: title.into(),
            artist: artist.into(),
            duration_ms: seconds * 1000,
            speed: Speed::of(title),
        }
    }

    fn name(title: &str, artist: &str) -> Name {
        Name {
            title: title.into(),
            artist: artist.into(),
        }
    }

    #[test]
    fn noise_is_cut_from_titles() {
        for (title, clean) in [
            ("🔥 Song 🔥 (Official Video) [HD] #tag", "Song"),
            ("Song (Remastered 2011)", "Song"),
            ("Song - 2011 Remaster", "Song"),
            ("Song (feat. Someone) [Free DL]", "Song"),
            ("Song (slowed + reverb)", "Song"),
            ("Песня (prod. Кто-то)", "Песня"),
            ("Song - Slowed", "Song"),
            ("Alive", "Alive"),
        ] {
            assert_eq!(strip_noise(title), clean, "{title}");
        }
    }

    #[test]
    fn a_title_with_the_artist_in_it_is_taken_apart() {
        let names = wanted("Daft Punk - One More Time", "reuploads", 320).names();
        assert_eq!(names[0], name("One More Time", "Daft Punk"));
        assert_eq!(names[1], name("One More Time", "reuploads"));
        let turned = wanted("One More Time - Daft Punk", "Daft Punk", 320).names();
        assert_eq!(turned[0], name("One More Time", "Daft Punk"));
    }

    #[test]
    fn other_songs_artists_and_lengths_are_refused() {
        let want = wanted("One More Time", "Daft Punk", 320);
        let query = name("One More Time", "Daft Punk");
        let check = |title: &str, artist: &str, seconds: u64| {
            score(&query, title, artist, seconds * 1000, &want).is_some()
        };
        assert!(check("One More Time (Radio Edit)", "Daft Punk", 322));
        assert!(!check("Aerodynamic", "Daft Punk", 320));
        assert!(!check("One More Time", "Daft Punk", 400));
        // three telling words of the exact length need no artist
        assert!(check("One More Time", "Cover Band", 320));
        assert!(!check("One More Time", "Cover Band", 330));
        let short = wanted("Hello", "Uploader", 200);
        let hello = name("Hello", "Uploader");
        assert_eq!(score(&hello, "Hello", "Adele", 200_000, &short), None);
    }

    #[test]
    fn a_slowed_copy_stretches_the_original() {
        let want = wanted("One More Time (slowed)", "Daft Punk", 384);
        assert_eq!(want.speed, Speed::Slowed);
        let query = &want.names()[0];
        let (_, scale) = score(query, "One More Time", "Daft Punk", 320_000, &want).expect("fits");
        assert!((scale - 1.2).abs() < 1e-9);
        assert_eq!(Speed::of("Song (Sped Up)"), Speed::SpedUp);
        assert_eq!(Speed::of("Slow Dancing"), Speed::Normal);
    }
}
