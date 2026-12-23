//! The public rows of the home page from `catalog::home` and `catalog::charts`, kept in memory.

use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, LazyLock},
    time::{Duration, Instant},
};

use parking_lot::Mutex;

use crate::{
    innertube::{self, catalog},
    models::{SearchResult, Shelf, Track, TrackArtist},
    soundcloud,
    state::MusicService,
};

const FRESH: Duration = Duration::from_secs(10 * 60);
const ROW_LIMIT: usize = 20;
const PLAYLIST_LIMIT: usize = 8;

/// An album or public playlist card.
#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub id: String,
    pub title: String,
    /// Album credits; empty for a playlist.
    pub artists: Vec<TrackArtist>,
    /// The playlist's byline.
    pub author: String,
    pub cover_url: String,
}

/// What the shelves hold, by kind.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Feed {
    pub albums: Vec<Card>,
    /// The most played songs on the shelves, the most played first.
    pub tracks: Vec<Track>,
    pub playlists: Vec<Card>,
}

impl Feed {
    pub fn from_shelves(shelves: &[Shelf]) -> Self {
        let mut feed = Self::default();
        let mut seen = HashSet::new();
        for item in shelves.iter().flat_map(|shelf| &shelf.items) {
            match item {
                SearchResult::Track(track) => {
                    if !track.unavailable && seen.insert(track.id.clone()) {
                        feed.tracks.push(track.clone());
                    }
                }
                SearchResult::Album {
                    id,
                    title,
                    artists,
                    cover,
                    ..
                } => {
                    if seen.insert(id.clone()) {
                        feed.albums.push(Card {
                            id: id.clone(),
                            title: title.clone(),
                            artists: artists.clone(),
                            author: String::new(),
                            cover_url: cover.as_ref().map(|c| c.url.clone()).unwrap_or_default(),
                        });
                    }
                }
                SearchResult::Playlist {
                    id,
                    title,
                    author,
                    cover,
                } => {
                    if seen.insert(id.clone()) {
                        feed.playlists.push(Card {
                            id: id.clone(),
                            title: title.clone(),
                            artists: Vec::new(),
                            author: author.clone().unwrap_or_default(),
                            cover_url: cover.as_ref().map(|c| c.url.clone()).unwrap_or_default(),
                        });
                    }
                }
                SearchResult::Artist { .. } => {}
            }
        }
        feed.tracks
            .sort_by_key(|track| std::cmp::Reverse(track.plays.unwrap_or(0)));
        feed.tracks.truncate(ROW_LIMIT);
        feed.albums.truncate(ROW_LIMIT);
        feed.playlists.truncate(PLAYLIST_LIMIT);
        feed
    }

    pub fn is_empty(&self) -> bool {
        self.albums.is_empty() && self.tracks.is_empty() && self.playlists.is_empty()
    }
}

type Kept = HashMap<MusicService, (Instant, Arc<Feed>)>;

static CACHE: LazyLock<Mutex<Kept>> = LazyLock::new(Default::default);

/// The last answer of a service and whether it is still fresh.
pub fn cached(service: MusicService) -> Option<(Arc<Feed>, bool)> {
    CACHE
        .lock()
        .get(&service)
        .map(|(at, feed)| (feed.clone(), at.elapsed() < FRESH))
}

/// Keeps `feed` for the next visit; a partial one is shown but asked for again.
pub fn keep(service: MusicService, feed: Arc<Feed>, complete: bool) {
    let now = Instant::now();
    let at = if complete {
        now
    } else {
        now.checked_sub(FRESH).unwrap_or(now)
    };
    CACHE.lock().insert(service, (at, feed));
}

/// Both pages at once. One failing keeps the other; the error is for when nothing came.
pub async fn load(service: MusicService) -> Result<(Feed, bool), innertube::Error> {
    let (home, charts) = match service {
        MusicService::Youtube => futures::join!(catalog::home(), catalog::charts()),
        MusicService::SoundCloud => {
            futures::join!(soundcloud::selections(), soundcloud::charts())
        }
    };
    combine(home, charts)
}

fn combine(
    home: Result<Vec<Shelf>, innertube::Error>,
    charts: Result<Vec<Shelf>, innertube::Error>,
) -> Result<(Feed, bool), innertube::Error> {
    let complete = home.is_ok() && charts.is_ok();
    let mut shelves = Vec::new();
    let mut failure = None;
    for answer in [charts, home] {
        match answer {
            Ok(more) => shelves.extend(more),
            Err(error) => {
                log::warn!("home shelves: {error}");
                failure = Some(error);
            }
        }
    }
    let feed = Feed::from_shelves(&shelves);
    match failure {
        Some(error) if feed.is_empty() => Err(error),
        _ => Ok((feed, complete)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(id: &str, plays: u64) -> SearchResult {
        SearchResult::Track(Track {
            id: id.into(),
            plays: Some(plays),
            ..Track::default()
        })
    }

    #[test]
    fn one_failing_page_keeps_the_other() {
        let shelf = Shelf {
            title: "Songs".into(),
            items: vec![song("a", 1), song("b", 5), song("a", 1)],
        };
        let down = || Err(innertube::Error::NotFound);
        let (feed, complete) = combine(Ok(vec![shelf]), down()).expect("partial");
        assert!(!complete);
        assert_eq!(
            feed.tracks.iter().map(|t| &t.id).collect::<Vec<_>>(),
            ["b", "a"]
        );
        assert!(combine(down(), down()).is_err());
    }
}
