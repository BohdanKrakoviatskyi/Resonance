//! LRCLIB, an open library of timed lyrics. Port of `fetchLyrics` and `searchLyricsManual`.

use std::time::Duration;

use serde::{Deserialize, Deserializer, de::DeserializeOwned};
use url::Url;

use super::{
    lrc,
    matching::{self, Wanted},
};
use crate::{
    innertube::{self, Error, Result},
    models::{LyricLine, Lyrics},
    soundcloud::read_limited,
};

pub const SOURCE: &str = "LRCLIB";
/// What the player shows for a track without words.
const INSTRUMENTAL: &str = "[Instrumental]";
const USER_AGENT: &str = concat!("Resonance/", env!("CARGO_PKG_VERSION"), " (lyrics)");
const MAX_BODY: usize = 4 << 20;
const TIMEOUT: Duration = Duration::from_secs(8);
const RETRY_GAP: Duration = Duration::from_millis(250);
const MANUAL_RESULTS: usize = 20;

/// Null and a missing field are the same.
fn or_default<'de, D: Deserializer<'de>, T: Deserialize<'de> + Default>(
    deserializer: D,
) -> std::result::Result<T, D::Error> {
    Ok(Option::deserialize(deserializer)?.unwrap_or_default())
}

/// One text of the library.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Record {
    #[serde(deserialize_with = "or_default")]
    pub track_name: String,
    #[serde(deserialize_with = "or_default")]
    pub artist_name: String,
    #[serde(deserialize_with = "or_default")]
    pub album_name: String,
    /// Seconds.
    #[serde(deserialize_with = "or_default")]
    pub duration: f64,
    #[serde(deserialize_with = "or_default")]
    pub synced_lyrics: String,
    #[serde(deserialize_with = "or_default")]
    pub plain_lyrics: String,
    #[serde(deserialize_with = "or_default")]
    pub instrumental: bool,
}

impl Record {
    pub fn duration_ms(&self) -> u64 {
        (self.duration * 1000.).max(0.) as u64
    }

    pub fn is_synced(&self) -> bool {
        !self.synced_lyrics.trim().is_empty()
    }

    pub fn is_blank(&self) -> bool {
        !self.instrumental && !self.is_synced() && self.plain_lyrics.trim().is_empty()
    }

    pub fn lyrics(&self) -> Option<Lyrics> {
        let found = if self.instrumental {
            Some(Lyrics {
                lines: vec![LyricLine {
                    text: INSTRUMENTAL.into(),
                    ..LyricLine::default()
                }],
                ..Lyrics::default()
            })
        } else {
            lrc::read(&self.synced_lyrics).or_else(|| lrc::read(&self.plain_lyrics))
        };
        found.map(|lyrics| Lyrics {
            source: Some(SOURCE.into()),
            ..lyrics
        })
    }
}

/// Asks once more after a network error, a failing server or a broken answer.
pub(super) async fn get<T: DeserializeOwned>(url: &Url) -> Result<T> {
    let once = || async {
        let response = innertube::http()
            .get(url.clone())
            .header("User-Agent", USER_AGENT)
            .timeout(TIMEOUT)
            .send()
            .await?;
        let status = response.status().as_u16();
        if !response.status().is_success() {
            return Err(Error::http(url.host_str().unwrap_or_default(), status));
        }
        Ok(serde_json::from_slice(
            &read_limited(response, MAX_BODY).await?,
        )?)
    };
    match once().await {
        Err(error) if error.is_retryable() || matches!(error, Error::Parse(_)) => {
            tokio::time::sleep(RETRY_GAP).await;
            once().await
        }
        answer => answer,
    }
}

pub(super) fn address(base: &str, query: &[(&str, &str)]) -> Result<Url> {
    Url::parse_with_params(base, query).map_err(|error| Error::Parse(error.to_string()))
}

pub(super) async fn search(query: &[(&str, &str)]) -> Result<Vec<Record>> {
    let url = address("https://lrclib.net/api/search", query)?;
    Ok(get::<Option<Vec<Record>>>(&url).await?.unwrap_or_default())
}

