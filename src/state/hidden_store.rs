//! Port of `player/store/hiddenStore.ts`: what recommendations must not play, kept locally as
//! part of the library.

use serde::{Deserialize, Serialize};

use super::{Notify, library::Library};
use crate::models::Track;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HiddenKind {
    #[default]
    Track,
    Artist,
}

/// A hidden song or artist.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct HiddenItem {
    /// Video id, or the artist's channel id (its name when YouTube gives none).
    pub id: String,
    pub kind: HiddenKind,
    pub title: String,
    pub artist: String,
    pub duration_ms: u64,
    pub cover_url: String,
    pub hidden_at: String,
}

/// Words that start a version suffix: "song - slowed reverb" is the same song.
const VERSION_TAGS: [&str; 13] = [
    "slowed",
    "reverb",
    "remix",
    "edit",
    "version",
    "extended",
    "instrumental",
    "acoustic",
    "live",
    "remaster",
    "remastered",
    "prod",
    "feat",
];

fn artist_key(name: &str) -> String {
    let lower = name.to_lowercase();
    lower
        .split_whitespace()
        .filter(|word| {
            !word
                .strip_prefix('#')
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Artists named before the dash of "A x B - Song".
fn credited_in_title(title: &str) -> Vec<String> {
    let Some((head, _)) = [" - ", " – ", " — "]
        .iter()
        .filter_map(|dash| title.split_once(dash))
        .min_by_key(|(head, _)| head.len())
    else {
        return Vec::new();
    };
    let mut head = head.to_lowercase();
    for separator in [
        ",", "&", "+", " x ", " and ", " feat. ", " feat ", " ft. ", " ft ",
    ] {
        head = head.replace(separator, "\n");
    }
    head.lines().map(str::to_owned).collect()
}

fn song_key(title: &str, artist: &str) -> Option<String> {
    let mut depth = 0u32;
    let outside: String = title
        .to_lowercase()
        .chars()
        .filter(|c| match c {
            '(' | '[' | '{' => {
                depth += 1;
                false
            }
            ')' | ']' | '}' => {
                depth = depth.saturating_sub(1);
                false
            }
            _ => depth == 0,
        })
        .collect();
    let words: Vec<&str> = outside
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    let end = (0..words.len())
        .find(|&ix| {
            let word = words[ix];
            VERSION_TAGS.contains(&word)
                || word == "ft"
                || (matches!(word, "sped" | "speed") && words.get(ix + 1) == Some(&"up"))
        })
        .unwrap_or(words.len());
    if end == 0 {
        return None;
    }
    let artist = artist.to_lowercase();
    let first = artist.split([',', '&']).next().unwrap_or("");
    let first = first.split(" x ").next().unwrap_or("");
    let first = first.split(" feat").next().unwrap_or("").trim();
    Some(format!("{first}|{}", words[..end].join(" ")))
}

fn first_artist(track: &Track) -> &str {
    track
        .artists
        .first()
        .map_or("", |artist| artist.name.trim())
}

/// Whether the track is hidden, by id, by artist, or as another upload of a hidden song.
pub fn is_hidden_track(track: &Track, items: &[HiddenItem]) -> bool {
    if items.is_empty() {
        return false;
    }
    let song = song_key(&track.title, first_artist(track));
    let names: Vec<String> = track
        .artists
        .iter()
        .map(|artist| artist.name.clone())
        .chain(credited_in_title(&track.title))
        .map(|name| artist_key(&name))
        .collect();
    items.iter().any(|item| match item.kind {
        HiddenKind::Artist => {
            names.contains(&artist_key(&item.artist))
                || track
                    .artists
                    .iter()
                    .any(|a| a.id.as_deref() == Some(&item.id))
        }
        HiddenKind::Track => {
            item.id == track.id || (song.is_some() && song_key(&item.title, &item.artist) == song)
        }
    })
}

impl Library {
    /// Newest first.
    pub fn hidden(&self) -> &[HiddenItem] {
        &self.data.hidden
    }

    pub fn is_hidden(&self, id: &str) -> bool {
        self.data.hidden.iter().any(|item| item.id == id)
    }

    pub fn is_track_hidden(&self, track: &Track) -> bool {
        is_hidden_track(track, &self.data.hidden)
    }

    /// Hides by id; a channel id hides the artist named `label`, anything else a track.
    pub fn hide(&mut self, id: &str, label: &str, cx: &mut impl Notify) {
        let artist = id.starts_with("UC");
        self.push_hidden(
            HiddenItem {
                id: id.to_owned(),
                kind: if artist {
                    HiddenKind::Artist
                } else {
                    HiddenKind::Track
                },
                title: label.to_owned(),
                artist: if artist {
                    label.to_owned()
                } else {
                    String::new()
                },
                ..Default::default()
            },
            cx,
        );
    }

    /// Hides a song, or its first artist.
    pub fn hide_track(
        &mut self,
        kind: HiddenKind,
        track: &Track,
        cx: &mut impl Notify,
    ) -> HiddenItem {
        let artist = first_artist(track).to_owned();
        let id = match kind {
            HiddenKind::Track => track.id.clone(),
            HiddenKind::Artist => track
                .artists
                .first()
                .and_then(|a| a.id.clone())
                .unwrap_or_else(|| artist.clone()),
        };
        let item = HiddenItem {
            id,
            kind,
            title: track.title.clone(),
            artist,
            duration_ms: track.duration_ms,
            cover_url: track.cover_url().to_owned(),
            hidden_at: String::new(),
        };
        self.push_hidden(item.clone(), cx);
        item
    }

    fn push_hidden(&mut self, mut item: HiddenItem, cx: &mut impl Notify) {
        item.hidden_at = super::now_rfc3339();
        self.data.hidden.retain(|other| other.id != item.id);
        self.data.hidden.insert(0, item);
        self.save(cx);
    }

    pub fn unhide(&mut self, id: &str, cx: &mut impl Notify) {
        self.data.hidden.retain(|item| item.id != id);
        self.save(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::TrackArtist;

    fn track(id: &str, title: &str, artist: &str) -> Track {
        Track {
            id: id.into(),
            title: title.into(),
            artists: vec![TrackArtist {
                id: None,
                name: artist.into(),
            }],
            ..Default::default()
        }
    }

    #[test]
    fn hides_other_uploads_of_a_song_and_every_song_of_an_artist() {
        super::super::test_data_dir();
        let mut library = Library::default();
        library.hide_track(
            HiddenKind::Track,
            &track("a", "Song (Official)", "Band"),
            &mut (),
        );
        assert!(library.is_track_hidden(&track("b", "Song - slowed + reverb", "Band")));
        assert!(library.is_track_hidden(&track("c", "song sped up", "band")));
        assert!(!library.is_track_hidden(&track("d", "Other", "Band")));
        library.unhide("a", &mut ());
        library.hide_track(HiddenKind::Artist, &track("a", "Song", "Band #2"), &mut ());
        assert!(library.is_track_hidden(&track("e", "Band x Friend - Tune", "Uploader")));
    }
}
