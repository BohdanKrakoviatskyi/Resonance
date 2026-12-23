//! Port of `FullscreenPlayer.tsx` and the way `AppFrame.tsx` mounts it: it slides over the window
//! while `PlayerState::fullscreen` is set. The window itself does not change. The cover stands
//! whole on the left with the controls under it, the name and the lyrics are on the right.

mod column;

use std::{
    rc::Rc,
    time::{Duration, Instant},
};

use gpui::{
    Animation, AnimationExt as _, AnyElement, App, AppContext as _, Context, Entity, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
    prelude::FluentBuilder as _, px, svg,
};

use super::timeline::Timeline;
use crate::{
    features::lyrics::{LyricsNotchControls, LyricsState, LyricsView, Phase},
    i18n::t,
    player::Player,
    state::Library,
    theme::{self, ActiveTheme as _, layout},
    ui::{Spinner, sync_layer, use_layer},
    util::ease::cubic_bezier,
};

const SLIDE: Duration = Duration::from_millis(280);
/// The edges of the text beside the cover.
const EDGE: f32 = 44.;

/// The fullscreen player. Renders nothing while it is closed.
pub struct FullscreenPlayer {
    open: bool,
    toggled: Instant,
    timeline: Entity<Timeline>,
    lyrics: Entity<LyricsView>,
    notch: Entity<LyricsNotchControls>,
    /// Lyrics are absent for good: the name takes their place.
    alone: bool,
    _subscriptions: Vec<Subscription>,
}

impl FullscreenPlayer {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let player = Player::global(cx);
        let lyrics_state = LyricsState::global(cx);
        let notch = cx.new(|cx| LyricsNotchControls::new(window, cx));
        let subscriptions = vec![
            cx.observe(&player, |this: &mut Self, _, cx| this.sync(cx)),
            cx.observe(&lyrics_state, |_, _, cx| cx.notify()),
            cx.observe(&Library::global(cx), |_, _, cx| cx.notify()),
            cx.observe(&crate::state::AccountLikes::global(cx), |_, _, cx| cx.notify()),
            cx.observe(&crate::state::YoutubeLibrary::global(cx), |_, _, cx| cx.notify()),
            cx.observe(&notch, |_, _, cx| cx.notify()),
        ];
        let mut this = Self {
            open: false,
            toggled: Instant::now() - SLIDE,
            timeline: cx.new(Timeline::new),
            lyrics: cx.new(|cx| LyricsView::new(window, cx)),
            notch,
            alone: false,
            _subscriptions: subscriptions,
        };
        this.sync(cx);
        if this.open {
            this.toggled = Instant::now() - SLIDE;
        }
        this
    }

    fn sync(&mut self, cx: &mut Context<Self>) {
        let player = Player::global(cx);
        let state = player.read(cx).state();
        let (open, empty) = (state.fullscreen, state.current_track().is_none());
        if open && empty {
            player.update(cx, |player, cx| player.set_fullscreen(false, cx));
            return;
        }
        if open != self.open {
            self.open = open;
            self.toggled = Instant::now();
        }
        cx.notify();
    }

    /// The line over the name: back to the pages, and what there is to do with the lyrics.
    fn top_line(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let phase = LyricsState::global(cx).read(cx).phase().clone();
        let colors = cx.colors().clone();
        let (ink, hover) = (colors.text_primary, colors.fill);
        let status = |text: gpui::SharedString| {
            div()
                .id("lyrics-status")
                .px(px(8.))
                .py(px(4.))
                .whitespace_nowrap()
                .text_size(theme::text::BODY)
                .line_height(px(20.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors.text_tertiary)
                .child(text)
        };
        let back = div()
            .id("fullscreen-close")
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(36.))
            .ml(px(-8.))
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .tooltip(crate::ui::tooltip(t("player.close_fullscreen")))
            .on_click(|_, _, cx| close(cx))
            .child(
                svg()
                    .path("icons/mingcute/down-line.svg")
                    .size(px(20.))
                    .text_color(ink),
            );
        let controls = phase != Phase::Idle
            && phase != Phase::Loading
            && LyricsNotchControls::has_controls(cx);
        let state: Option<AnyElement> = match phase {
            Phase::Idle | Phase::Ready(_) => None,
            Phase::Loading => Some(
                Spinner::new()
                    .size(px(16.))
                    .thickness(px(1.5))
                    .color(ink)
                    .into_any_element(),
            ),
            Phase::Instrumental => Some(
                status(
                    t("player.instrumental")
                        .trim_start_matches('♪')
                        .trim_start()
                        .to_owned()
                        .into(),
                )
                .into_any_element(),
            ),
            Phase::Missing => Some(status(t("player.no_lyrics")).into_any_element()),
            Phase::Failed(_) => Some(
                status(t("player.failed_load_lyrics"))
                    .cursor_pointer()
                    .hover(move |s| s.text_color(ink))
                    .on_click(|_, _, cx| {
                        LyricsState::global(cx).update(cx, |state, cx| state.reload(cx))
                    })
                    .into_any_element(),
            ),
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .h(layout::HEADER)
            .gap(px(8.))
            .child(back)
            .children(state)
            .when(controls, |line| line.child(self.notch.clone()))
    }
}