/// The best record under any of the names. A timed one wins however the scores compare: losing
/// the timing is worse than a slightly weaker match.
fn best(records: &[Record], wanted: &Wanted) -> Option<Lyrics> {
    let names = wanted.names();
    let mut best: Option<(&Record, bool, f64, f64)> = None;
    for record in records.iter().filter(|record| !record.is_blank()) {
        for name in &names {
            let found = matching::score(
                name,
                &record.track_name,
                &record.artist_name,
                record.duration_ms(),
                wanted,
            );
            let Some((score, scale)) = found else {
                continue;
            };
            let synced = record.is_synced();
            if best.is_none_or(|(_, held, top, _)| (synced, score) > (held, top)) {
                best = Some((record, synced, score, scale));
            }
        }
    }
    let (record, _, _, scale) = best?;
    Some(record.lyrics()?.scaled(scale))
}

pub(super) async fn find(wanted: &Wanted) -> Result<Option<Lyrics>> {
    let names = wanted.names();
    let ask = |index: usize| {
        let name = names.get(index).cloned();
        async move {
            match name {
                Some(name) => {
                    search(&[("track_name", &name.title), ("artist_name", &name.artist)]).await
                }
                None => Ok(Vec::new()),
            }
        }
    };
    let (first, second, third) = tokio::join!(ask(0), ask(1), ask(2));
    let mut failure = None;
    let mut records = Vec::new();
    for answer in [first, second, third] {
        match answer {
            Ok(found) => records.extend(found),
            Err(error) => failure = Some(error),
        }
    }
    if let Some(lyrics) = best(&records, wanted) {
        return Ok(Some(lyrics));
    }
    // the artist may be a nickname: the title alone, and the score decides
    if let Some(name) = names.first() {
        match search(&[("q", &name.title)]).await {
            Ok(records) => {
                if let Some(lyrics) = best(&records, wanted) {
                    return Ok(Some(lyrics));
                }
            }
            Err(error) => failure = Some(error),
        }
    }
    failure.map_or(Ok(None), Err)
}

/// What the library has for words somebody typed.
pub async fn search_by_hand(query: &str) -> Result<Vec<Record>> {
    let query = query.trim();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let mut records = search(&[("q", query)]).await?;
    records.retain(|record| !record.is_blank());
    records.truncate(MANUAL_RESULTS);
    Ok(records)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lyrics::matching::Speed;

    fn wanted(title: &str, artist: &str, seconds: u64) -> Wanted {
        Wanted {
            title: title.into(),
            artist: artist.into(),
            duration_ms: seconds * 1000,
            speed: Speed::of(title),
        }
    }

    #[test]
    fn nulls_of_an_answer_are_read_as_nothing() {
        let record: Record = serde_json::from_str(
            r#"{"id":1,"trackName":"A","artistName":null,"duration":12.5,"syncedLyrics":null,"plainLyrics":"x"}"#,
        )
        .expect("a record");
        assert_eq!(record.duration_ms(), 12_500);
        assert!(!record.is_synced() && !record.is_blank());
    }

    #[test]
    fn a_timed_record_wins_over_a_closer_plain_one() {
        let plain = Record {
            track_name: "Song".into(),
            artist_name: "Artist".into(),
            duration: 200.,
            plain_lyrics: "words".into(),
            ..Record::default()
        };
        let timed = Record {
            duration: 206.,
            synced_lyrics: "[00:10.00]words".into(),
            ..plain.clone()
        };
        let found = best(&[plain, timed], &wanted("Song", "Artist", 200)).expect("a match");
        assert!(found.synced);
        assert_eq!(found.source.as_deref(), Some("LRCLIB"));
        assert_eq!(found.lines[0].start_ms, 10_000);
    }

    #[test]
    fn a_slowed_copy_gets_stretched_lines() {
        let record = Record {
            track_name: "Song".into(),
            artist_name: "Artist".into(),
            duration: 200.,
            synced_lyrics: "[00:10.00]words".into(),
            ..Record::default()
        };
        let found = best(&[record], &wanted("Song (slowed)", "Artist", 250)).expect("a match");
        assert_eq!(found.lines[0].start_ms, 12_500);
    }

    #[test]
    fn a_track_without_words_says_so() {
        let record = Record {
            instrumental: true,
            ..Record::default()
        };
        let lyrics = record.lyrics().expect("a note");
        assert_eq!(lyrics.lines[0].text, "[Instrumental]");
    }
}
