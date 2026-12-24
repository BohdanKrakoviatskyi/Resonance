//! Port of `ArtistPage.tsx` with `useArtist.ts`.

use std::{
    sync::{Arc, LazyLock},
    time::{Duration, Instant},
};

use gpui::{
    Animation, AnimationExt as _, AnyElement, AppContext as _, Context, Entity, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Task, Window, div,
    prelude::FluentBuilder as _, px, relative,
};
use parking_lot::Mutex;

use super::{
    about::about_text,
    artist_link::ArtistLink,
    badge::verified_badge,
    banner::ArtistBanner,
    latest_release::LatestReleaseCard,
    profile_modal::{ArtistProfileModal, ProfileSubject},
    skeleton::ArtistPageSkeleton,
};
use crate::{
    features::{
        collection::{AlbumCard, ReleaseCard, glass_action, hero_sized, release_menu_items},
        player::SongCard,
    },
    i18n::{t, t_with},
    innertube::{self, catalog},
    models::{ArtistDetails, Release, ReleaseType, Track, TrackArtist},
    player::Player,
    router::CollectionKind,
    runtime,
    state::{
        Library, Modal, Modals, SavedKind,
        modal_store::{LibraryItemDetail, RemoveLibraryDetail},
        share_store::{ShareKind, SharedItem, open_share},
    },
    theme::{ActiveTheme as _, font, text},
    ui::{
        Button, CoverImage, OverlayScrollbar, PlayIcon, ScrollableRow, StickyHeader,
        hero_subtitle_line,
    },
    util::{cover, ease::cubic_bezier, format},
};

const STALE: Duration = Duration::from_secs(10 * 60);
const SHOWN_TRACKS: usize = 5;
const ROW: f32 = 64.;
/// The name pill appears once the name has scrolled away.
const PILL_AFTER: f32 = 240.;

/// How many artist pages stay in memory.
const CACHED_ARTISTS: usize = 24;

type Cache = crate::util::blur::Lru<String, (Instant, Arc<ArtistDetails>)>;

static CACHE: LazyLock<Mutex<Cache>> = LazyLock::new(|| Mutex::new(Cache::new(CACHED_ARTISTS)));

fn year(release: &Release) -> u32 {
    release.year.unwrap_or(0)
}

/// The first release of the newest year; releases without a year are skipped.
fn newest(releases: &[Release]) -> Option<&Release> {
    releases.iter().fold(None, |best, release| {
        if year(release) > best.map_or(0, year) {
            Some(release)
        } else {
            best
        }
    })
}

/// An album wins a tie with a single of the same year.
fn latest_release(data: &ArtistDetails) -> Option<&Release> {
    let album = newest(&data.albums);
    match newest(&data.singles) {
        Some(single) if year(single) > album.map_or(0, year) => Some(single),
        _ => album,
    }
}

/// "3.7M monthly audience", else the subscriber count.
fn audience(data: &ArtistDetails) -> Option<SharedString> {
    if let Some(monthly) = &data.monthly_listeners {
        let number: String = monthly
            .chars()
            .take_while(|c| c.is_ascii_digit() || matches!(c, '.' | ','))
            .collect();
        let count = match monthly[number.len()..].chars().next() {
            _ if number.is_empty() => monthly.clone(),
            Some(unit @ ('K' | 'M' | 'B' | 'k' | 'm' | 'b')) => format!("{number}{unit}"),
            _ => number,
        };
        return Some(t_with("artist.monthly_audience", &[("count", &count)]));
    }
    let followers = data.followers.filter(|count| *count > 0)?;
    Some(
        format!(
            "{} {}",
            format::compact_count(followers),
            t("artist.followers")
        )
        .into(),
    )
}

/// The other artists of a song on `artist`'s page.
fn featured(track: &Track, id: &str, name: &str) -> Vec<TrackArtist> {
    let page = name.trim().to_lowercase();
    track
        .artists
        .iter()
        .filter(|artist| {
            !artist.name.trim().is_empty()
                && artist.id.as_deref() != Some(id)
                && artist.name.trim().to_lowercase() != page
        })
        .cloned()
        .collect()
}

pub struct ArtistPage {
    id: SharedString,
    data: Option<Arc<ArtistDetails>>,
    error: Option<innertube::Error>,
    load: Option<Task<()>>,
    scroll: ScrollHandle,
    show_all: bool,
    /// The data arrived after the skeleton: fade it in.
    faded: bool,
    profile: Entity<ArtistProfileModal>,
    _library: Subscription,
}

