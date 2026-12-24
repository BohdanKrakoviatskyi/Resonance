//! Finds tracks of another service in the catalogs: port of `lib/{import-match,youtube-match}.ts`
//! of the Tauri app.

use std::{
    collections::{BTreeSet, HashSet},
    sync::LazyLock,
};

use regex::Regex;

use crate::{
    innertube::catalog,
    models::{SearchResult, SearchType, Track},
    playlist_import::SourceTrack,
    soundcloud,
};

/// Below this score a candidate is another song.
const WORTH_SHOWING: f64 = 32.0;
/// From this score on the review proposes to add the candidate.
const WORTH_ADDING: f64 = 52.0;

type Pattern = LazyLock<Option<Regex>>;

static FEATURED_BRACKET: Pattern =
    LazyLock::new(|| Regex::new(r"(?i)\s*[\[(]\s*(?:feat(?:uring)?|ft)\.?\s[^)\]]*[)\]]").ok());
static FEATURED_TAIL: Pattern =
    LazyLock::new(|| Regex::new(r"(?i)\s*\b(?:feat(?:uring)?|ft)\.?\s+.*$").ok());
static NOISE_BRACKET: Pattern = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?i)\s*[\[(]\s*(?:official(?: music)? video|official(?: audio| lyric video)?|lyrics?|audio",
        r"|music video|mv|m/v|visuali[sz]er|4k|hd|hq|explicit(?: version)?|clean(?: version)?",
        r"|(?:\d{4} )?remaster(?:ed)?(?: \d{4})?|clip|prod\.?[^\])]*)\s*[\])]"
    ))
    .ok()
});
static NOISE_DASH: Pattern = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?i)\s*[-–—|]\s*(?:official(?: music)? video|official(?: audio)?|lyrics?|audio",
        r"|music video|mv|visuali[sz]er|explicit|clean|(?:\d{4} )?remaster(?:ed)?|hq|hd|4k|clip)\b.*$"
    ))
    .ok()
});
static VARIANT: Pattern = LazyLock::new(|| {
    Regex::new(
        r"\b(?:live|acoustic|sped up|speed up|nightcore|slowed|reverb|remix|cover|karaoke|instrumental|8d)\b",
    )
    .ok()
});
static CHANNEL_SUFFIX: Pattern = LazyLock::new(|| Regex::new(r"(?:\s+topic|\s*vevo)$").ok());

fn cut(pattern: &Pattern, text: &str, with: &str) -> String {
    match pattern.as_ref() {
        Some(pattern) => pattern.replace_all(text, with).into_owned(),
        None => text.to_owned(),
    }
}