fn close(cx: &mut App) {
    Player::global(cx).update(cx, |player, cx| player.set_fullscreen(false, cx));
}

impl Render for FullscreenPlayer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let layer = use_layer("fullscreen-player-layer".into(), window, cx);
        let escape: Option<Rc<dyn Fn(&mut Window, &mut App)>> = self
            .open
            .then(|| Rc::new(|_: &mut Window, cx: &mut App| close(cx)) as _);
        sync_layer(&layer, escape, cx);

        let passed = (self.toggled.elapsed().as_secs_f32() / SLIDE.as_secs_f32()).min(1.);
        let track = Player::global(cx).read(cx).current_track().cloned();
        let Some(track) = track.filter(|_| self.open || passed < 1.) else {
            return div().into_any_element();
        };
        if passed < 1. {
            window.request_animation_frame();
        }
        let eased = cubic_bezier(0.22, 1., 0.36, 1.)(passed);
        let hidden = if self.open { 1. - eased } else { eased };
        let viewport = window.viewport_size();

        let phase = LyricsState::global(cx).read(cx).phase().clone();
        match phase {
            Phase::Loading | Phase::Idle => {}
            Phase::Ready(_) => self.alone = false,
            _ => self.alone = true,
        }
        let alone = self.alone;
        let side = column::cover_side(viewport);
        let width = viewport.width - side - px(2. * EDGE);
        let sleeve = self.sleeve(&track, side, cx);
        let name = self.name(&track, width, alone, cx);
        let lyrics = matches!(phase, Phase::Ready(_)).then(|| {
            let track = LyricsState::global(cx)
                .read(cx)
                .track()
                .map(|track| track.id.clone())
                .unwrap_or_default();
            div().size_full().child(self.lyrics.clone()).with_animation(
                gpui::SharedString::from(format!("lyrics-{track}")),
                Animation::new(Duration::from_millis(220)).with_easing(gpui::ease_in_out),
                |this, t| this.opacity(t),
            )
        });
        let top = self.top_line(cx);
        let colors = cx.colors();

        div()
            .id("fullscreen-player")
            .occlude()
            .absolute()
            .left_0()
            .top(viewport.height * hidden)
            .size_full()
            .overflow_hidden()
            .bg(colors.bg_canvas)
            .text_color(colors.text_primary)
            .flex()
            .child(sleeve)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .px(px(EDGE))
                    .child(top)
                    .map(|text| match alone {
                        // the name stands on the line the cover ends at
                        true => text.child(
                            div()
                                .h(side - layout::HEADER)
                                .flex()
                                .items_end()
                                .child(name),
                        ),
                        false => text.child(div().pt(px(12.)).child(name)).child(
                            div()
                                .flex_1()
                                .min_h_0()
                                .mt(px(16.))
                                .ml(px(-4.))
                                .overflow_hidden()
                                .children(lyrics),
                        ),
                    }),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests;
