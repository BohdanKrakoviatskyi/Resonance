//! "Your Mixes" without the original app's server: the radio of a track of each top artist, one set a day.

use serde::{Deserialize, Serialize};

use super::taste::ArtistTaste;
use crate::{models::Track, sources, state::MusicService, storage};

const STORAGE_KEY: &str = "resonance_daily_mixes_v1";
const SOUNDCLOUD_STORAGE_KEY: &str = "resonance_daily_mixes_soundcloud_v1";
const SOUNDCLOUD_ID: &str = "daily-mix-sc-";
const MIX_LIMIT: usize = 6;
const ARTIST_LINE: usize = 4;
/// With fewer distinct tracks than this the page shows public playlists instead.
pub const MIN_SEEDS: usize = 5;

/// One mix of the day.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DailyMix {
    /// `daily-mix-1` and on, `daily-mix-sc-1` for SoundCloud.
    pub id: String,
    pub title: String,
    pub artists: Vec<String>,
    pub tracks: Vec<Track>,
}

impl DailyMix {
    pub fn cover_url(&self) -> &str {
        self.tracks
            .iter()
            .map(Track::cover_url)
            .find(|url| !url.is_empty())
            .unwrap_or_default()
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Stored {
    day: String,
    mixes: Vec<DailyMix>,
}

/// The local calendar day.
pub fn today() -> String {
    chrono::Local::now().date_naive().to_string()
}

fn storage_key(service: MusicService) -> &'static str {
    match service {
        MusicService::Youtube => STORAGE_KEY,
        MusicService::SoundCloud => SOUNDCLOUD_STORAGE_KEY,
    }
}

/// The mixes already built today.
pub fn stored(service: MusicService) -> Option<Vec<DailyMix>> {
    storage::load::<Stored>(storage_key(service))
        .filter(|stored| stored.day == today() && !stored.mixes.is_empty())
        .map(|stored| stored.mixes)
}

/// A stored mix by its id, for the collection page.
pub fn daily_mix(id: &str) -> Option<DailyMix> {
    let service = if id.starts_with(SOUNDCLOUD_ID) {
        MusicService::SoundCloud
    } else {
        MusicService::Youtube
    };
    storage::load::<Stored>(storage_key(service))?
        .mixes
        .into_iter()
        .find(|mix| mix.id == id)
}

/// The same track of an artist all day, another one tomorrow.
fn pick(day: &str, artist: &str, count: usize) -> usize {
    let hash = day
        .bytes()
        .chain(artist.bytes())
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
    (hash % count.max(1) as u64) as usize
}

/// The artist line of a card: the seed's artist, then others of the mix, without repeats.
fn artist_line(first: &str, tracks: &[Track]) -> Vec<String> {
    let mut names = vec![first.to_owned()];
    for name in tracks.iter().flat_map(|track| &track.artists) {
        if names.len() >= ARTIST_LINE {
            break;
        }
        let name = name.name.trim();
        if !name.is_empty()
            && !name.eq_ignore_ascii_case("unknown")
            && !names
                .iter()
                .any(|known| known.to_lowercase() == name.to_lowercase())
        {
            names.push(name.to_owned());
        }
    }
    names
}

fn title(number: usize) -> String {
    let word = match crate::i18n::locale() {
        "ru" => "Микс",
        "uk" => "Мікс",
        _ => "Mix",
    };
    format!("{word} {number}")
}

/// Asks for a radio per top artist and stores what answered.
pub async fn build(service: MusicService, artists: Vec<ArtistTaste>) -> Vec<DailyMix> {
    let day = today();
    let seeds: Vec<(String, String)> = artists
        .into_iter()
        .filter(|artist| !artist.tracks.is_empty())
        .take(MIX_LIMIT)
        .map(|artist| {
            let at = pick(&day, &artist.name, artist.tracks.len());
            (artist.name, artist.tracks[at].id.clone())
        })
        .collect();
    let answers =
        futures::future::join_all(seeds.iter().map(|(_, seed)| sources::radio(seed))).await;
    let mut mixes: Vec<DailyMix> = Vec::new();
    for ((artist, _), answer) in seeds.iter().zip(answers) {
        let tracks: Vec<Track> = match answer {
            Ok(tracks) => tracks.into_iter().filter(|t| !t.unavailable).collect(),
            Err(error) => {
                log::warn!("daily mix: {error}");
                continue;
            }
        };
        if tracks.is_empty() {
            continue;
        }
        let number = mixes.len() + 1;
        mixes.push(DailyMix {
            id: match service {
                MusicService::Youtube => format!("daily-mix-{number}"),
                MusicService::SoundCloud => format!("{SOUNDCLOUD_ID}{number}"),
            },
            title: title(number),
            artists: artist_line(artist, &tracks),
            tracks,
        });
    }
    if !mixes.is_empty() {
        storage::save(
            storage_key(service),
            &Stored {
                day,
                mixes: mixes.clone(),
            },
        );
    }
    mixes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::TrackArtist;

    #[test]
    fn the_pick_holds_for_the_day_and_stays_in_range() {
        assert_eq!(pick("2026-12-22", "A", 7), pick("2026-12-22", "A", 7));
        assert!((0..30).any(|d| pick(&format!("d{d}"), "A", 7) != pick("d0", "A", 7)));
        assert!(pick("d", "A", 3) < 3);
    }

    #[test]
    fn the_artist_line_starts_with_the_seed_and_skips_repeats() {
        let track = |names: &[&str]| Track {
            artists: names
                .iter()
                .map(|name| TrackArtist {
                    id: None,
                    name: (*name).into(),
                })
                .collect(),
            ..Track::default()
        };
        let tracks = [track(&["drake", "21 Savage"]), track(&["B", "C", "D"])];
        assert_eq!(
            artist_line("Drake", &tracks),
            ["Drake", "21 Savage", "B", "C"]
        );
    }
}
