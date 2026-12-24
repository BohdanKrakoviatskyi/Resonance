//! Catalog and view models: `packages/ytmusic/src/types.ts` and `src/shared/types/track.ts`.

use serde::{Deserialize, Serialize};

/// Artwork; sizes are `None` when YouTube does not say.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Cover {
    pub url: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

/// A credited artist; `id` is `None` when YouTube links no artist page for it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TrackArtist {
    pub id: Option<String>,
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AudioVariant {
    MusicVideo,
    PremiumOnly,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AlbumRef {
    pub id: String,
    pub title: String,
}

/// One track. `id` is a YouTube video id, `sc:<number>` for SoundCloud, or `local:<hash>` for a
/// file on disk.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Track {
    pub id: String,
    /// Set inside a user playlist: which entry this is.
    pub playlist_item_id: Option<String>,
    /// Set inside a YouTube Music playlist: which entry this is.
    pub set_video_id: Option<String>,
    pub title: String,
    pub artists: Vec<TrackArtist>,
    /// 0 when unknown.
    pub duration_ms: u64,
    pub album: Option<AlbumRef>,
    pub cover: Option<Cover>,
    pub explicit: bool,
    pub audio_variant: Option<AudioVariant>,
    /// Listed on its album but not playable yet.
    pub unavailable: bool,
    /// Why `unavailable`: offered to Premium only; otherwise not out yet.
    pub premium_only: bool,
    /// Play count as YouTube Music shows it, rounded by YouTube.
    pub plays: Option<u64>,
    pub release_date: Option<String>,
    /// The public page, where the id alone does not lead to it (SoundCloud).
    pub permalink: Option<String>,
    /// RFC 3339, set by the library.
    pub added_at: Option<String>,
}

impl Track {
    /// "A, B, C"
    pub fn artists_line(&self) -> String {
        let mut out = String::new();
        for artist in &self.artists {
            if artist.name.is_empty() {
                continue;
            }
            if !out.is_empty() {
                out.push_str(", ");
            }
            out.push_str(&artist.name);
        }
        out
    }

    pub fn cover_url(&self) -> &str {
        self.cover.as_ref().map_or("", |cover| cover.url.as_str())
    }

    pub fn artist_id(&self) -> Option<&str> {
        self.artists.iter().find_map(|artist| artist.id.as_deref())
    }

    pub fn is_local(&self) -> bool {
        self.id.starts_with("local:")
    }

    pub fn is_soundcloud(&self) -> bool {
        self.id.starts_with(crate::soundcloud::ID_PREFIX)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SearchType {
    #[default]
    All,
    Track,
    Artist,
    Album,
    Playlist,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum SearchResult {
    Track(Track),
    Artist {
        id: String,
        name: String,
        cover: Option<Cover>,
    },
    Album {
        id: String,
        title: String,
        artists: Vec<TrackArtist>,
        year: Option<u32>,
        cover: Option<Cover>,
    },
    Playlist {
        id: String,
        title: String,
        author: Option<String>,
        cover: Option<Cover>,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReleaseType {
    #[default]
    Album,
    Single,
    Ep,
}

/// An album, single or EP on an artist page or shelf.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Release {
    pub id: String,
    pub title: String,
    pub artists: Vec<TrackArtist>,
    pub year: Option<u32>,
    pub cover: Option<Cover>,
    pub explicit: bool,
    pub track_count: Option<u32>,
    pub release_type: ReleaseType,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ArtistDetails {
    pub id: String,
    pub name: String,
    pub cover: Option<Cover>,
    /// As YouTube Music shows it, e.g. "1.2M monthly audience".
    pub monthly_listeners: Option<String>,
    pub followers: Option<u64>,
    pub bio: Option<String>,
    pub verified: bool,
    pub tracks: Vec<Track>,
    pub albums: Vec<Release>,
    pub singles: Vec<Release>,
}

/// An album or a catalog playlist page.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CollectionDetails {
    pub id: String,
    pub title: String,
    pub artists: Vec<TrackArtist>,
    /// Playlists only.
    pub author: Option<String>,
    pub description: Option<String>,
    pub year: Option<u32>,
    pub cover: Option<Cover>,
    pub track_count: Option<u32>,
    pub release_type: ReleaseType,
    pub tracks: Vec<Track>,
    /// More tracks wait behind this token (`innertube::catalog::more_tracks`).
    pub continuation: Option<String>,
}

/// One titled row of `FEmusic_home` or `FEmusic_charts`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Shelf {
    pub title: String,
    pub items: Vec<SearchResult>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LyricWord {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LyricLine {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
    /// Empty when only the line is timed. A word keeps the space that follows it.
    pub words: Vec<LyricWord>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Lyrics {
    pub lines: Vec<LyricLine>,
    pub synced: bool,
    /// Who has the text, e.g. "Source: Musixmatch" or "LRCLIB"
    pub source: Option<String>,
}

impl Lyrics {
    /// Whether single words are timed, not only lines.
    pub fn has_words(&self) -> bool {
        self.synced && self.lines.iter().any(|line| !line.words.is_empty())
    }

    /// Plain, timed by lines, timed by words.
    pub fn quality(&self) -> u8 {
        u8::from(self.synced) + u8::from(self.has_words())
    }

    /// Every time multiplied by `scale`, for a slowed or sped-up copy.
    pub fn scaled(mut self, scale: f64) -> Self {
        if (scale - 1.).abs() < 0.005 {
            return self;
        }
        let stretch = |ms: &mut u64| *ms = (*ms as f64 * scale).round() as u64;
        for line in &mut self.lines {
            stretch(&mut line.start_ms);
            stretch(&mut line.end_ms);
            for word in &mut line.words {
                stretch(&mut word.start_ms);
                stretch(&mut word.end_ms);
            }
        }
        self
    }
}
