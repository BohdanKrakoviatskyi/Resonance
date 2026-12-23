//! The filters, a result as a row, and what of it the search history keeps.

use gpui::SharedString;

use crate::{
    i18n::t,
    innertube::{self, catalog},
    models::{Cover, SearchResult, SearchType, Track, TrackArtist},
    soundcloud,
    state::{
        MusicService,
        search_history_store::{SearchHistoryItem, SearchHistoryKind},
    },
    util::format,
};

/// The chips above the results.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Filter {
    All,
    Tracks,
    Artists,
    Albums,
    Playlists,
    /// The original app's accounts; without its server nobody is found.
    Users,
}

impl Filter {
    /// The filters a service can answer.
    pub fn of(service: MusicService) -> &'static [Self] {
        match service {
            MusicService::Youtube => &[
                Self::All,
                Self::Tracks,
                Self::Artists,
                Self::Albums,
                Self::Playlists,
                Self::Users,
            ],
            MusicService::SoundCloud => {
                &[Self::Tracks, Self::Albums, Self::Playlists, Self::Users]
            }
        }
    }

    /// The first one.
    pub fn default_of(service: MusicService) -> Self {
        match service {
            MusicService::Youtube => Self::All,
            MusicService::SoundCloud => Self::Tracks,
        }
    }

    pub fn label(self) -> SharedString {
        t(match self {
            Self::All => "common.all",
            Self::Tracks => "common.songs",
            Self::Artists => "common.artists",
            Self::Albums => "common.albums",
            Self::Playlists => "common.playlists",
            Self::Users => "common.users",
        })
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::All => "icons/mingcute/grid-fill.svg",
            Self::Tracks => "icons/mingcute/music2-fill.svg",
            Self::Artists => "icons/mingcute/user2-fill.svg",
            Self::Albums => "icons/mingcute/album-fill.svg",
            Self::Playlists => "icons/mingcute/playlist-fill.svg",
            Self::Users => "icons/mingcute/group2-fill.svg",
        }
    }

    /// `None` for what no service knows.
    fn kind(self) -> Option<SearchType> {
        Some(match self {
            Self::All => SearchType::All,
            Self::Tracks => SearchType::Track,
            Self::Artists => SearchType::Artist,
            Self::Albums => SearchType::Album,
            Self::Playlists => SearchType::Playlist,
            Self::Users => return None,
        })
    }

    pub fn source(self, service: MusicService) -> Option<Source> {
        self.kind().map(|kind| Source { service, kind })
    }
}

/// Who is asked for the results of a filter, and for what.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Source {
    service: MusicService,
    kind: SearchType,
}

impl Source {
    pub async fn search(self, query: &str) -> innertube::Result<Vec<SearchResult>> {
        if self.service == MusicService::Youtube {
            return catalog::search(query, self.kind).await;
        }
        match self.kind {
            SearchType::Album | SearchType::Playlist => {
                soundcloud::search_playlists(query, self.kind == SearchType::Album).await
            }
            _ => {
                let tracks = soundcloud::search(query).await?;
                Ok(tracks.into_iter().map(SearchResult::Track).collect())
            }
        }
    }

