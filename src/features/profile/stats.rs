//! What the profile's cards show, computed from the local listening history
//! (`lib/formatProfileStats.ts` and the server's statistics).

use std::collections::HashMap;

use chrono::{DateTime, Duration, Utc};
use gpui::SharedString;

use crate::{
    i18n::{t, t_with},
    models::Track,
    state::{history::HistoryItem, profile::ProfileRange},
};

/// The oldest play that counts for `range`.
pub fn range_start(range: ProfileRange, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
    match range {
        ProfileRange::Week => Some(now - Duration::days(7)),
        ProfileRange::Month => Some(now - Duration::days(30)),
        ProfileRange::All => None,
    }
}

fn within(
    items: &[HistoryItem],
    since: Option<DateTime<Utc>>,
) -> impl Iterator<Item = &HistoryItem> {
    items
        .iter()
        .filter(move |item| since.is_none_or(|since| item.played_at >= since))
}

/// The most played tracks; ties go to the one played last. `items` are newest first.
pub fn top_tracks(items: &[HistoryItem], since: Option<DateTime<Utc>>, limit: usize) -> Vec<Track> {
    let mut seen: HashMap<&str, usize> = HashMap::new();
    let mut ranked: Vec<(usize, &Track)> = Vec::new();
    for item in within(items, since) {
        match seen.get(item.track.id.as_str()) {
            Some(&ix) => ranked[ix].0 += 1,
            None => {
                seen.insert(&item.track.id, ranked.len());
                ranked.push((1, &item.track));
            }
        }
    }
    // stable: equal counts keep the newest first
    ranked.sort_by_key(|(plays, _)| std::cmp::Reverse(*plays));
    ranked
        .into_iter()
        .take(limit)
        .map(|(_, track)| track.clone())
        .collect()
}

/// The length of everything played.
pub fn listened_ms(items: &[HistoryItem], since: Option<DateTime<Utc>>) -> u64 {
    within(items, since)
        .map(|item| item.track.duration_ms)
        .sum()
}

/// How many plays fall inside the range.
pub fn plays(items: &[HistoryItem], since: Option<DateTime<Utc>>) -> usize {
    within(items, since).count()
}

/// One of the most played artists.
#[derive(Clone, Debug, PartialEq)]
pub struct ArtistStat {
    pub id: Option<String>,
    pub name: String,
    pub plays: usize,
    /// The cover of their last played track, until the artist's own picture arrives.
    pub cover_url: String,
}

/// The most played artists; every credited artist of a play counts.
pub fn top_artists(
    items: &[HistoryItem],
    since: Option<DateTime<Utc>>,
    limit: usize,
) -> Vec<ArtistStat> {
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut ranked: Vec<ArtistStat> = Vec::new();
    for item in within(items, since) {
        for artist in item.track.artists.iter().filter(|a| !a.name.is_empty()) {
            let key = artist.name.to_lowercase();
            match seen.get(&key) {
                Some(&ix) => {
                    ranked[ix].plays += 1;
                    if ranked[ix].id.is_none() {
                        ranked[ix].id.clone_from(&artist.id);
                    }
                }
                None => {
                    seen.insert(key, ranked.len());
                    ranked.push(ArtistStat {
                        id: artist.id.clone(),
                        name: artist.name.clone(),
                        plays: 1,
                        cover_url: item.track.cover_url().to_owned(),
                    });
                }
            }
        }
    }
    ranked.sort_by_key(|artist| std::cmp::Reverse(artist.plays));
    ranked.truncate(limit);
    ranked
}

/// The last played tracks, each once.
pub fn recent(items: &[HistoryItem], limit: usize) -> Vec<HistoryItem> {
    let mut out: Vec<HistoryItem> = Vec::new();
    for item in items {
        if out.len() == limit {
            break;
        }
        if out.iter().all(|seen| seen.track.id != item.track.id) {
            out.push(item.clone());
        }
    }
    out
}

fn counted(key: &str, count: u64) -> SharedString {
    let form = if count == 1 { "one" } else { "other" };
    t_with(&format!("{key}_{form}"), &[("count", &count.to_string())])
}

/// "2H 5 Min", or "41 Min" below an hour.
pub fn listened_label(ms: u64) -> SharedString {
    let minutes = ms / 60_000;
    let hours = minutes / 60;
    if hours == 0 {
        return t_with(
            "profile.listened_minutes",
            &[("minutes", &minutes.to_string())],
        );
    }
    t_with(
        "profile.listened_time",
        &[
            ("hours", &hours.to_string()),
            ("minutes", &(minutes % 60).to_string()),
        ],
    )
}

