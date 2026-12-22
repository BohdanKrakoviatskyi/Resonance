//! What the library grid lists (`LibraryPage.tsx`, `useExternalItems.ts`, `useYoutubeLibraryItems.ts`).

use std::path::Path;

use gpui::SharedString;

use super::super::plural::count_text;
use crate::{
    i18n::t,
    innertube::catalog,
    models::Release,
    soundcloud::account::is_soundcloud_id,
    state::{Library, SavedItem, SavedKind, sidebar_prefs_store::pinned_first},
};

/// The tabs of the page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Tab {
    #[default]
    All,
    Playlists,
    Albums,
    Artists,
}

impl Tab {
    pub const ALL: [Tab; 4] = [Tab::All, Tab::Playlists, Tab::Albums, Tab::Artists];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn label(self) -> SharedString {
        t(match self {
            Tab::All => "library.tab_all",
            Tab::Playlists => "library.tab_playlists",
            Tab::Albums => "library.tab_albums",
            Tab::Artists => "library.tab_artists",
        })
    }

    pub fn search_placeholder(self) -> SharedString {
        t(match self {
            Tab::All => "library.search_all",
            Tab::Playlists => "library.search_playlists",
            Tab::Albums => "library.search_albums",
            Tab::Artists => "library.search_artists",
        })
    }

    pub fn shows_playlists(self) -> bool {
        matches!(self, Tab::All | Tab::Playlists)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Playlist,
    Album,
    Artist,
}

/// Where an item comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Origin {
    /// A playlist of this library.
    Own,
    Saved,
    /// A playlist of the signed-in YouTube account.
    Youtube,
    /// A playlist of the signed-in SoundCloud account.
    SoundCloud,
}

impl Origin {
    /// Whether the item belongs to an account and only shows here.
    pub fn is_account(self) -> bool {
        matches!(self, Self::Youtube | Self::SoundCloud)
    }
}

#[derive(Clone, Debug)]
pub(super) struct Item {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub cover_url: String,
    /// The collage of a playlist without its own cover.
    pub cover_urls: Vec<String>,
    pub kind: Kind,
    pub origin: Origin,
    pub track_count: Option<u32>,
    /// RFC 3339; empty for account playlists, which keep their order at the end.
    pub added_at: String,
}

pub(crate) fn file_url(path: &Path) -> String {
    format!("file://{}", path.display())
}

fn saved_item(item: &SavedItem) -> Item {
    let kind = match item.kind {
        SavedKind::Album => Kind::Album,
        SavedKind::Artist => Kind::Artist,
        SavedKind::Playlist => Kind::Playlist,
    };
    let tracks = item
        .track_count
        .filter(|n| *n > 0)
        .map(|n| count_text("common.tracks", n as usize).to_string());
    let author = item.subtitle.clone().filter(|s| !s.is_empty());
    let subtitle = match kind {
        Kind::Artist => t("share.kind_artist").to_string(),
        Kind::Playlist => author
            .or(tracks)
            .unwrap_or_else(|| t("collection.playlist").to_string()),
        Kind::Album => [author, tracks]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" \u{2022} "),
    };
    Item {
        id: item.id.clone(),
        title: if item.title.is_empty() {
            item.id.clone()
        } else {
            item.title.clone()
        },
        subtitle,
        cover_url: item.cover_url.clone(),
        cover_urls: Vec::new(),
        kind,
        origin: Origin::Saved,
        track_count: item.track_count,
        added_at: item.added_at.clone(),
    }
}

fn account_item(release: &Release) -> Item {
    let soundcloud = is_soundcloud_id(&release.id);
    let artists = release
        .artists
        .iter()
        .map(|a| a.name.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    Item {
        id: release.id.clone(),
        title: release.title.clone(),
        subtitle: if artists.is_empty() {
            if soundcloud {
                "SoundCloud"
            } else {
                "YouTube Music"
            }
            .to_string()
        } else {
            artists
        },
        cover_url: release
            .cover
            .as_ref()
            .map(|c| c.url.clone())
            .unwrap_or_default(),
        cover_urls: Vec::new(),
        kind: if catalog::is_album_playlist_id(&release.id) {
            Kind::Album
        } else {
            Kind::Playlist
        },
        origin: if soundcloud {
            Origin::SoundCloud
        } else {
            Origin::Youtube
        },
        track_count: release.track_count,
        added_at: String::new(),
    }
}

/// Every item of a tab matching `query` (trimmed, lowercase), newest first, pinned ones leading.
pub(super) fn collect(
    library: &Library,
    account: &[Release],
    tab: Tab,
    query: &str,
    pinned: &[String],
) -> Vec<Item> {
    let mut items = Vec::new();
    let account_playlists = account.iter().map(account_item).collect::<Vec<_>>();
    if tab.shows_playlists() {
        items.extend(library.playlists().iter().map(|playlist| {
            let own = playlist.cover_path.as_deref().map(file_url);
            let cover_urls: Vec<String> = match &own {
                Some(url) => vec![url.clone()],
                None => playlist.cover_urls().into_iter().map(Into::into).collect(),
            };
            Item {
                id: playlist.id.clone(),
                title: playlist.title.clone(),
                subtitle: count_text("common.tracks", playlist.tracks.len()).to_string(),
                cover_url: cover_urls.first().cloned().unwrap_or_default(),
                cover_urls,
                kind: Kind::Playlist,
                origin: Origin::Own,
                track_count: None,
                added_at: if playlist.updated_at.is_empty() {
                    playlist.created_at.clone()
                } else {
                    playlist.updated_at.clone()
                },
            }
        }));
        items.extend(library.saved(SavedKind::Playlist).iter().map(saved_item));
        items.extend(
            account_playlists
                .iter()
                .filter(|i| i.kind == Kind::Playlist)
                .cloned(),
        );
    }
    if matches!(tab, Tab::All | Tab::Albums) {
        items.extend(library.saved(SavedKind::Album).iter().map(saved_item));
        items.extend(
            account_playlists
                .iter()
                .filter(|i| i.kind == Kind::Album)
                .cloned(),
        );
    }
    if matches!(tab, Tab::All | Tab::Artists) {
        items.extend(library.saved(SavedKind::Artist).iter().map(saved_item));
    }
    if !query.is_empty() {
        items.retain(|item| {
            format!("{} {}", item.title, item.subtitle)
                .to_lowercase()
                .contains(query)
        });
    }
    items.sort_by(|a, b| b.added_at.cmp(&a.added_at));
    pinned_first(items, pinned, |item| &item.id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_and_pins_account_playlists() {
        let library = Library::default();
        let release = |id: &str, title: &str| Release {
            id: id.into(),
            title: title.into(),
            ..Default::default()
        };
        let youtube = [release("PL1", "Blue mix"), release("PL2", "Red")];
        let ids = |tab, query: &str, pinned: &[String]| {
            collect(&library, &youtube, tab, query, pinned)
                .into_iter()
                .map(|item| item.id)
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(Tab::Playlists, "", &[]), ["PL1", "PL2"]);
        assert_eq!(ids(Tab::All, "red", &[]), ["PL2"]);
        assert_eq!(ids(Tab::All, "", &["PL2".to_string()])[0], "PL2");
        assert!(ids(Tab::Artists, "", &[]).is_empty());
    }
}
