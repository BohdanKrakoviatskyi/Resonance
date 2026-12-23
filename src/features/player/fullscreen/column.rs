//! The parts of the fullscreen player: the cover with the controls under it, and the name.

use gpui::{
    AnyElement, App, Context, FontWeight, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, Pixels, SharedString, Size, StatefulInteractiveElement as _, Styled as _,
    div, prelude::FluentBuilder as _, px,
};

use super::FullscreenPlayer;
use crate::{
    features::{
        artist::ArtistLink,
        player::{
            controls::{
                ButtonLook, PlayPauseButton, like_button, next_button, previous_button,
                repeat_button, shuffle_button,
            },
            crossfade_cover::CrossfadeCover,
            volume_picker::{VolumeControl, VolumeLook},
        },
    },
    models::Track,
    player::Player,
    theme::{self, ActiveTheme as _, radius},
    ui::ExplicitBadge,
};

/// What the seek bar and the buttons take under the cover.
const CONTROLS: f32 = 146.;

/// The cover stands whole at the window's left edge, as large as the controls allow.
pub(super) fn cover_side(window: Size<Pixels>) -> Pixels {
    let width = window.width * 0.56;
    width
        .min(window.height - px(CONTROLS))
        .max(px(320.))
        .round()
}

/// The size of the name beside the cover.
fn name_size(name: &str, width: Pixels, alone: bool) -> Pixels {
    let letters = name.chars().count().max(1) as f32;
    let longest = name
        .split_whitespace()
        .map(|word| word.chars().count())
        .max();
    let word = f32::from(width) / (longest.unwrap_or(1).max(1) as f32 * 0.6);
    let largest: f32 = if alone { 112. } else { 60. };
    // without lyrics the name has the height for five lines, with them for two
    let lines = if alone { 5. } else { 2. };
    let area = f32::from(width) * lines / (letters * 0.62);
    px(largest.min(word).min(area).max(28.).round())
}

fn close(cx: &mut App) {
    Player::global(cx).update(cx, |player, cx| player.set_fullscreen(false, cx));
}

impl FullscreenPlayer {
    /// The cover, the seek bar along its lower edge and the buttons.
    pub(super) fn sleeve(
        &self,
        track: &Track,
        side: Pixels,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let look = ButtonLook::transport(cx);
        let small = ButtonLook::fullscreen(cx);
        let like =
            (!track.is_local()).then(|| like_button("fullscreen-like", track, px(24.), small, cx));
        let volume = VolumeLook::fullscreen(cx);
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(side)
            .h_full()
            .child(
                div()
                    .id("fullscreen-cover")
                    .flex_none()
                    .size(side)
                    .cursor_pointer()
                    .on_click(|_, _, cx| close(cx))
                    .child(CrossfadeCover::new(
                        "fullscreen-cover-image",
                        track.cover_url().to_owned(),
                        side,
                        radius::CONTROL,
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .justify_center()
                    .px(px(28.))
                    .child(self.timeline.clone())
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .mt(px(2.))
                            .ml(px(-10.))
                            .mr(px(-8.))
                            .child(previous_button("fullscreen-previous", px(26.), look))
                            .child(
                                PlayPauseButton::fullscreen("fullscreen-play", cx)
                                    .size(px(64.), px(28.)),
                            )
                            .child(next_button("fullscreen-next", px(26.), look))
                            .child(
                                div()
                                    .ml_auto()
                                    .w(px(150.))
                                    .child(VolumeControl::new("fullscreen-volume", volume)),
                            )
                            .child(div().w(px(8.)))
                            .child(shuffle_button("fullscreen-shuffle", px(20.), small, cx))
                            .child(repeat_button("fullscreen-repeat", px(20.), small, true, cx))
                            .children(like),
                    ),
            )
    }

    /// The name and the artists. `alone` when there are no lyrics under them.
    pub(super) fn name(&self, track: &Track, width: Pixels, alone: bool, cx: &App) -> AnyElement {
        let colors = cx.colors();
        let title: SharedString = track.title.clone().into();
        let size = name_size(&title, width, alone);
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(width)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .font_family(theme::font::DISPLAY)
                    .font_weight(FontWeight::EXTRA_BOLD)
                    .text_size(size)
                    .line_height(size * 0.94)
                    .pb(size * 0.16)
                    .line_clamp(if alone { 6 } else { 3 })
                    .text_ellipsis()
                    .text_color(colors.text_primary)
                    .child(title),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .min_w_0()
                    .mt(px(if alone { 20. } else { 10. }))
                    .text_size(px(if alone { 24. } else { 19. }))
                    .line_height(px(if alone { 30. } else { 24. }))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(colors.text_secondary)
                    .when(track.explicit, |line| {
                        line.child(
                            div()
                                .flex_none()
                                .mr(px(8.))
                                .child(ExplicitBadge::new().md()),
                        )
                    })
                    .child(
                        div().min_w_0().truncate().child(
                            ArtistLink::new("fullscreen-artists", track.artists.clone())
                                .on_navigate(|_, cx| close(cx)),
                        ),
                    ),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use gpui::size;

    use super::*;

    #[test]
    fn the_cover_leaves_room_for_the_controls() {
        assert_eq!(cover_side(size(px(1200.), px(780.))), px(634.));
        assert_eq!(cover_side(size(px(1920.), px(1080.))), px(934.));
        assert_eq!(cover_side(size(px(1100.), px(705.))), px(559.));
    }

    #[test]
    fn a_name_alone_is_set_larger() {
        let width = px(480.);
        assert!(name_size("Огни на шкале", width, true) > name_size("Огни на шкале", width, false));
        assert_eq!(name_size(&"Ы".repeat(200), width, false), px(28.));
    }
}
