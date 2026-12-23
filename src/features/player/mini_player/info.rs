//! The left third of the bottom player: cover, title, artists, like and the track's menu.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, AnyElement, App, Context, FontWeight, IntoElement, MouseButton,
    Pixels, Point, Render, SharedString, Subscription, Task, Window, div, prelude::*, px,
};

use super::{
    super::{
        controls::{ButtonLook, ControlButton, like_button},
        crossfade_cover::CrossfadeCover,
        song_menu::{MenuExtras, song_menu_items_with},
    },
    avatar::ArtistAvatar,
};
use crate::{
    features::artist::ArtistLink,
    i18n::t,
    models::Track,
    player::Player,
    state::{Library, Modal, Modals, lyrics_library},
    theme::ActiveTheme,
    ui::{DropdownMenu, ExplicitBadge, MenuItem, ScrollableText},
    util::ease,
};

fn open_fullscreen(cx: &mut App) {
    Player::global(cx).update(cx, |player, cx| player.set_fullscreen(true, cx));
}

/// Cover, title and artists of the playing track.
pub(super) struct InfoPane {
    track: Option<Track>,
    liked: bool,
    /// The track that just left, for its way out, and how many swaps happened.
    left: Option<Track>,
    swaps: usize,
    pub(super) menu: Option<Point<Pixels>>,
    lyrics: bool,
    lyrics_task: Option<Task<()>>,
    /// The background behind the pane.
    pub(super) surface: gpui::Hsla,
    _subscriptions: [Subscription; 3],
}

fn current(cx: &App) -> (Option<Track>, bool) {
    let track = Player::global(cx).read(cx).current_track().cloned();
    let liked = track
        .as_ref()
        .is_some_and(|t| crate::state::is_liked(&t.id, cx));
    (track, liked)
}

