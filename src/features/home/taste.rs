//! What the listener likes, read from likes and history: seeds and styles of the wave and mixes.

use std::collections::{HashMap, HashSet};

use gpui::App;

use crate::{
    models::Track,
    state::{History, Library, Services, liked_songs, wave_prefs_store::WaveDiscovery},
};

const LIKE_WEIGHT: u32 = 3;
const PLAY_WEIGHT: u32 = 1;
const STYLE_COUNT: usize = 5;

/// One primary artist of the listener's tracks.
#[derive(Clone, Debug, PartialEq)]
pub struct ArtistTaste {
    pub name: String,
    pub weight: u32,
    pub tracks: Vec<Track>,
}

/// A wave style: a corner of the taste and its share of all listening.
#[derive(Clone, Debug, PartialEq)]
pub struct Style {
    pub id: String,
    pub name: String,
    pub share: f32,
}

/// Likes and history of the shown service, without local files and hidden tracks.
#[derive(Default)]
pub struct Taste {
    pub liked: Vec<Track>,
    /// Newest first, one entry per play.
    pub plays: Vec<Track>,
}

impl Taste {
    pub fn read(cx: &App) -> Self {
        let library = Library::global(cx);
        let library = library.read(cx);
        let services = Services::global(cx).read(cx);
        let usable = |track: &&Track| {
            !track.is_local() && !library.is_track_hidden(track) && services.shows(&track.id, cx)
        };
        Self {
            liked: liked_songs(cx).iter().filter(usable).cloned().collect(),
            plays: History::global(cx)
                .read(cx)
                .items()
                .iter()
                .map(|item| &item.track)
                .filter(usable)
                .cloned()
                .collect(),
        }
    }

    /// Every track once: likes first, then history.
    pub fn distinct(&self) -> Vec<Track> {
        unique(self.liked.iter().chain(&self.plays))
    }

    /// Primary artists, the heaviest first; ties keep the order of first appearance.
    pub fn artists(&self) -> Vec<ArtistTaste> {
        let mut order: Vec<ArtistTaste> = Vec::new();
        let mut index: HashMap<String, usize> = HashMap::new();
        let weighted = self
            .liked
            .iter()
            .map(|track| (track, LIKE_WEIGHT))
            .chain(self.plays.iter().map(|track| (track, PLAY_WEIGHT)));
        for (track, weight) in weighted {
            let Some(name) = primary_artist(track) else {
                continue;
            };
            let at = *index.entry(name.to_lowercase()).or_insert_with(|| {
                order.push(ArtistTaste {
                    name: name.to_owned(),
                    weight: 0,
                    tracks: Vec::new(),
                });
                order.len() - 1
            });
            let artist = &mut order[at];
            artist.weight += weight;
            if !artist.tracks.iter().any(|known| known.id == track.id) {
                artist.tracks.push(track.clone());
            }
        }
        order.sort_by_key(|artist| std::cmp::Reverse(artist.weight));
        order
    }

    /// The top artists as wave styles.
    pub fn styles(&self) -> Vec<Style> {
        let artists = self.artists();
        let total: u32 = artists.iter().map(|artist| artist.weight).sum();
        artists
            .into_iter()
            .take(STYLE_COUNT)
            .map(|artist| Style {
                id: artist.name.to_lowercase(),
                share: artist.weight as f32 / total.max(1) as f32,
                name: artist.name,
            })
            .collect()
    }

    /// Where the wave may start. `chart` stands in for an empty library and freshens `Fresh`.
    pub fn wave_seeds(
        &self,
        style: Option<&str>,
        discovery: WaveDiscovery,
        chart: &[Track],
    ) -> Vec<Track> {
        let pool = match discovery {
            WaveDiscovery::Familiar if !self.liked.is_empty() => unique(&self.liked),
            WaveDiscovery::Familiar | WaveDiscovery::Balanced => self.distinct(),
            WaveDiscovery::Fresh => unique(self.plays.iter().take(20).chain(chart)),
        };
        let styled: Vec<Track> = match style {
            Some(style) => self
                .distinct()
                .into_iter()
                .filter(|track| {
                    primary_artist(track).is_some_and(|name| name.to_lowercase() == style)
                })
                .collect(),
            None => Vec::new(),
        };
        if !styled.is_empty() {
            styled
        } else if pool.is_empty() {
            unique(chart)
        } else {
            pool
        }
    }
}

fn primary_artist(track: &Track) -> Option<&str> {
    track
        .artists
        .iter()
        .map(|artist| artist.name.trim())
        .find(|name| !name.is_empty() && !name.eq_ignore_ascii_case("unknown"))
}

fn unique<'a>(tracks: impl IntoIterator<Item = &'a Track>) -> Vec<Track> {
    let mut seen = HashSet::new();
    tracks
        .into_iter()
        .filter(|track| seen.insert(track.id.as_str()))
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::TrackArtist;

    fn track(id: &str, artist: &str) -> Track {
        Track {
            id: id.into(),
            artists: vec![TrackArtist {
                id: None,
                name: artist.into(),
            }],
            ..Track::default()
        }
    }

    #[test]
    fn likes_outweigh_plays_and_shares_sum_up() {
        let taste = Taste {
            liked: vec![track("1", "A")],
            plays: vec![track("2", "B"), track("2", "B"), track("3", "a")],
        };
        let artists = taste.artists();
        assert_eq!((artists[0].name.as_str(), artists[0].weight), ("A", 4));
        assert_eq!(artists[1].tracks.len(), 1);
        let share: f32 = taste.styles().iter().map(|style| style.share).sum();
        assert!((share - 1.).abs() < 1e-5);
    }

    #[test]
    fn wave_seeds_follow_style_discovery_and_fall_back_to_the_chart() {
        let taste = Taste {
            liked: vec![track("1", "A")],
            plays: vec![track("2", "B")],
        };
        let chart = [track("9", "Z")];
        let ids = |seeds: Vec<Track>| seeds.into_iter().map(|t| t.id).collect::<Vec<_>>();
        use WaveDiscovery::*;
        assert_eq!(ids(taste.wave_seeds(None, Familiar, &chart)), ["1"]);
        assert_eq!(ids(taste.wave_seeds(None, Balanced, &chart)), ["1", "2"]);
        assert_eq!(ids(taste.wave_seeds(None, Fresh, &chart)), ["2", "9"]);
        assert_eq!(ids(taste.wave_seeds(Some("b"), Balanced, &chart)), ["2"]);
        assert_eq!(
            ids(Taste::default().wave_seeds(None, Balanced, &chart)),
            ["9"]
        );
    }
}