impl ArtistPage {
    pub fn new(id: SharedString, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let profile = cx.new(|cx| ArtistProfileModal::new(window, cx));
        let library = cx.observe(&Library::global(cx), |_, _, cx| cx.notify());
        let mut page = Self {
            id,
            data: None,
            error: None,
            load: None,
            scroll: ScrollHandle::new(),
            show_all: false,
            faded: false,
            profile,
            _library: library,
        };
        page.reload(cx);
        page
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        self.error = None;
        let cached = CACHE.lock().get(&self.id.to_string());
        if let Some((at, data)) = cached {
            self.data = Some(data);
            if at.elapsed() < STALE {
                return;
            }
        }
        let shown = self.data.is_some();
        let id = self.id.to_string();
        let request = runtime::io(async move { catalog::artist(&id).await });
        self.load = Some(cx.spawn(async move |this, cx| {
            let answer = match request.await {
                Ok(answer) => answer,
                Err(stopped) => Err(innertube::Error::Network(stopped.to_string())),
            };
            this.update(cx, |page, cx| {
                match answer {
                    Ok(data) => {
                        let data = Arc::new(data);
                        CACHE
                            .lock()
                            .insert(page.id.to_string(), (Instant::now(), data.clone()));
                        page.faded = !shown;
                        page.data = Some(data);
                    }
                    Err(error) => {
                        log::warn!("artist {}: {error}", page.id);
                        if page.data.is_none() {
                            page.error = Some(error);
                        }
                    }
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn cover_url(data: &ArtistDetails) -> Option<SharedString> {
        data.cover
            .as_ref()
            .filter(|cover| !cover.url.is_empty())
            .map(|cover| cover::sized(&cover.url, 1920).into())
    }

    /// The popular songs, with the artist's picture where a song has no cover.
    fn queue(data: &ArtistDetails) -> Vec<Track> {
        data.tracks
            .iter()
            .map(|track| {
                let mut track = track.clone();
                if track.cover.is_none() {
                    track.cover = data.cover.clone();
                }
                track
            })
            .collect()
    }

    fn play(&self, index: usize, cx: &mut Context<Self>) {
        let Some(data) = &self.data else {
            return;
        };
        let queue = Self::queue(data);
        let Some(track) = queue.get(index).cloned() else {
            return;
        };
        let (context, cover) = (data.name.clone().into(), Self::cover_url(data));
        Player::global(cx).update(cx, |player, cx| {
            player.play_track(track, queue, Some(context), cover, cx)
        });
    }

    fn play_all(&self, cx: &mut Context<Self>) {
        Player::global(cx).update(cx, |player, cx| player.clear_queue(cx));
        self.play(0, cx);
    }

    fn shuffle(&self, cx: &mut Context<Self>) {
        let Some(data) = &self.data else {
            return;
        };
        let queue = Self::queue(data);
        let (context, cover) = (data.name.clone().into(), Self::cover_url(data));
        Player::global(cx).update(cx, |player, cx| {
            player.clear_queue(cx);
            player.play_shuffled(queue, Some(context), cover, None, cx);
        });
    }

    fn toggle_saved(&self, cx: &mut Context<Self>) {
        let Some(data) = &self.data else {
            return;
        };
        let id = self.id.to_string();
        let title = data.name.clone();
        let cover_url = data
            .cover
            .as_ref()
            .map(|c| c.url.clone())
            .unwrap_or_default();
        let saved = Library::global(cx)
            .read(cx)
            .is_saved(SavedKind::Artist, &id);
        Modals::global(cx).update(cx, |modals, cx| {
            if saved {
                let detail = RemoveLibraryDetail {
                    id,
                    title,
                    cover_url,
                    kind: SavedKind::Artist,
                    subtitle: None,
                    is_owned: None,
                };
                modals.show(Modal::RemoveFromLibrary(detail), cx);
            } else {
                let detail = LibraryItemDetail {
                    id,
                    title,
                    cover_url,
                    kind: SavedKind::Artist,
                    subtitle: None,
                    total_tracks: None,
                };
                modals.open_add_to_library(detail, cx);
            }
        });
    }

    fn share(&self, cx: &mut Context<Self>) {
        let Some(data) = &self.data else {
            return;
        };
        let item = SharedItem {
            kind: ShareKind::Artist,
            item_id: self.id.to_string(),
            title: data.name.clone(),
            subtitle: None,
            artwork_url: data.cover.as_ref().map(|cover| cover.url.clone()),
        };
        open_share(item, cx);
    }

    fn open_profile(&mut self, cx: &mut Context<Self>) {
        let Some(data) = &self.data else {
            return;
        };
        let subject = ProfileSubject {
            name: data.name.clone().into(),
            verified: data.verified,
            image_url: Self::cover_url(data),
            bio: bio(data),
        };
        self.profile
            .update(cx, |profile, cx| profile.open(subject, cx));
    }

    fn banner(
        &mut self,
        data: &ArtistDetails,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let colors = cx.colors().clone();
        let title = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .min_w_0()
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .font_family(font::DISPLAY_TIGHT)
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(48.))
                    .line_height(relative(1.05))
                    .text_color(colors.text_primary)
                    .child(data.name.clone()),
            )
            .when(data.verified, |title| {
                title.child(div().flex_none().pt(px(6.)).child(verified_badge(32.)))
            });

        let (label, about) = (audience(data), bio(data));
        let subtitle = (label.is_some() || about.is_some()).then(|| {
            let page = cx.weak_entity();
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .children(label.map(|label| hero_subtitle_line(label, cx)))
                .children(about.map(|about| {
                    about_text(
                        &about,
                        move |_, _, cx| {
                            page.update(cx, |page, cx| page.open_profile(cx)).ok();
                        },
                        cx,
                    )
                }))
                .into_any_element()
        });

        let empty = data.tracks.is_empty();
        let saved = Library::global(cx)
            .read(cx)
            .is_saved(SavedKind::Artist, &self.id);
        let play = hero_sized(Button::new("artist-play"))
            .px(px(22.))
            .disabled(empty)
            .child(PlayIcon::new().size(px(16.)).color(colors.btn_primary_text))
            .child(t("artist.play"))
            .on_click(cx.listener(|page, _, _, cx| page.play_all(cx)));
        let shuffle = glass_action("artist-shuffle", "icons/lu/lu-shuffle.svg", 18., cx)
            .disabled(empty)
            .tooltip(t("common.shuffle"))
            .on_click(cx.listener(|page, _, _, cx| page.shuffle(cx)));
        let actions = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(play)
            .child(shuffle)
            .child(
                glass_action(
                    "artist-save",
                    if saved {
                        "icons/mingcute/folder-check-fill.svg"
                    } else {
                        "icons/mingcute/new-folder-line.svg"
                    },
                    18.,
                    cx,
                )
                .tooltip(t(if saved {
                    "artist.remove_from_library"
                } else {
                    "artist.save_to_library"
                }))
                .on_click(cx.listener(|page, _, _, cx| page.toggle_saved(cx))),
            )
            .child(
                glass_action(
                    "artist-share",
                    "icons/mingcute/share-forward-line.svg",
                    18.,
                    cx,
                )
                .tooltip(t("artist.share"))
                .on_click(cx.listener(|page, _, _, cx| page.share(cx))),
            )
            .into_any_element();

        let aside = latest_release(data).map(|release| {
            LatestReleaseCard::new(release.clone(), data.name.clone()).into_any_element()
        });
        ArtistBanner {
            image_url: Self::cover_url(data),
            title: title.into_any_element(),
            subtitle,
            actions,
            aside,
            scrolled: -f32::from(self.scroll.offset().y),
        }
        .render(window, cx)
    }

    fn song(&self, data: &ArtistDetails, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let mut track = data.tracks[index].clone();
        if track.cover.is_none() {
            track.cover = data.cover.clone();
        }
        let featured = featured(&track, &self.id, &data.name);
        let plays = track
            .plays
            .map(|plays| t_with("artist.plays", &[("count", &format::compact_count(plays))]));
        let mut card = SongCard::new(
            SharedString::from(format!("artist-track-{index}-{}", track.id)),
            track.clone(),
        );
        if track.duration_ms > 0 {
            card = card.duration(format::duration(track.duration_ms));
        }
        if !featured.is_empty() || plays.is_some() {
            let has_featured = !featured.is_empty();
            let line = div()
                .flex()
                .items_center()
                .min_w_0()
                .whitespace_nowrap()
                .when(has_featured, |line| {
                    line.child(
                        div()
                            .flex_none()
                            .child(format!("{} ", t("artist.featuring"))),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .text_color(cx.colors().text_secondary)
                            .child(ArtistLink::new(("featured", index), featured)),
                    )
                    .when(plays.is_some(), |line| {
                        line.child(div().flex_none().child(", "))
                    })
                })
                .children(plays.map(|plays| div().flex_none().child(plays)));
            card = card.subtitle(line);
        }
        let page = cx.weak_entity();
        let card = card.on_play(move |_, cx| {
            page.update(cx, |page, cx| page.play(index, cx)).ok();
        });
        div().flex_none().h(px(ROW)).child(card).into_any_element()
    }

    fn songs(&self, data: &ArtistDetails, cx: &mut Context<Self>) -> gpui::Div {
        let colors = cx.colors().clone();
        let toggle = (data.tracks.len() > SHOWN_TRACKS).then(|| {
            div()
                .id("artist-show-all")
                .cursor_pointer()
                .text_size(text::BODY)
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors.text_secondary)
                .hover(move |style| style.text_color(colors.text_primary))
                .child(t(if self.show_all {
                    "artist.show_less"
                } else {
                    "artist.show_all"
                }))
                .on_click(cx.listener(|page, _, _, cx| {
                    page.show_all = !page.show_all;
                    cx.notify();
                }))
        });
        let first: Vec<_> = (0..data.tracks.len().min(SHOWN_TRACKS))
            .map(|index| self.song(data, index, cx))
            .collect();
        let rest = (self.show_all && data.tracks.len() > SHOWN_TRACKS).then(|| {
            let rows: Vec<_> = (SHOWN_TRACKS..data.tracks.len())
                .map(|index| self.song(data, index, cx))
                .collect();
            let height = rows.len() as f32 * ROW;
            div()
                .flex()
                .flex_col()
                .overflow_hidden()
                .children(rows)
                .with_animation(
                    "artist-more-tracks",
                    Animation::new(Duration::from_millis(280))
                        .with_easing(cubic_bezier(0.25, 1., 0.5, 1.)),
                    move |rows, delta| rows.h(px(height * delta)).opacity(delta),
                )
        });
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .mb(px(16.))
                    .child(section_title(t("artist.popular_songs"), cx))
                    .children(toggle),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .mt(px(-14.))
                    .mx(px(-8.))
                    .children(first)
                    .children(rest)
                    .when(data.tracks.is_empty(), |list| {
                        list.child(
                            div()
                                .px(px(8.))
                                .py(px(14.))
                                .text_color(colors.text_secondary)
                                .child(t("artist.no_popular_songs")),
                        )
                    }),
            )
    }

    fn albums(&self, data: &ArtistDetails, cx: &mut Context<Self>) -> gpui::Div {
        let artist = data.name.as_str();
        let cards = data.albums.iter().map(|album| {
            let (id, title): (SharedString, SharedString) =
                (album.id.clone().into(), album.title.clone().into());
            let cover: SharedString = card_cover(album);
            let menu = release_menu_items(
                CollectionKind::Album,
                &id,
                &title,
                artist,
                &cover,
                album.track_count,
            );
            let mut card = AlbumCard::new(CollectionKind::Album, id, title, cover)
                .explicit(album.explicit)
                .menu_items(menu);
            if let Some(year) = album.year {
                card = card.year(year.to_string());
            }
            if let Some(count) = album.track_count {
                card = card.track_count(count);
            }
            div().flex_none().w(px(180.)).child(card)
        });
        shelf(t("artist.albums"), "artist-albums", cards.collect(), cx)
    }

    fn singles(&self, data: &ArtistDetails, cx: &mut Context<Self>) -> gpui::Div {
        let cards = data.singles.iter().map(|single| {
            let release_type = if single.release_type == ReleaseType::Ep {
                ReleaseType::Ep
            } else {
                ReleaseType::Single
            };
            let mut card = ReleaseCard::new(
                single.id.clone(),
                single.title.clone(),
                card_cover(single),
                release_type,
            )
            .explicit(single.explicit);
            if let Some(year) = single.year {
                card = card.year(year.to_string());
            }
            div().flex_none().w(px(180.)).child(card)
        });
        shelf(t("artist.singles"), "artist-singles", cards.collect(), cx)
    }

    fn content(
        &mut self,
        data: &ArtistDetails,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let banner = self.banner(data, window, cx);
        let songs = self.songs(data, cx);
        let albums = (!data.albums.is_empty()).then(|| self.albums(data, cx));
        let singles = (!data.singles.is_empty()).then(|| self.singles(data, cx));
        let scrolled = -f32::from(self.scroll.offset().y) > PILL_AFTER;
        let mut header = StickyHeader::new("artist-header")
            .show_back(false)
            .scrolled(scrolled)
            .title(data.name.clone());
        if let Some(url) = data.cover.as_ref().map(|cover| cover.url.clone()) {
            header = header.thumbnail(
                div().size(px(24.)).child(
                    CoverImage::new(cover::sized(&url, 96))
                        .size(px(24.))
                        .radius(px(12.)),
                ),
            );
        }
        div()
            .size_full()
            .relative()
            .child(
                div()
                    .id("artist-scroll")
                    .size_full()
                    .flex()
                    .flex_col()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .child(div().flex_none().child(banner))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_none()
                            .min_w_0()
                            .px(px(24.))
                            .pt(px(28.))
                            .gap(px(40.))
                            .child(songs)
                            .children(albums)
                            .children(singles),
                    ),
            )
            .child(OverlayScrollbar::new("artist-scrollbar", &self.scroll))
            .child(header)
    }

    fn failure(&self, error: &innertube::Error, cx: &mut Context<Self>) -> gpui::Div {
        let missing = *error == innertube::Error::NotFound;
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(12.))
            .px(px(24.))
            .text_color(cx.colors().text_secondary)
            .child(t(if missing {
                "artist.artist_not_found"
            } else {
                error.message_key()
            }))
            .when(!missing, |view| {
                view.child(
                    Button::new("artist-retry")
                        .secondary()
                        .sm()
                        .label(t("connectivity.retry"))
                        .on_click(cx.listener(|page, _, _, cx| page.reload(cx))),
                )
            })
    }
}

impl Render for ArtistPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = match (self.data.clone(), self.error.clone()) {
            (Some(data), _) => {
                let content = self.content(&data, window, cx);
                if self.faded {
                    content
                        .with_animation(
                            "artist-fade",
                            Animation::new(Duration::from_millis(200))
                                .with_easing(gpui::ease_out_quint()),
                            |content, delta| content.opacity(delta),
                        )
                        .into_any_element()
                } else {
                    content.into_any_element()
                }
            }
            (None, Some(error)) => self.failure(&error, cx).into_any_element(),
            (None, None) => ArtistPageSkeleton.into_any_element(),
        };
        div()
            .size_full()
            .relative()
            .child(body)
            .child(self.profile.clone())
    }
}