impl InfoPane {
    pub(super) fn new(cx: &mut Context<Self>) -> Self {
        let player = Player::global(cx);
        let library = Library::global(cx);
        let _subscriptions = [
            cx.observe(&player, |this, _, cx| this.refresh(cx)),
            cx.observe(&library, |this, _, cx| this.refresh(cx)),
            cx.observe(&crate::state::AccountLikes::global(cx), |this, _, cx| {
                this.refresh(cx)
            }),
        ];
        let (track, liked) = current(cx);
        Self {
            track,
            liked,
            left: None,
            swaps: 0,
            menu: None,
            lyrics: false,
            lyrics_task: None,
            surface: cx.colors().bg_primary,
            _subscriptions,
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let (track, liked) = current(cx);
        if track == self.track && liked == self.liked {
            return;
        }
        let id = |track: &Option<Track>| track.as_ref().map(|t| t.id.clone());
        if id(&track) != id(&self.track) {
            self.left = std::mem::replace(&mut self.track, track);
            self.swaps += 1;
            self.menu = None;
        } else {
            self.track = track;
        }
        self.liked = liked;
        cx.notify();
    }

    /// Opens the track's menu at `at`.
    pub(super) fn open_menu(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(id) = self.track.as_ref().map(|t| t.id.clone()) else {
            return;
        };
        self.menu = Some(at);
        self.lyrics = false;
        self.lyrics_task = Some(cx.spawn(async move |this, cx| {
            let stored = cx
                .background_spawn(async move { lyrics_library::read(&id).is_some() })
                .await;
            this.update(cx, |this, cx| {
                this.lyrics = stored;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    /// The track's menu without like (the heart is beside it), with "Stats for nerds".
    fn menu_items(&self, track: &Track, cx: &mut App) -> Vec<MenuItem> {
        let extras = MenuExtras {
            lyrics_stored: self.lyrics,
            ..MenuExtras::default()
        };
        let mut items: Vec<MenuItem> = song_menu_items_with(track, None, extras, cx)
            .into_iter()
            .filter(|item| !matches!(item.id.as_ref(), "like-track" | "unlike-track"))
            .collect();
        items.push(
            MenuItem::new("stats-for-nerds", t("player.stats_for_nerds"))
                .icon("icons/lu/lu-activity.svg")
                .icon_size(px(15.))
                .on_click(|_, cx| {
                    Modals::global(cx).update(cx, |m, cx| m.show(Modal::Stats, cx));
                }),
        );
        items
    }

    /// Title over artists. `live` is the one that reacts; the leaving one is only drawn.
    fn text(&self, track: Option<&Track>, live: bool, cx: &App) -> AnyElement {
        let colors = cx.colors();
        let title: SharedString = match track {
            Some(track) => track.title.clone().into(),
            None => t("player.nothing_playing"),
        };
        let explicit = track.is_some_and(|t| t.explicit);
        let local = track.is_some_and(Track::is_local);
        let second = match track {
            None => div()
                .min_w_0()
                .truncate()
                .child(t("player.choose_track"))
                .into_any_element(),
            Some(track) if local || !live => div()
                .min_w_0()
                .truncate()
                .child(track.artists_line())
                .into_any_element(),
            Some(track) => div()
                .flex()
                .min_w_0()
                .child(ArtistLink::new("mini-artists", track.artists.clone()))
                .into_any_element(),
        };
        let title = if live {
            div()
                .id("mini-title")
                .flex()
                .min_w_0()
                .cursor_pointer()
                .on_click(|_, _, cx| open_fullscreen(cx))
                .child(ScrollableText::new("mini-title-text", title).fade_color(self.surface))
                .into_any_element()
        } else {
            div().min_w_0().truncate().child(title).into_any_element()
        };
        div()
            .flex()
            .flex_col()
            .min_w_0()
            .child(
                div()
                    .flex()
                    .min_w_0()
                    .text_size(px(16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .line_height(px(19.))
                    .text_color(colors.text_primary)
                    .child(title),
            )
            .child(
                div()
                    .flex()
                    .min_w_0()
                    .items_center()
                    .mt(px(3.))
                    .text_size(px(14.))
                    .line_height(px(17.))
                    .font_weight(FontWeight::NORMAL)
                    .text_color(colors.text_tertiary)
                    .when(explicit, |line| {
                        line.child(
                            div()
                                .flex_none()
                                .mt(px(-2.))
                                .mr(px(5.))
                                .child(ExplicitBadge::new().md()),
                        )
                    })
                    .children(track.filter(|_| !local).map(|track| {
                        div().flex_none().mt(px(-2.)).child(ArtistAvatar::new(
                            &track.artists,
                            px(15.),
                            self.surface,
                        ))
                    }))
                    .child(second),
            )
            .into_any_element()
    }
}

impl Render for InfoPane {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let cover_url: SharedString = self
            .track
            .as_ref()
            .map_or("", Track::cover_url)
            .to_owned()
            .into();
        let cover = div()
            .id("mini-cover")
            .flex_none()
            .size(px(48.))
            .cursor_pointer()
            .on_click(|_, _, cx| open_fullscreen(cx))
            .child(CrossfadeCover::new(
                "mini-cover-image",
                cover_url,
                px(48.),
                crate::theme::radius::CONTROL,
            ));

        let enter = Animation::new(Duration::from_millis(200)).with_easing(ease::out_quint_ui());
        let incoming = div().flex().flex_col().min_w_0().relative();
        let incoming = incoming.child(self.text(self.track.as_ref(), true, cx));
        let swaps = self.swaps;
        let texts = div().relative().flex().flex_col().min_w_0();
        let texts = if swaps == 0 {
            texts.child(incoming)
        } else {
            // the old one leaves upwards while the new one comes in from below
            let leaving = self.text(self.left.as_ref(), false, cx);
            texts
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .child(leaving)
                        .with_animation(("mini-text-out", swaps), enter.clone(), |text, t| {
                            text.opacity(1. - t).top(px(-4. * t))
                        }),
                )
                .child(
                    incoming.with_animation(("mini-text-in", swaps), enter, |text, t| {
                        text.opacity(t).top(px(4. * (1. - t)))
                    }),
                )
        };

        let look = ButtonLook::mini(cx);
        let like = match &self.track {
            Some(track) if track.is_local() => None,
            Some(track) => Some(like_button("mini-like", track, px(20.), look, cx)),
            None => Some(ControlButton::new(
                "mini-like",
                "icons/mingcute/heart-line.svg",
                px(20.),
                look,
            )),
        };

        let menu = self.menu.zip(self.track.clone()).map(|(at, track)| {
            let items = self.menu_items(&track, cx);
            let this = cx.weak_entity();
            div().absolute().child(
                DropdownMenu::new("mini-track-menu")
                    .items(items)
                    .open(true)
                    .position(Some(at))
                    .on_open_change(move |open, _, cx| {
                        if !open {
                            this.update(cx, |this, cx| {
                                this.menu = None;
                                cx.notify();
                            })
                            .ok();
                        }
                    }),
            )
        });

        div()
            .id("mini-info")
            .flex()
            .size_full()
            .items_center()
            .gap(px(12.))
            .pl(px(9.))
            .pr(px(12.))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, event: &gpui::MouseDownEvent, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                    this.open_menu(event.position, cx);
                }),
            )
            .child(cover)
            .child(texts)
            .children(like)
            .children(menu)
    }
}