    pub async fn suggestions(self, query: &str) -> innertube::Result<Vec<String>> {
        match self.service {
            MusicService::Youtube => catalog::suggestions(query).await,
            MusicService::SoundCloud => soundcloud::suggestions(query).await,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HitKind {
    Track,
    Artist,
    Album,
    Playlist,
    Profile,
}

/// One result or remembered item. `track` carries id, title, artists and cover for every kind.
#[derive(Clone, Debug)]
pub(super) struct Hit {
    pub kind: HitKind,
    pub track: Track,
}

fn credit(name: &str) -> Vec<TrackArtist> {
    if name.is_empty() {
        return Vec::new();
    }
    vec![TrackArtist {
        id: None,
        name: name.to_owned(),
    }]
}

fn entry(id: String, title: String, artists: Vec<TrackArtist>, cover: Option<Cover>) -> Track {
    Track {
        id,
        title,
        artists,
        cover,
        ..Track::default()
    }
}

impl Hit {
    pub fn new(result: SearchResult) -> Self {
        let (kind, track) = match result {
            SearchResult::Track(track) => (HitKind::Track, track),
            SearchResult::Artist { id, name, cover } => {
                (HitKind::Artist, entry(id, name, Vec::new(), cover))
            }
            SearchResult::Album {
                id,
                title,
                artists,
                cover,
                ..
            } => (HitKind::Album, entry(id, title, artists, cover)),
            SearchResult::Playlist {
                id,
                title,
                author,
                cover,
            } => (
                HitKind::Playlist,
                entry(
                    id,
                    title,
                    credit(author.as_deref().unwrap_or_default()),
                    cover,
                ),
            ),
        };
        Self { kind, track }
    }

    pub fn duration(&self) -> Option<String> {
        (self.track.duration_ms > 0).then(|| format::duration(self.track.duration_ms))
    }

    /// What the history keeps of an opened hit.
    pub fn history_item(&self) -> SearchHistoryItem {
        let track = &self.track;
        let artists = track.artists_line();
        let or = |key: &str| {
            if artists.is_empty() {
                t(key).to_string()
            } else {
                artists.clone()
            }
        };
        let (kind, subtitle) = match self.kind {
            HitKind::Track => (SearchHistoryKind::Track, artists.clone()),
            HitKind::Artist => (SearchHistoryKind::Artist, t("common.artists").to_string()),
            HitKind::Album => (SearchHistoryKind::Album, or("common.albums")),
            HitKind::Playlist => (SearchHistoryKind::Playlist, or("common.playlists")),
            HitKind::Profile => (SearchHistoryKind::Profile, t("common.users").to_string()),
        };
        let is_track = self.kind == HitKind::Track;
        SearchHistoryItem {
            id: track.id.clone(),
            kind,
            title: track.title.clone(),
            subtitle: Some(subtitle),
            cover_url: Some(track.cover_url().to_owned()).filter(|url| !url.is_empty()),
            explicit: track.explicit,
            duration: if is_track { self.duration() } else { None },
            duration_ms: Some(track.duration_ms).filter(|ms| is_track && *ms > 0),
            item_data: serde_json::to_value(track).ok(),
            timestamp: 0,
        }
    }

    /// A remembered item as a hit again; `None` for a text query.
    pub fn remembered(item: &SearchHistoryItem) -> Option<Self> {
        let kind = match item.kind {
            SearchHistoryKind::Query => return None,
            SearchHistoryKind::Track => HitKind::Track,
            SearchHistoryKind::Artist => HitKind::Artist,
            SearchHistoryKind::Album => HitKind::Album,
            SearchHistoryKind::Playlist => HitKind::Playlist,
            SearchHistoryKind::Profile => HitKind::Profile,
        };
        let track = item
            .item_data
            .clone()
            .and_then(|data| serde_json::from_value::<Track>(data).ok())
            .filter(|track| track.id == item.id)
            .unwrap_or_else(|| {
                let subtitle = item.subtitle.as_deref().unwrap_or_default();
                Track {
                    duration_ms: item.duration_ms.unwrap_or_default(),
                    explicit: item.explicit,
                    ..entry(
                        item.id.clone(),
                        item.title.clone(),
                        credit(subtitle),
                        item.cover_url.clone().map(|url| Cover {
                            url,
                            ..Cover::default()
                        }),
                    )
                }
            });
        Some(Self { kind, track })
    }
}

/// The history entry of a typed query.
pub(super) fn query_item(query: &str) -> Option<SearchHistoryItem> {
    let query = query.trim();
    (!query.is_empty()).then(|| SearchHistoryItem {
        id: format!("query:{}", query.to_lowercase()),
        kind: SearchHistoryKind::Query,
        title: query.to_owned(),
        ..SearchHistoryItem::default()
    })
}
