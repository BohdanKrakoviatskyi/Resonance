//! Port of `engine/playlistShuffle.ts`: a playlist is shuffled lazily, a window at a time.

use std::{collections::HashSet, sync::Arc};

use crate::models::Track;

pub const PLAYLIST_CONTEXT_PREFIX: &str = "playlist:";
pub const SHUFFLE_WINDOW: usize = 100;
pub const SHUFFLE_REFILL_AT: usize = 25;
pub const SHUFFLE_REFILL_CHUNK: usize = 50;

pub fn is_playlist_context(context: Option<&str>) -> bool {
    context.is_some_and(|c| c.starts_with(PLAYLIST_CONTEXT_PREFIX))
}

/// A Fisher-Yates shuffle of `0..size` that only does the work of what is drawn.
#[derive(Debug)]
pub struct LazyShuffle {
    pool: Vec<u32>,
    drawn: usize,
}

impl LazyShuffle {
    /// `first` counts as already drawn.
    pub fn new(size: usize, first: Option<usize>) -> Self {
        let mut pool: Vec<u32> = (0..size as u32).collect();
        let mut drawn = 0;
        if let Some(first) = first.filter(|first| *first < size) {
            pool.swap(0, first);
            drawn = 1;
        }
        Self { pool, drawn }
    }

    pub fn remaining(&self) -> usize {
        self.pool.len() - self.drawn
    }

    pub fn draw(&mut self, count: usize) -> Vec<usize> {
        let count = count.min(self.remaining());
        (0..count)
            .map(|_| {
                let swap = rand::random_range(self.drawn..self.pool.len());
                self.pool.swap(self.drawn, swap);
                self.drawn += 1;
                self.pool[self.drawn - 1] as usize
            })
            .collect()
    }

    /// Adds indices to the undrawn part.
    pub fn grow(&mut self, extra: usize) {
        let size = self.pool.len() as u32;
        self.pool.extend(size..size + extra as u32);
    }
}

/// The playlist a queue was started from.
#[derive(Debug)]
pub struct PlaylistSource {
    pub context: String,
    /// Shared with the player's master queue instead of being copied.
    pub tracks: Arc<Vec<Track>>,
    pub shuffle: Option<LazyShuffle>,
    pub removed: HashSet<String>,
}

impl PlaylistSource {
    pub fn index_of(&self, track: &Track) -> Option<usize> {
        self.tracks
            .iter()
            .position(|item| item == track)
            .or_else(|| self.tracks.iter().position(|item| item.id == track.id))
    }

    pub fn draw(&mut self, count: usize) -> Vec<Track> {
        let Self {
            tracks,
            shuffle,
            removed,
            ..
        } = self;
        let Some(shuffle) = shuffle else {
            return Vec::new();
        };
        let mut drawn = Vec::new();
        while drawn.len() < count {
            let batch = shuffle.draw(count - drawn.len());
            if batch.is_empty() {
                break;
            }
            for index in batch {
                if let Some(track) = tracks.get(index)
                    && !removed.contains(&track.id)
                {
                    drawn.push(track.clone());
                }
            }
        }
        drawn
    }

    /// Appends the tracks the source did not have yet and returns them.
    pub fn merge(&mut self, loaded: &[Track]) -> Vec<Track> {
        let known: HashSet<&str> = self.tracks.iter().map(|t| t.id.as_str()).collect();
        let added: Vec<Track> = loaded
            .iter()
            .filter(|t| !known.contains(t.id.as_str()))
            .cloned()
            .collect();
        if !added.is_empty() {
            Arc::make_mut(&mut self.tracks).extend(added.iter().cloned());
            if let Some(shuffle) = &mut self.shuffle {
                shuffle.grow(added.len());
            }
        }
        added
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{HashMap, HashSet};

    use super::*;

    #[test]
    fn draws_every_index_once_with_the_pinned_one_first() {
        let mut shuffle = LazyShuffle::new(1000, Some(437));
        let mut drawn = vec![437];
        drawn.extend(shuffle.draw(400));
        drawn.extend(shuffle.draw(10_000));
        assert_eq!(drawn.len(), 1000);
        assert_eq!(drawn.iter().collect::<HashSet<_>>().len(), 1000);
        assert_eq!(shuffle.remaining(), 0);
        assert!(shuffle.draw(5).is_empty());
    }

    #[test]
    fn folds_later_indices_into_the_undrawn_part() {
        let mut shuffle = LazyShuffle::new(3, Some(1));
        let mut all = vec![1];
        all.extend(shuffle.draw(1));
        shuffle.grow(5);
        all.extend(shuffle.draw(100));
        all.sort_unstable();
        assert_eq!(all, (0..8).collect::<Vec<_>>());
    }

    #[test]
    fn is_close_to_uniform() {
        let runs = 24_000;
        let mut counts = HashMap::new();
        for _ in 0..runs {
            *counts
                .entry(LazyShuffle::new(4, Some(0)).draw(3))
                .or_insert(0) += 1;
        }
        assert_eq!(counts.len(), 6);
        for count in counts.values() {
            assert!((*count - runs / 6i32).abs() < runs / 6 / 10);
        }
    }

    #[test]
    fn only_playlist_contexts_match() {
        assert!(is_playlist_context(Some("playlist:abc")));
        assert!(is_playlist_context(Some("playlist:likes")));
        for other in [
            Some("album:abc"),
            Some("radio:abc"),
            Some("Liked Songs"),
            None,
        ] {
            assert!(!is_playlist_context(other));
        }
    }
}
