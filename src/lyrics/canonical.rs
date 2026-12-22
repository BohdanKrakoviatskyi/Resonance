//! SoundCloud re-uploads: Deezer names the song, then LRCLIB is asked for that name. Port of
//! `backend/lyrics.rs` of the Tauri app with its thresholds, which were tuned on real re-uploads.

use std::{collections::HashSet, sync::LazyLock};

use regex::Regex;
use serde::Deserialize;

use super::{
    lrc::pattern,
    lrclib::{self, Record, address},
    matching::{Wanted, set_overlap},
};
use crate::{
    innertube::{Error, Result},
    models::Lyrics,
};

/// A title and artist of the same words make a useless search.
const SAME_WORDS: f64 = 0.75;
const VERSION_WORDS: [&str; 23] = [
    "slowed",
    "sped up",
    "speed up",
    "reverb",
    "bass boosted",
    "remix",
    "edit",
    "flip",
    "mashup",
    "slow version",
    "rework",
    "re-work",
    "bootleg",
    "vip",
    "nightcore",
    "8d",
    "reversed",
    "acapella",
    "capella",
    "spedup",
    "slowedit",
    "alt ver",
    "alt version",
];

static DASH: LazyLock<Regex> = LazyLock::new(|| pattern(r"\s+[-–—]\s+"));
static VERSION: LazyLock<Regex> = LazyLock::new(|| {
    let words = VERSION_WORDS.map(regex::escape).join("|");
    pattern(&format!(r"(?i)(?-u:\b)(?:{words})(?-u:\b)"))
});

fn trimmed(value: &str) -> String {
    let joined = value.split_whitespace().collect::<Vec<_>>().join(" ");
    joined.trim_matches(|c| " .-_–—".contains(c)).to_owned()
}

fn strip_noise(value: &str) -> String {
    static NOISE: LazyLock<Vec<Regex>> = LazyLock::new(|| {
        [
            r"\[[^\]]*\]",
            r"\([^)]*\)",
            r"#\S+",
            r"\+\S+",
            r"https?://\S+",
            r"(?i)(?-u:\b)(?:prod|tgk|tg|vk|inst|sc|by)\.?\s*[:.]?\s*[\p{L}\p{N}_.@/-]+",
            r"(?i)(?-u:\b)(?:ft|feat|featuring|with)\.?\s+[\p{L}\p{N}&,'’. -]+",
        ]
        .map(pattern)
        .into()
    });
    let mut text = value.to_owned();
    for noise in NOISE.iter() {
        text = noise.replace_all(&text, " ").into_owned();
    }
    trimmed(&text)
}

fn strip_version(value: &str) -> String {
    trimmed(&VERSION.replace_all(value, " "))
}

fn words(value: &str) -> HashSet<String> {
    value
        .to_lowercase()
        .replace('ё', "е")
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

fn overlap(want: &str, have: &str) -> f64 {
    set_overlap(&words(&strip_noise(want)), &words(&strip_noise(have)))
}

fn telling_words(value: &str) -> usize {
    const FILLER: [&str; 34] = [
        "a", "an", "and", "are", "as", "at", "be", "but", "by", "can", "do", "for", "from", "i",
        "if", "in", "is", "it", "me", "my", "of", "on", "or", "the", "to", "up", "we", "what",
        "when", "where", "who", "you", "your", "with",
    ];
    words(value)
        .iter()
        .filter(|word| !FILLER.contains(&word.as_str()))
        .count()
}

fn add(values: &mut Vec<String>, value: &str) {
    let value = value.trim();
    let known = |held: &String| held.to_lowercase() == value.to_lowercase();
    if !value.is_empty() && !values.iter().any(known) {
        values.push(value.to_owned());
    }
}

/// The title and its parts around dashes, or the artist and the parts.
fn variants(first: &str, title: &str) -> Vec<String> {
    let mut values = Vec::new();
    add(&mut values, first);
    for part in DASH.split(title) {
        add(&mut values, &strip_noise(part));
    }
    values
}

/// A song as a catalogue names it.
#[derive(Clone, Debug, PartialEq)]
struct Song {
    title: String,
    artist: String,
    /// Seconds, 0 when unknown.
    duration: f64,
}

/// `(rank, artist score)` of a candidate; `strict` refuses another length.
fn rank(wanted: &Song, candidate: &Song, strict: bool) -> Option<(f64, f64)> {
    let by_title = overlap(&wanted.title, &candidate.title);
    if by_title < 0.72 {
        return None;
    }
    let by_artist = overlap(&wanted.artist, &candidate.artist);
    let known = wanted.duration > 0. && candidate.duration > 0.;
    let apart = (wanted.duration - candidate.duration).abs();
    if strict && known && apart > 4. {
        return None;
    }
    let by_duration = match apart {
        _ if !known => 0.6,
        ..=2. => 1.,
        ..=5. => 0.8,
        ..=12. => 0.5,
        _ if apart / (wanted.duration + candidate.duration) > 0.35 => 0.,
        _ => 0.2,
    };
    // another artist is believed only for a telling title of the same length
    let telling = telling_words(&wanted.title) >= 3 && by_title >= 0.98;
    if by_artist < 0.5 && !(telling && known && apart <= 1.5) {
        return None;
    }
    let rank = by_title * 0.62 + by_artist * 0.33 + by_duration * 0.05;
    Some((rank, by_artist))
}

/// What the copy that plays has to have the times multiplied by. Up to two seconds are rounding,
/// and far ratios are another version, whose times are left alone.
fn stretch(record_ms: u64, playing_ms: u64) -> f64 {
    let ratio = playing_ms as f64 / record_ms.max(1) as f64;
    let same = record_ms == 0 || playing_ms == 0 || record_ms.abs_diff(playing_ms) <= 2_000;
    if same || !(0.7..=1.6).contains(&ratio) {
        1.
    } else {
        ratio
    }
}

struct Search<'a> {
    wanted: &'a Wanted,
    titles: Vec<String>,
    artists: Vec<String>,
    /// The playing length in whole seconds.
    duration: f64,
    /// Versions have a length of their own.
    strict: bool,
}