fn bio(data: &ArtistDetails) -> Option<SharedString> {
    let bio = data.bio.as_deref()?.trim();
    (!bio.is_empty()).then(|| bio.to_owned().into())
}

fn card_cover(release: &Release) -> SharedString {
    release
        .cover
        .as_ref()
        .map(|cover| cover.url.clone().into())
        .unwrap_or_default()
}

fn section_title(title: SharedString, cx: &gpui::App) -> gpui::Div {
    div()
        .font_family(font::DISPLAY)
        .text_size(px(22.))
        .font_weight(FontWeight::MEDIUM)
        .line_height(relative(1.5))
        .text_color(cx.colors().text_primary)
        .child(title)
}

fn shelf(
    title: SharedString,
    id: &'static str,
    cards: Vec<gpui::Div>,
    cx: &gpui::App,
) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .min_w_0()
        .child(section_title(title, cx).mb(px(16.)))
        .child(
            ScrollableRow::new(id)
                .w_full()
                .gap(px(16.))
                .pb(px(24.))
                .children(cards),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(id: &str, year: Option<u32>) -> Release {
        Release {
            id: id.into(),
            year,
            ..Release::default()
        }
    }

    #[test]
    fn picks_the_latest_release() {
        let mut data = ArtistDetails {
            albums: vec![release("none", None), release("a", Some(2020))],
            singles: vec![release("s", Some(2020))],
            ..ArtistDetails::default()
        };
        assert_eq!(latest_release(&data).map(|r| r.id.as_str()), Some("a"));
        data.singles.push(release("new", Some(2021)));
        assert_eq!(latest_release(&data).map(|r| r.id.as_str()), Some("new"));
    }
}

#[cfg(test)]
mod snapshots;
