//! Finding the lyrics of a track: LRCLIB, NetEase and YouTube Music, asked together.
//! Port of `lib/api.ts` (`getLyrics`) of the Tauri app and what stands behind it.
//!
//! Everything runs inside [`crate::runtime::io`].

mod canonical;
pub mod language;
pub mod lrc;
pub mod lrclib;
pub mod matching;
mod netease;

use std::{future::Future, time::Duration};

use crate::{
    innertube::{
        self, Error, Result,
        catalog::{SearchFilter, search_raw},
    },
    models::{Lyrics, SearchResult, Track},
    runtime,
};
use matching::{Speed, Wanted};

/// NetEase is far away; without an answer by then the lines go without word timing.
const NETEASE_TIMEOUT: Duration = Duration::from_millis(3_500);
const YOUTUBE_TIMEOUT: Duration = Duration::from_secs(6);
const LRCLIB_TIMEOUT: Duration = Duration::from_secs(15);
/// A shorter text is a placeholder, not lyrics.
const FEWEST_LINES: usize = 3;

type Found = Result<Option<Lyrics>>;

async fn within(limit: Duration, search: impl Future<Output = Found>) -> Found {
    tokio::time::timeout(limit, search)
        .await
        .unwrap_or_else(|_| Err(Error::Network("the lyrics search took too long".into())))
}

fn is_synced(found: &Found) -> bool {
    matches!(found, Ok(Some(lyrics)) if lyrics.synced)
}

/// The best lyrics of `track`, or `NotFound` when every source answered that it has none.
///
/// Word timing wins, then LRCLIB, YouTube Music and NetEase lines, then plain text.
pub async fn find(track: &Track) -> Result<Lyrics> {
    if track.title.trim().is_empty() {
        return Err(Error::NotFound);
    }
    let (first, second) = (track.clone(), track.clone());
    // dropping these stops them
    let lrclib = runtime::io(async move { within(LRCLIB_TIMEOUT, from_lrclib(&first)).await });
    let youtube = runtime::io(async move { within(YOUTUBE_TIMEOUT, from_youtube(&second)).await });

    let netease = within(NETEASE_TIMEOUT, netease::find(&Wanted::of(track))).await;
    if matches!(&netease, Ok(Some(lyrics)) if lyrics.has_words()) {
        return choose(netease, Ok(None), Ok(None));
    }
    let lrclib = lrclib.await.map_err(Error::from).and_then(|found| found);
    if is_synced(&lrclib) {
        return choose(netease, lrclib, Ok(None));
    }
    let youtube = youtube.await.map_err(Error::from).and_then(|found| found);
    choose(netease, lrclib, youtube)
}

fn choose(netease: Found, lrclib: Found, youtube: Found) -> Result<Lyrics> {
    let mut failure = None;
    let mut open = |found: Found, name: &str| {
        found.unwrap_or_else(|error| {
            log::info!("lyrics from {name}: {error}");
            failure = Some(error);
            None
        })
    };
    let netease = open(netease, "NetEase");
    let youtube = open(youtube, "YouTube Music");
    let lrclib = open(lrclib, "LRCLIB");
    // the first of the best kind is taken
    let mut found: Vec<Lyrics> = [lrclib, youtube, netease].into_iter().flatten().collect();
    // among plain texts YouTube's is the licensed one
    if let [first, second, ..] = found.as_mut_slice()
        && !first.synced
        && !second.synced
    {
        std::mem::swap(first, second);
    }
    let best = found.into_iter().reduce(|best, next| {
        if next.quality() > best.quality() {
            next
        } else {
            best
        }
    });
    match (best, failure) {
        (Some(lyrics), _) => Ok(lyrics),
        (None, Some(error)) => Err(error),
        (None, None) => Err(Error::NotFound),
    }
}

async fn from_lrclib(track: &Track) -> Found {
    let wanted = Wanted::of(track);
    // re-uploads are named freely, so a catalogue names the song first
    if track.is_soundcloud()
        && let Some(lyrics) = canonical::find(&wanted).await?
    {
        return Ok(Some(lyrics));
    }
    lrclib::find(&wanted).await
}

fn worth_showing(lyrics: Lyrics) -> Option<Lyrics> {
    let written = lyrics.lines.iter().filter(|line| {
        let text = line.text.trim();
        !text.is_empty() && text != "♪"
    });
    (written.count() >= FEWEST_LINES).then_some(lyrics)
}

async fn of_video(id: &str) -> Found {
    match innertube::lyrics::fetch(id).await {
        Ok(lyrics) => Ok(worth_showing(lyrics)),
        Err(Error::NotFound) => Ok(None),
        Err(error) => Err(error),
    }
}

/// YouTube's own lyrics: of the video itself, else of the same song in the YouTube Music
/// catalogue, stretched when the track is a slowed or sped-up copy.
async fn from_youtube(track: &Track) -> Found {
    let wanted = Wanted::of(track);
    let own = (!track.is_soundcloud() && !track.is_local()).then_some(track.id.as_str());
    if let Some(id) = own
        && wanted.speed == Speed::Normal
        && let Some(lyrics) = of_video(id).await?
    {
        return Ok(Some(lyrics));
    }
    let names = wanted.names();
    let search = |index: usize| {
        let query = names
            .get(index)
            .map(|name| format!("{} {}", name.artist, name.title));
        async move {
            match query {
                Some(query) => search_raw(&query, Some(SearchFilter::Track)).await,
                None => Ok(Vec::new()),
            }
        }
    };
    let (first, second) = tokio::join!(search(0), search(1));
    let results = match (first, second) {
        (Err(error), Err(_)) => return Err(error),
        (first, second) => [first.unwrap_or_default(), second.unwrap_or_default()].concat(),
    };
    let tracks: Vec<Track> = results
        .into_iter()
        .filter_map(|result| match result {
            SearchResult::Track(track) => Some(track),
            _ => None,
        })
        .collect();
    let Some((found, scale)) = matching::pick(&names, &tracks, &wanted) else {
        return Ok(None);
    };
    if own == Some(found.id.as_str()) {
        return Ok(None);
    }
    Ok(of_video(&found.id)
        .await?
        .map(|lyrics| lyrics.scaled(scale)))
}

#[cfg(test)]
mod tests;