impl<'a> Search<'a> {
    fn new(wanted: &'a Wanted) -> Self {
        let clean = strip_noise(&wanted.title);
        let base = strip_version(&clean);
        let base = if base.is_empty() { clean } else { base };
        let mut titles = variants(&base, &base);
        titles.truncate(4);
        Self {
            wanted,
            titles,
            artists: variants(&wanted.artist, &base),
            duration: (wanted.duration_ms as f64 / 1000.).round(),
            strict: !VERSION.is_match(&wanted.title),
        }
    }

    fn songs(&self) -> impl Iterator<Item = Song> + '_ {
        self.titles.iter().flat_map(|title| {
            self.artists
                .iter()
                .filter(|artist| overlap(title, artist) < SAME_WORDS)
                .map(|artist| Song {
                    title: title.clone(),
                    artist: artist.clone(),
                    duration: self.duration,
                })
        })
    }

    /// The song as Deezer names it.
    async fn on_deezer(&self) -> Result<Option<Song>> {
        let mut queries = self.titles.clone();
        for song in self.songs() {
            add(&mut queries, &format!("{} {}", song.title, song.artist));
        }
        queries.truncate(8);
        let mut best: Option<(Song, (f64, f64))> = None;
        for query in &queries {
            for candidate in deezer(query).await? {
                let found = self
                    .titles
                    .iter()
                    .flat_map(|title| self.artists.iter().map(move |artist| (title, artist)))
                    .filter_map(|(title, artist)| {
                        let song = Song {
                            title: title.clone(),
                            artist: artist.clone(),
                            duration: self.duration,
                        };
                        rank(&song, &candidate, self.strict)
                    })
                    .max_by(|a, b| a.0.total_cmp(&b.0));
                if let Some(found) = found
                    && best.as_ref().is_none_or(|(_, held)| found.0 > held.0)
                {
                    best = Some((candidate, found));
                }
            }
            if matches!(&best, Some((_, (rank, artist))) if *rank >= 0.9 && *artist >= 0.45) {
                break;
            }
        }
        Ok(best.map(|(song, _)| song))
    }

    fn lyrics(&self, record: &Record) -> Option<Lyrics> {
        let scale = stretch(record.duration_ms(), self.wanted.duration_ms);
        Some(record.lyrics()?.scaled(scale))
    }

    fn best<'r>(&self, song: &Song, records: &'r [Record]) -> Option<(&'r Record, f64)> {
        records
            .iter()
            .filter(|record| !record.instrumental && !record.is_blank())
            .filter_map(|record| {
                let (rank, _) = rank(song, &named(record), self.strict && self.duration > 0.)?;
                let bonus = if record.is_synced() { 0.04 } else { 0. };
                Some((record, rank + bonus))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// The lyrics of a song Deezer named.
    async fn of_song(&self, song: &Song) -> Result<Option<Lyrics>> {
        let seconds = song.duration.round().to_string();
        let mut query = vec![
            ("track_name", song.title.as_str()),
            ("artist_name", song.artist.as_str()),
        ];
        if song.duration > 0. {
            query.push(("duration", &seconds));
        }
        let url = address("https://lrclib.net/api/get", &query)?;
        match lrclib::get::<Record>(&url).await {
            Ok(record) if !record.instrumental && rank(song, &named(&record), false).is_some() => {
                if let Some(lyrics) = self.lyrics(&record) {
                    return Ok(Some(lyrics));
                }
            }
            Ok(_) | Err(Error::NotFound) => {}
            Err(error) => return Err(error),
        }
        let records = lrclib::search(&query[..2]).await?;
        // the copy that plays, not the original, has to fit
        let mut playing = song.clone();
        if self.duration > 0. {
            playing.duration = self.duration;
        }
        let best = self.best(&playing, &records);
        Ok(best.and_then(|(record, _)| self.lyrics(record)))
    }

    /// The names the title may hold, one after the other.
    async fn by_variants(&self) -> Result<Option<Lyrics>> {
        let mut songs: Vec<Song> = self.songs().take(7).collect();
        if let Some(title) = self.titles.first() {
            songs.push(Song {
                title: title.clone(),
                artist: String::new(),
                duration: self.duration,
            });
        }
        let mut best: Option<(Lyrics, f64)> = None;
        for song in &songs {
            let query = [
                ("track_name", song.title.as_str()),
                ("artist_name", song.artist.as_str()),
            ];
            let records = lrclib::search(&query).await?;
            if let Some((record, rank)) = self.best(song, &records)
                && best.as_ref().is_none_or(|(_, held)| rank > *held)
                && let Some(lyrics) = self.lyrics(record)
            {
                best = Some((lyrics, rank));
            }
            if best.as_ref().is_some_and(|(_, rank)| *rank >= 0.93) {
                break;
            }
        }
        Ok(best.map(|(lyrics, _)| lyrics))
    }
}

fn named(record: &Record) -> Song {
    Song {
        title: record.track_name.clone(),
        artist: record.artist_name.clone(),
        duration: record.duration,
    }
}

async fn deezer(query: &str) -> Result<Vec<Song>> {
    #[derive(Default, Deserialize)]
    #[serde(default)]
    struct Artist {
        name: String,
    }
    #[derive(Default, Deserialize)]
    #[serde(default)]
    struct Item {
        title: String,
        duration: f64,
        artist: Artist,
    }
    // an error comes as an answer without `data`
    #[derive(Deserialize)]
    struct Answer {
        #[serde(default)]
        data: Vec<Item>,
    }
    let url = address(
        "https://api.deezer.com/search",
        &[("limit", "8"), ("q", query)],
    )?;
    let answer: Answer = lrclib::get(&url).await?;
    let songs = answer.data.into_iter().map(|item| Song {
        title: item.title,
        artist: item.artist.name,
        duration: item.duration,
    });
    Ok(songs.collect())
}

pub(super) async fn find(wanted: &Wanted) -> Result<Option<Lyrics>> {
    let search = Search::new(wanted);
    let song = search.on_deezer().await.unwrap_or_else(|error| {
        log::info!("Deezer: {error}");
        None
    });
    if let Some(song) = song {
        match search.of_song(&song).await {
            Ok(None) => {}
            Ok(found) => return Ok(found),
            Err(error) => log::info!("LRCLIB for {song:?}: {error}"),
        }
    }
    search.by_variants().await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lyrics::matching::Speed;

    fn song(title: &str, artist: &str, duration: f64) -> Song {
        Song {
            title: title.into(),
            artist: artist.into(),
            duration,
        }
    }

    #[test]
    fn another_artist_needs_a_telling_title_and_the_same_length() {
        let long = song("Love Me Not Forever Now", "Маргарита Попова", 204.);
        let other = song("Love Me Not Forever Now", "Ravyn Lenae", 203.);
        assert!(rank(&long, &other, true).is_some());
        let short = song("самолёт", "zer0cks", 113.);
        let choir = song("Стратосферный самолёт", "Детский хор", 113.);
        assert!(rank(&short, &choir, true).is_none());
        let far = song("Love Me Not", "Unknown Artist", 90.);
        assert!(rank(&song("Love Me Not", "unknown uploader", 206.), &far, true).is_none());
    }

    #[test]
    fn a_length_counts_unless_the_title_is_a_version() {
        let want = song("Song", "Artist", 200.);
        let far = song("Song", "Artist", 230.);
        assert!(rank(&want, &far, true).is_none());
        assert!(rank(&want, &far, false).is_some());
    }

    #[test]
    fn noise_and_versions_are_cut() {
        assert_eq!(
            strip_noise("Song (Official Video) [HD] #tag feat. Someone Else"),
            "Song"
        );
        assert_eq!(strip_version("Song slowed reverb"), "Song");
        assert!(VERSION.is_match("Song - Sped Up"));
        assert!(!VERSION.is_match("Song"));
    }

    #[test]
    fn times_are_stretched_for_a_copy_of_another_speed() {
        assert_eq!(stretch(200_000, 250_000), 1.25);
        assert_eq!(stretch(200_000, 201_000), 1.);
        assert_eq!(stretch(200_000, 60_000), 1.);
    }

    #[test]
    fn a_title_of_the_same_words_is_not_paired_with_the_artist() {
        let wanted = Wanted {
            title: "BATO".into(),
            artist: "BATO".into(),
            duration_ms: 0,
            speed: Speed::Normal,
        };
        assert_eq!(Search::new(&wanted).songs().count(), 0);
    }
}
