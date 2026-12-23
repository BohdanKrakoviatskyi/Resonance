//! The printed part of the sleeve: the cover from edge to edge, the name, the artists and the
//! track's menu.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, AnyElement, App, Context, FontWeight, IntoElement, MouseButton,
    Pixels, Point, Render, SharedString, Subscription, Task, Window, div, prelude::*, px, size,
};

use super::super::{
    crossfade_cover::CrossfadeCover,
    song_menu::{MenuExtras, song_menu_items_with},
};
use crate::{
    features::artist::ArtistLink,
    i18n::t,
    models::Track,
    player::Player,
    state::{Modal, Modals, lyrics_library},
    theme::{self, ActiveTheme, layout, radius},
    ui::{DropdownMenu, ExplicitBadge, MenuItem, house_cover},
    util::ease,
};

fn open_fullscreen(cx: &mut App) {
    Player::global(cx).update(cx, |player, cx| player.set_fullscreen(true, cx));
}

/// Cover, title and artists of the playing track.
pub(super) struct InfoPane {
    track: Option<Track>,
    /// The track that just left, for its way out, and how many swaps happened.
    left: Option<Track>,
    swaps: usize,
    pub(super) menu: Option<Point<Pixels>>,
    lyrics: bool,
    lyrics_task: Option<Task<()>>,
    _player: Subscription,
}

fn current(cx: &App) -> Option<Track> {
    Player::global(cx).read(cx).current_track().cloned()
}

/// The size of a name: as large as it can be and still end within three lines.
fn name_size(name: &str, width: Pixels) -> Pixels {
    let letters = name.chars().count() as f32;
    let longest = name.split_whitespace().map(|w| w.chars().count()).max();
    let longest = longest.unwrap_or(0).max(1) as f32;
    // an average letter of the display cut is a little over half as wide as it is tall
    let word = f32::from(width) / (longest * 0.6);
    let largest = (f32::from(width) / 7.8).clamp(40., 64.);
    let whole = if letters <= 26. {
        largest
    } else if letters <= 46. {
        32.
    } else {
        26.
    };
    px(whole.min(word).max(22.).round())
}

impl InfoPane {
    pub(super) fn new(cx: &mut Context<Self>) -> Self {
        let player = Player::global(cx);
        let _player = cx.observe(&player, |this, _, cx| this.refresh(cx));
        Self {
            track: current(cx),
            left: None,
            swaps: 0,
            menu: None,
            lyrics: false,
            lyrics_task: None,
            _player,
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let track = current(cx);
        if track == self.track {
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

    /// The name over the artists. `live` is the one that reacts; the leaving one is only drawn.
    fn text(&self, track: Option<&Track>, live: bool, width: Pixels, cx: &App) -> AnyElement {
        let colors = cx.colors();
        let title: SharedString = match track {
            Some(track) => track.title.clone().into(),
            None => t("player.nothing_playing"),
        };
        let explicit = track.is_some_and(|t| t.explicit);
        let second = match track {
            None => div().child(t("player.choose_track")).into_any_element(),
            Some(track) if track.is_local() || !live => div()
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
        let size = name_size(&title, width);
        div()
            .flex()
            .flex_col()
            .w_full()
            .min_w_0()
            .child(
                div()
                    .id(if live { "mini-title" } else { "mini-title-out" })
                    .w_full()
                    .font_family(theme::font::DISPLAY)
                    .font_weight(FontWeight::EXTRA_BOLD)
                    .text_size(size)
                    .line_height(size)
                    .pb(size * 0.14)
                    .line_clamp(3)
                    .text_ellipsis()
                    .text_color(colors.text_primary)
                    .when(live && track.is_some(), |name| {
                        name.cursor_pointer()
                            .on_click(|_, _, cx| open_fullscreen(cx))
                    })
                    .child(title),
            )
            .child(
                div()
                    .flex()
                    .min_w_0()
                    .items_center()
                    .mt(px(9.))
                    .text_size(px(17.))
                    .line_height(px(22.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(colors.text_secondary)
                    .when(explicit, |line| {
                        line.child(
                            div()
                                .flex_none()
                                .mr(px(6.))
                                .child(ExplicitBadge::new().md()),
                        )
                    })
                    .child(second),
            )
            .into_any_element()
    }
}

impl Render for InfoPane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let side = layout::sleeve(window.viewport_size());
        let width = side - 2. * super::EDGE;
        let cover = match &self.track {
            None => house_cover(size(side, side), cx).into_any_element(),
            Some(track) => div()
                .id("mini-cover")
                .flex_none()
                .size(side)
                .cursor_pointer()
                .on_click(|_, _, cx| open_fullscreen(cx))
                .child(CrossfadeCover::new(
                    "mini-cover-image",
                    track.cover_url().to_owned(),
                    side,
                    radius::CONTROL,
                ))
                .into_any_element(),
        };

        let enter = Animation::new(Duration::from_millis(240)).with_easing(ease::out_quint_ui());
        let incoming = div().flex().flex_col().min_w_0().relative();
        let incoming = incoming.child(self.text(self.track.as_ref(), true, width, cx));
        let swaps = self.swaps;
        let texts = div().relative().flex().flex_col().min_w_0();
        let texts = if swaps == 0 {
            texts.child(incoming)
        } else {
            let leaving = self.text(self.left.as_ref(), false, width, cx);
            texts
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .child(leaving)
                        .with_animation(("mini-text-out", swaps), enter.clone(), |text, t| {
                            text.opacity((1. - 2. * t).max(0.))
                        }),
                )
                .child(
                    incoming
                        .with_animation(("mini-text-in", swaps), enter, |text, t| text.opacity(t)),
                )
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
            .flex_col()
            .w_full()
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, event: &gpui::MouseDownEvent, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                    this.open_menu(event.position, cx);
                }),
            )
            .child(cover)
            .child(div().px(super::EDGE).pt(px(20.)).child(texts))
            .children(menu)
    }
}

#[cfg(test)]
mod tests {
    use gpui::px;

    use super::name_size;

    #[test]
    fn long_names_are_set_smaller() {
        let size = |name| name_size(name, px(312.));
        assert_eq!(size("Огни на шкале"), px(40.));
        assert!(size("Электрификация всего") < px(40.));
        assert_eq!(
            size("Песня с очень длинным названием, концертная запись"),
            px(26.)
        );
    }
}