/// Lower case words separated by single spaces.
fn normalize(text: &str) -> String {
    text.to_lowercase()
        .replace(['’', '\''], "")
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn without_featured(text: &str) -> String {
    let text = cut(&FEATURED_BRACKET, text, " ");
    cut(&FEATURED_TAIL, &text, " ").trim().to_owned()
}

fn words(text: &str) -> BTreeSet<String> {
    text.split(' ')
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

fn title_words(title: &str) -> BTreeSet<String> {
    let core = cut(&NOISE_BRACKET, &without_featured(title), " ");
    words(&normalize(&cut(&NOISE_DASH, &core, " ")))
}

fn coverage(target: &BTreeSet<String>, candidate: &BTreeSet<String>) -> f64 {
    if target.is_empty() {
        return 0.0;
    }
    target.intersection(candidate).count() as f64 / target.len() as f64
}

fn variants(title: &str) -> HashSet<String> {
    let title = normalize(title);
    VARIANT.as_ref().map_or_else(HashSet::new, |pattern| {
        pattern
            .find_iter(&title)
            .map(|found| found.as_str().to_owned())
            .collect()
    })
}

struct Score {
    total: f64,
    title: f64,
    artist: f64,
    /// Seconds between the durations, 0 when one is unknown.
    difference: f64,
    /// A remix, live or other version nobody asked for.
    other_version: bool,
}

fn artist_score(source: &SourceTrack, candidate: &Track) -> f64 {
    let wanted = normalize(&without_featured(&source.artists));
    let found = normalize(&without_featured(&candidate.artists_line()));
    let found = cut(&CHANNEL_SUFFIX, &found, "");
    let title = normalize(&candidate.title);
    let within = |text: &str, part: &str| format!(" {text} ").contains(&format!(" {part} "));
    let long = |text: &str| text.chars().count() >= 2;
    let same = long(&wanted)
        && ((long(&found)
            && (found.replace(' ', "") == wanted.replace(' ', "")
                || within(&found, &wanted)
                || within(&wanted, &found)))
            || within(&title, &wanted));
    if same {
        1.0
    } else {
        coverage(&words(&wanted), &words(&found))
    }
}

fn score(source: &SourceTrack, candidate: &Track) -> Score {
    let wanted = source.duration_ms as f64 / 1000.0;
    let found = candidate.duration_ms as f64 / 1000.0;
    let (mut difference, mut duration) = (0.0, 0.65);
    if wanted > 0.0 && found > 0.0 {
        difference = (wanted - found).abs();
        let allowed = (wanted * 0.12).max(12.0);
        duration = if difference <= allowed {
            1.0 - difference / allowed
        } else {
            (0.35 - (difference - allowed) / 120.0).max(0.0)
        };
    }
    let (source_title, title) = (title_words(&source.title), title_words(&candidate.title));
    let title = coverage(&source_title, &title) * 0.72 + coverage(&title, &source_title) * 0.28;
    let artist = artist_score(source, candidate);
    let other_version = variants(&candidate.title) != variants(&source.title);

    let mut total = (title * 0.48 + artist * 0.37 + duration * 0.15) * 100.0;
    if other_version {
        total -= 26.0;
    }
    if title < 0.4 {
        total *= 0.6;
    }
    if artist < 0.25 && title < 0.9 {
        total *= 0.65;
    }
    Score {
        total: total.clamp(0.0, 100.0).round(),
        title,
        artist,
        difference,
        other_version,
    }
}

/// What was found for one source track.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Match {
    pub track: Option<Track>,
    /// No need to ask the person.
    pub certain: bool,
    /// Uncertain, but likely enough to propose adding it.
    pub likely: bool,
}

/// The best of `candidates`, and how sure it is.
pub fn choose(source: &SourceTrack, candidates: &[Track]) -> Match {
    let mut seen = HashSet::new();
    let mut scored: Vec<(Score, &Track)> = candidates
        .iter()
        .filter(|track| !track.id.is_empty() && !track.unavailable && seen.insert(&track.id))
        .map(|track| (score(source, track), track))
        .collect();
    scored.sort_by(|(a, _), (b, _)| {
        b.total
            .total_cmp(&a.total)
            .then(b.title.total_cmp(&a.title))
            .then(b.artist.total_cmp(&a.artist))
    });
    let Some((top, track)) = scored
        .first()
        .filter(|(score, _)| score.total >= WORTH_SHOWING)
    else {
        return Match::default();
    };
    let seconds = source.duration_ms as f64 / 1000.0;
    let other_length = top.difference > (seconds * 0.16).max(18.0);
    // equal scores of different uploads of one song are not ambiguous once they are high
    let ambiguous = top.total < 88.0
        && scored
            .get(1)
            .is_some_and(|(second, _)| top.total - second.total <= 5.0);
    Match {
        track: Some((*track).clone()),
        certain: top.total >= 76.0
            && !top.other_version
            && !other_length
            && !ambiguous
            && top.title >= 0.68
            && top.artist >= 0.5,
        likely: top.total >= WORTH_ADDING,
    }
}

/// The searches to try, the most exact first.
fn queries(source: &SourceTrack) -> Vec<String> {
    let artist = without_featured(&source.artists);
    let title = without_featured(&source.title);
    if title.is_empty() {
        return Vec::new();
    }
    if artist.is_empty() {
        return vec![title];
    }
    vec![format!("{artist} - {title}"), format!("{title} {artist}")]
}

async fn search_youtube(query: &str) -> crate::innertube::Result<Vec<Track>> {
    let results = catalog::search(query, SearchType::Track).await?;
    Ok(results
        .into_iter()
        .filter_map(|result| match result {
            SearchResult::Track(track) => Some(track),
            _ => None,
        })
        .collect())
}

/// Looks a track up on YouTube Music, then on both YouTube Music and SoundCloud when unsure.
/// Runs on the network runtime; the error is that of a lookup where nothing answered.
pub async fn find(source: SourceTrack) -> crate::innertube::Result<Match> {
    let mut candidates = Vec::new();
    let mut failure = None;
    let mut answered = false;
    for (round, query) in queries(&source).iter().enumerate() {
        let youtube = search_youtube(query);
        let answers = if round == 0 {
            vec![youtube.await]
        } else {
            let (youtube, soundcloud) = futures::join!(youtube, soundcloud::search(query));
            vec![youtube, soundcloud]
        };
        for answer in answers {
            match answer {
                Ok(tracks) => {
                    answered = true;
                    candidates.extend(tracks);
                }
                Err(error) => failure = Some(error),
            }
        }
        let found = choose(&source, &candidates);
        if found.certain {
            return Ok(found);
        }
    }
    match failure {
        Some(error) if !answered => Err(error),
        _ => Ok(choose(&source, &candidates)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::TrackArtist;

    fn source(title: &str, artists: &str, seconds: u64) -> SourceTrack {
        SourceTrack {
            title: title.into(),
            artists: artists.into(),
            duration_ms: seconds * 1000,
        }
    }

    fn track(id: &str, title: &str, artist: &str, seconds: u64) -> Track {
        Track {
            id: id.into(),
            title: title.into(),
            artists: vec![TrackArtist {
                id: None,
                name: artist.into(),
            }],
            duration_ms: seconds * 1000,
            ..Track::default()
        }
    }

    #[test]
    fn the_same_song_is_certain_whatever_its_decoration() {
        let wanted = source("Blinding Lights", "The Weeknd", 200);
        let found = choose(
            &wanted,
            &[
                track("cover", "Blinding Lights (Cover)", "Someone", 190),
                track(
                    "song",
                    "Blinding Lights (Official Video)",
                    "The Weeknd",
                    202,
                ),
            ],
        );
        assert!(found.certain);
        assert_eq!(found.track.unwrap().id, "song");

        let wanted = source("Группа крови", "Кино", 285);
        assert!(choose(&wanted, &[track("k", "Группа крови", "КИНО", 286)]).certain);
        let wanted = source("Hey Jude - 2015 Remaster", "The Beatles", 425);
        assert!(choose(&wanted, &[track("h", "Hey Jude", "The Beatles", 425)]).certain);
    }

    #[test]
    fn other_versions_and_lengths_are_asked_about() {
        let wanted = source("Blinding Lights", "The Weeknd", 200);
        let remix = choose(
            &wanted,
            &[track("r", "Blinding Lights (Remix)", "The Weeknd", 200)],
        );
        assert!(!remix.certain && remix.track.is_some());
        let long = choose(&wanted, &[track("l", "Blinding Lights", "The Weeknd", 600)]);
        assert!(!long.certain && long.track.is_some());
        let live = source("Creep (Live)", "Radiohead", 240);
        assert!(choose(&live, &[track("c", "Creep (Live)", "Radiohead", 240)]).certain);
        let asked_remix = source("Blinding Lights (Remix)", "The Weeknd", 200);
        let studio = choose(&asked_remix, &[track("s", "Blinding Lights", "The Weeknd", 200)]);
        assert!(!studio.certain && studio.track.is_some());
    }

    #[test]
    fn unrelated_songs_are_not_proposed() {
        let wanted = source("Blinding Lights", "The Weeknd", 200);
        let found = choose(&wanted, &[track("x", "Despacito", "Luis Fonsi", 229)]);
        assert_eq!(found, Match::default());
        assert_eq!(choose(&wanted, &[]), Match::default());
    }

    #[test]
    fn searches_leave_featured_artists_out() {
        assert_eq!(
            queries(&source("Stay (feat. Justin Bieber)", "The Kid LAROI", 0)),
            ["The Kid LAROI - Stay", "Stay The Kid LAROI"]
        );
        assert_eq!(queries(&source("Intro", "", 0)), ["Intro"]);
        assert!(queries(&source("", "Someone", 0)).is_empty());
    }
}
