//! Port of `PlayerUiElements.tsx` and the fullscreen cover, track info, timeline, transport and
//! volume parts.

use std::time::{Duration, Instant};

use gpui::{
    AnimationExt as _, AnyElement, Context, FontWeight, Hsla, InteractiveElement as _, IntoElement,
    ParentElement as _, ScrollEvent, SharedString, StatefulInteractiveElement as _, Styled as _,
    Window, canvas, div, prelude::FluentBuilder as _, px, svg,
};

use super::{
    FullscreenPlayer,
    controls::{Bar, Glyph, bar, glyph},
};
use crate::{
    features::artist::ArtistLink,
    i18n::t,
    models::Track,
    player::{Player, PlayerStatus, Repeat},
    theme::{self, ActiveTheme as _, black, radius, white},
    ui::{CoverImage, ScrollableText, Spinner, paint_glass},
    util::{cover, ease::cubic_bezier, format},
};

const BASE_WIDTH: f32 = 340.;
const CONTROLS_HEIGHT: f32 = 292.;
const MAX_SCALE: f32 = 1.6;
/// Height of the controls beside the cover in the horizontal layout.
const INFO_HEIGHT: f32 = 223.;
const FILL_EASE: Duration = Duration::from_millis(600);
const HEART_POP: Duration = Duration::from_millis(320);

/// `fullscreenColumnScale`.
fn column_scale(width: f32, height: f32) -> f32 {
    let by_width = width * 0.32 / BASE_WIDTH;
    let by_height = (height - 80. - CONTROLS_HEIGHT) / BASE_WIDTH;
    by_width.min(by_height).min(MAX_SCALE).max(1.)
}

/// Width of the column (vertical) or of the controls beside the cover (horizontal).
fn column_width(width: f32, height: f32, horizontal: bool) -> f32 {
    let scale = column_scale(width, height);
    if scale > 1. {
        return (BASE_WIDTH * scale).round();
    }
    let natural = if horizontal {
        360f32.min(width * 0.34).min(height - 200.)
    } else {
        BASE_WIDTH.min(width * 0.32).min(height - 372.)
    };
    natural.max(240.)
}

/// The perceptual slider position of a linear gain, and back (`volume.ts`).
fn volume_level(gain: f32) -> f32 {
    gain.clamp(0., 1.).sqrt()
}

pub(super) fn volume_gain(level: f32) -> f32 {
    level.clamp(0., 1.).powi(2)
}

fn button(id: &'static str, side: f32, opacity: f32) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(side))
        .cursor_pointer()
        .opacity(opacity)
        .hover(|s| s.opacity(1.))
}

/// A key of the transport: raised metal of the black front, or lit by a lamp.
fn key(id: &'static str, width: f32, lamp: Option<Hsla>) -> gpui::Stateful<gpui::Div> {
    let (face, hover) = match lamp {
        Some(color) => (color.into(), color.opacity(0.9).into()),
        None => (theme::key_face(true), theme::key_face_hover(true)),
    };
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .w(px(width))
        .h(px(44.))
        .rounded(radius::CONTROL)
        .bg(face)
        .shadow(theme::key_shadow(true))
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .active(|s| s.pt(px(1.)))
}

fn icon(path: &'static str, side: f32) -> impl IntoElement {
    svg()
        .path(path)
        .flex_none()
        .size(px(side))
        .text_color(white(1.))
}