/// "12 tracks · 1 hr 4 min".
pub fn playlist_meta(tracks: usize, duration_ms: u64) -> SharedString {
    let minutes = duration_ms / 60_000;
    let length = if minutes >= 60 {
        format!(
            "{} {} {} {}",
            minutes / 60,
            t("playlist.hr"),
            minutes % 60,
            t("playlist.min")
        )
    } else {
        format!("{minutes} {}", t("playlist.min"))
    };
    format!("{} · {length}", counted("profile.tracks", tracks as u64)).into()
}

/// How long ago a track was played.
pub fn played_ago(played_at: DateTime<Utc>, now: DateTime<Utc>) -> SharedString {
    let minutes = (now - played_at).num_minutes().max(1) as u64;
    if minutes < 60 {
        counted("profile.minutes_ago", minutes)
    } else if minutes < 1440 {
        counted("profile.hours_ago", minutes / 60)
    } else {
        counted("profile.days_ago", minutes / 1440)
    }
}

/// `3:07`, or `1:02:09` past an hour.
pub fn clock(ms: u64) -> String {
    let total = ms / 1000;
    let (hours, minutes, seconds) = (total / 3600, total % 3600 / 60, total % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::TrackArtist;

    fn now() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-12-22T12:00:00Z")
            .unwrap()
            .with_timezone(&Utc)
    }

    fn play(id: &str, artists: &[&str], days_ago: i64) -> HistoryItem {
        HistoryItem {
            track: Track {
                id: id.into(),
                duration_ms: 180_000,
                artists: artists
                    .iter()
                    .map(|name| TrackArtist {
                        id: None,
                        name: (*name).into(),
                    })
                    .collect(),
                ..Default::default()
            },
            played_at: now() - Duration::days(days_ago),
        }
    }

    fn history() -> Vec<HistoryItem> {
        vec![
            play("c", &["Z"], 0),
            play("a", &["X", "Y"], 1),
            play("b", &["Y"], 2),
            play("a", &["X", "Y"], 3),
            play("b", &["Y"], 20),
            play("b", &["Y"], 40),
        ]
    }

    fn ids(tracks: &[Track]) -> Vec<&str> {
        tracks.iter().map(|t| t.id.as_str()).collect()
    }

    #[test]
    fn ranks_tracks_within_the_range() {
        let items = history();
        let week = range_start(ProfileRange::Week, now());
        assert_eq!(ids(&top_tracks(&items, week, 5)), ["a", "c", "b"]);
        assert_eq!(ids(&top_tracks(&items, None, 2)), ["b", "a"]);
        assert_eq!(listened_ms(&items, week), 4 * 180_000);
        assert_eq!(
            listened_ms(&items, range_start(ProfileRange::Month, now())),
            5 * 180_000
        );
        assert_eq!(plays(&items, week), 4);
        assert_eq!(plays(&items, range_start(ProfileRange::Month, now())), 5);
        assert_eq!(plays(&items, None), 6);
    }

    #[test]
    fn counts_every_credited_artist() {
        let artists = top_artists(&history(), None, 2);
        assert_eq!(artists[0].name, "Y");
        assert_eq!(artists[0].plays, 5);
        assert_eq!(artists[1].name, "X");
        assert_eq!(artists.len(), 2);
    }

    #[test]
    fn lists_recent_tracks_once() {
        let recent = recent(&history(), 5);
        let ids: Vec<&str> = recent.iter().map(|i| i.track.id.as_str()).collect();
        assert_eq!(ids, ["c", "a", "b"]);
    }

    #[test]
    fn writes_times() {
        assert_eq!(clock(187_000), "3:07");
        assert_eq!(clock(3_729_000), "1:02:09");
        assert_eq!(listened_label(41 * 60_000).as_ref(), "41 Min");
        assert_eq!(listened_label(125 * 60_000).as_ref(), "2H 5 Min");
        assert_eq!(
            played_ago(now() - Duration::minutes(1), now()).as_ref(),
            "1 minute"
        );
        assert_eq!(
            playlist_meta(2, 64 * 60_000).as_ref(),
            "2 tracks · 1 hr 4 min"
        );
    }
}