impl FullscreenPlayer {
    pub(super) fn column(
        &mut self,
        horizontal: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(track) = Player::global(cx).read(cx).current_track().cloned() else {
            return div().into_any_element();
        };
        let viewport = window.viewport_size();
        let width = column_width(
            f32::from(viewport.width),
            f32::from(viewport.height),
            horizontal,
        );
        let cover_side = if horizontal { INFO_HEIGHT } else { width };
        let controls = div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(width))
            .child(
                div()
                    .when(!horizontal, |this| this.mt(px(24.)))
                    .child(self.track_info(&track, cx)),
            )
            .child(div().mt(px(22.)).child(self.timeline(window, cx)))
            .child(div().mt(px(20.)).child(self.transport(cx)))
            .child(
                div()
                    .mt(px(22.))
                    .flex()
                    .justify_center()
                    .child(self.volume(width * 0.6, cx)),
            );
        let art = self.cover(&track, cover_side);
        if horizontal {
            div()
                .flex()
                .items_center()
                .gap(px(56.))
                .child(art)
                .child(controls)
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_col()
                .w(px(width))
                .child(art)
                .child(controls)
                .into_any_element()
        }
    }

    fn cover(&self, track: &Track, side: f32) -> impl IntoElement + use<> {
        let url = track.cover_url();
        let empty = || {
            div()
                .flex()
                .items_center()
                .justify_center()
                .size_full()
                .rounded(radius::ITEM)
                .bg(white(0.05))
                .child(
                    svg()
                        .path("icons/solar/music-note.svg")
                        .size(px(64.))
                        .text_color(white(0.4)),
                )
        };
        div()
            .flex_none()
            .size(px(side))
            .rounded(radius::ITEM)
            .bg(black(0.2))
            .map(|this| {
                if url.is_empty() {
                    this.child(empty())
                } else {
                    this.child(
                        CoverImage::new(cover::sized(url, (side * 2.) as u32))
                            .size(px(side))
                            .radius(radius::ITEM)
                            .placeholder(black(0.2))
                            .pulse()
                            .fallback(move |_, _| empty().into_any_element()),
                    )
                }
            })
    }

    fn track_info(&mut self, track: &Track, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let player = cx.entity().downgrade();
        let explicit = track.explicit.then(|| {
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(18.))
                .rounded(crate::theme::radius::CONTROL)
                .bg(white(0.7))
                .child(
                    div()
                        .text_size(px(12.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(black(0.8))
                        .child("E"),
                )
        });
        let text = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(px(4.))
            .child(
                ScrollableText::new(
                    SharedString::from(format!("fullscreen-title-{}", track.id)),
                    track.title.clone(),
                )
                .no_fade()
                .font_family(theme::font::DISPLAY)
                .text_size(px(36.))
                .line_height(px(38.))
                .font_weight(FontWeight::BOLD)
                .text_color(white(1.)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .min_w_0()
                    .h(px(19.))
                    .gap(px(6.))
                    .text_size(theme::text::LABEL)
                    .line_height(px(19.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(white(0.7))
                    .children(explicit)
                    .child(div().min_w_0().truncate().child(
                        ArtistLink::new("fullscreen-artists", track.artists.clone()).on_navigate(
                            move |_, cx| {
                                player
                                    .update(cx, |_, cx| {
                                        Player::global(cx)
                                            .update(cx, |p, cx| p.set_fullscreen(false, cx))
                                    })
                                    .ok();
                            },
                        ),
                    )),
            );
        let like = (!track.is_local()).then(|| {
            let liked = crate::state::is_liked(&track.id, cx);
            let path = if liked {
                "icons/mingcute/heart-fill.svg"
            } else {
                "icons/mingcute/heart-line.svg"
            };
            let popping = self
                .liked_at
                .is_some_and(|at: Instant| at.elapsed() < HEART_POP);
            let heart = svg().path(path).size(px(20.)).text_color(white(1.));
            let heart = if liked && popping {
                heart
                    .with_animation("heart-pop", gpui::Animation::new(HEART_POP), |heart, t| {
                        // 0.6, 1.18, 1
                        let scale = if t < 0.5 {
                            0.6 + 1.16 * t
                        } else {
                            1.18 - 0.36 * (t - 0.5)
                        };
                        heart.size(px(20. * scale))
                    })
                    .into_any_element()
            } else {
                heart.into_any_element()
            };
            let track = track.clone();
            div()
                .id("fullscreen-like")
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(40.))
                .rounded(crate::theme::radius::ITEM)
                .bg(white(0.06))
                .hover(|s| s.bg(white(0.12)))
                .cursor_pointer()
                .tooltip(crate::ui::tooltip(t(if liked {
                    "common.unlike"
                } else {
                    "common.like"
                })))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.liked_at = Some(Instant::now());
                    crate::features::player::controls::press_like(track.clone(), cx);
                    cx.notify();
                }))
                .child(heart)
        });
        div()
            .flex()
            .items_center()
            .gap(px(12.))
            .w_full()
            .child(text)
            .children(like)
    }

    fn timeline(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let player = Player::global(cx).read(cx);
        let duration = player.state().duration_ms;
        let position = player.position_now().min(duration);
        let playing = player.state().status == PlayerStatus::Playing;
        let scrub = self
            .scrub
            .map(|ratio| (ratio as f64 * duration as f64) as u64);
        // the fill follows whole seconds, each step eased in
        let whole = position / 1000 * 1000;
        let target = if duration > 0 {
            scrub.unwrap_or(whole) as f32 / duration as f32
        } else {
            0.
        };
        let now = Instant::now();
        let shown = self.fill.value(now);
        if self.fill.to != target {
            let from = if scrub.is_some() { target } else { shown };
            self.fill = super::Ease {
                from,
                to: target,
                started: now,
                duration: FILL_EASE,
                curve: cubic_bezier(0.22, 1., 0.36, 1.).into(),
            };
        }
        let value = self.fill.value(now);
        if value != self.fill.to {
            window.request_animation_frame();
        }
        let label = |ms: u64| -> SharedString {
            if ms == 0 {
                "0:00".into()
            } else {
                format::duration(ms).into()
            }
        };
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .relative()
                    .h(px(44.))
                    .px(px(12.))
                    .child(
                        canvas(
                            |_, _, _| (),
                            |bounds, (), window, _| paint_glass(bounds, radius::CONTROL, window),
                        )
                        .absolute()
                        .inset_0(),
                    )
                    .child(div().relative().size_full().child(bar(
                        Bar::Seek,
                        value,
                        self.scrub.is_some(),
                        playing,
                        duration,
                        cx.entity().downgrade(),
                    ))),
            )
            .child(
                div()
                    .flex()
                    .justify_between()
                    .text_size(theme::text::CAPTION)
                    .line_height(px(16.))
                    .font_weight(FontWeight::MEDIUM)
                    .font_features(gpui::FontFeatures(std::sync::Arc::new(vec![(
                        "tnum".into(),
                        1,
                    )])))
                    .text_color(white(0.7))
                    .child(label(scrub.unwrap_or(position)))
                    .child(label(duration)),
            )
    }

    fn transport(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let lamp = cx.theme().dark_scope();
        let ink = lamp.btn_primary_text;
        let state = Player::global(cx).read(cx).state();
        let (status, shuffle, repeat) = (state.status, state.shuffle, state.repeat);
        let playing = status == PlayerStatus::Playing;
        let loading = status == PlayerStatus::Loading;
        let play = if loading {
            Spinner::new()
                .size(px(24.))
                .thickness(px(2.))
                .color(ink)
                .track(gpui::transparent_black())
                .into_any_element()
        } else {
            div()
                .when(!playing, |this| this.pl(px(2.)))
                .child(glyph(
                    if playing { Glyph::Pause } else { Glyph::Play },
                    22.,
                    ink,
                ))
                .into_any_element()
        };
        div()
            .flex()
            .w_full()
            .items_center()
            .justify_center()
            .gap(px(6.))
            .child(
                button("fullscreen-shuffle", 40., if shuffle { 1. } else { 0.6 })
                    .tooltip(crate::ui::tooltip(t(if shuffle {
                        "player.shuffle_on"
                    } else {
                        "player.shuffle_off"
                    })))
                    .on_click(cx.listener(move |_, _, _, cx| {
                        Player::global(cx).update(cx, |p, cx| p.set_shuffle(!shuffle, cx));
                    }))
                    .child(icon("icons/solar/shuffle.svg", 22.)),
            )
            .child(
                key("fullscreen-previous", 56., None)
                    .on_click(|_, _, cx| Player::global(cx).update(cx, |p, cx| p.previous(cx)))
                    .child(glyph(Glyph::SkipPrevious, 22., white(1.))),
            )
            .child(
                key("fullscreen-play", 88., Some(lamp.btn_primary_bg))
                    .on_click(|_, _, cx| {
                        Player::global(cx).update(cx, |p, cx| p.toggle_play_pause(cx))
                    })
                    .child(play),
            )
            .child(
                key("fullscreen-next", 56., None)
                    .on_click(|_, _, cx| Player::global(cx).update(cx, |p, cx| p.next(cx)))
                    .child(glyph(Glyph::SkipNext, 22., white(1.))),
            )
            .child(
                button(
                    "fullscreen-repeat",
                    40.,
                    if repeat == Repeat::Off { 0.6 } else { 1. },
                )
                .on_click(|_, _, cx| Player::global(cx).update(cx, |p, cx| p.cycle_repeat(cx)))
                .child(icon(
                    if repeat == Repeat::One {
                        "icons/solar/repeat-one.svg"
                    } else {
                        "icons/solar/repeat.svg"
                    },
                    22.,
                )),
            )
    }

    fn volume(&mut self, width: f32, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let level = self
            .volume_drag
            .unwrap_or_else(|| volume_level(Player::global(cx).read(cx).state().volume));
        let percent = (level * 100.).round();
        let speaker = if percent == 0. {
            Glyph::VolumeMute
        } else if percent < 40. {
            Glyph::VolumeLow
        } else {
            Glyph::VolumeHigh
        };
        div()
            .id("fullscreen-volume")
            .flex()
            .items_center()
            .gap(px(10.))
            .w(px(width))
            .h(px(24.))
            .on_scroll(cx.listener(|_, event: &ScrollEvent, _, cx| {
                let delta = f32::from(event.delta.pixel_delta(px(40.)).y);
                if delta != 0. {
                    let step = if delta > 0. { 0.04 } else { -0.04 };
                    Player::global(cx).update(cx, |p, cx| {
                        let level = volume_level(p.state().volume) + step;
                        p.set_volume(volume_gain(level), cx);
                    });
                }
                cx.stop_propagation();
            }))
            .child(
                button("fullscreen-mute", 24., 0.8)
                    .tooltip(crate::ui::tooltip(t(if level == 0. {
                        "player.unmute"
                    } else {
                        "player.mute"
                    })))
                    .on_click(cx.listener(|_, _, _, cx| {
                        Player::global(cx).update(cx, |p, cx| p.toggle_mute(cx));
                    }))
                    .child(glyph(speaker, 22., white(1.))),
            )
            .child(div().flex_1().h_full().child(bar(
                Bar::Volume,
                level,
                self.volume_drag.is_some(),
                false,
                0,
                cx.entity().downgrade(),
            )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_column_grows_with_large_windows_only() {
        assert_eq!(column_width(1200., 780., false), 384.0f32.round());
        assert_eq!(column_width(1000., 620., false), 248.);
        assert_eq!(column_width(1200., 780., true), 384.);
        assert_eq!(column_scale(4000., 4000.), 1.6);
        assert_eq!(volume_gain(volume_level(0.25)), 0.25);
    }
}
