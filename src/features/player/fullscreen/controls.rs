//! Inline player glyphs and the draggable bar of the fullscreen timeline and volume.

use gpui::{
    Bounds, CursorStyle, DispatchPhase, HitboxBehavior, Hsla, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, SharedString, Styled as _,
    TransformationMatrix, WeakEntity, Window, canvas, fill, point, px, size,
};

use super::FullscreenPlayer;
use crate::{
    theme::{black, radius, white},
    ui::{TimeScale, paint_time_scale},
};

/// A glyph of the player that the icon set does not carry in this weight.
#[derive(Clone, Copy)]
pub(super) enum Glyph {
    Play,
    Pause,
    SkipNext,
    SkipPrevious,
    VolumeMute,
    VolumeLow,
    VolumeHigh,
}

const PLAY: &str = "M21.4086 9.35258C23.5305 10.5065 23.5305 13.4935 21.4086 14.6474L8.59662 21.6145C6.53435 22.736 4 21.2763 4 18.9671L4 5.0329C4 2.72368 6.53435 1.26402 8.59661 2.38548L21.4086 9.35258Z";
const PAUSE: &str = "M2 6C2 4.11438 2 3.17157 2.58579 2.58579C3.17157 2 4.11438 2 6 2C7.88562 2 8.82843 2 9.41421 2.58579C10 3.17157 10 4.11438 10 6V18C10 19.8856 10 20.8284 9.41421 21.4142C8.82843 22 7.88562 22 6 22C4.11438 22 3.17157 22 2.58579 21.4142C2 20.8284 2 19.8856 2 18V6ZM14 6C14 4.11438 14 3.17157 14.5858 2.58579C15.1716 2 16.1144 2 18 2C19.8856 2 20.8284 2 21.4142 2.58579C22 3.17157 22 4.11438 22 6V18C22 19.8856 22 20.8284 21.4142 21.4142C20.8284 22 19.8856 22 18 22C16.1144 22 15.1716 22 14.5858 21.4142C14 20.8284 14 19.8856 14 18V6Z";
/// The play shape and bar of Solar's skip, filled.
const SKIP: &str = "M16.6598 9.35258C18.4467 10.5065 18.4467 13.4935 16.6598 14.6474L5.87083 21.6145C4.13419 22.736 2 21.2763 2 18.9671L2 5.0329C2 2.72368 4.13419 1.26402 5.87083 2.38548L16.6598 9.35258Z";
/// Speaker body shared by the three volume glyphs.
const SPEAKER_LOW: &str = "M3.00312 11.7155C3.0421 9.87326 3.06159 8.95215 3.70045 8.16363C3.81705 8.0197 3.98814 7.8487 4.13153 7.73274C4.91718 7.09741 5.95444 7.09741 8.02898 7.09741C8.77015 7.09741 9.14074 7.09741 9.49401 7.00452C9.56741 6.98522 9.64004 6.96296 9.71173 6.93781C10.0567 6.81674 10.3661 6.60837 10.985 6.19161C13.4265 4.54738 14.6473 3.72527 15.672 4.08241C15.8684 4.15088 16.0586 4.24972 16.2284 4.37162C17.1142 5.00744 17.1815 6.48675 17.3161 9.44537C17.3659 10.5409 17.3999 11.4785 17.3999 12C17.3999 12.5215 17.3659 13.4591 17.3161 14.5546C17.1815 17.5132 17.1142 18.9926 16.2284 19.6284C16.0586 19.7503 15.8684 19.8491 15.672 19.9176C14.6473 20.2747 13.4265 19.4526 10.985 17.8084C10.3661 17.3916 10.0567 17.1833 9.71173 17.0622C9.64004 17.037 9.56741 17.0148 9.49401 16.9955C9.14074 16.9026 8.77016 16.9026 8.02898 16.9026C5.95444 16.9026 4.91718 16.9026 4.13153 16.2673C3.98814 16.1513 3.81705 15.9803 3.70045 15.8364C3.06159 15.0478 3.0421 14.1267 3.00312 12.2845C3.00107 12.1878 3 12.0928 3 12C3 11.9072 3.00107 11.8122 3.00312 11.7155Z";

fn svg_of(glyph: Glyph) -> (&'static str, String) {
    let filled = |d: &str| format!(r##"<path fill="#000" d="{d}"/>"##);
    let stroked = |d: &str, width: f32| {
        format!(
            r##"<path fill="none" stroke="#000" stroke-width="{width}" stroke-linecap="round" d="{d}"/>"##
        )
    };
    let skip = format!(
        r##"<path fill="#000" stroke="#000" stroke-width="1.5" d="{SKIP}"/>{}"##,
        stroked("M22 5V19", 2.)
    );
    let (name, body) = match glyph {
        Glyph::Play => ("play", filled(PLAY)),
        Glyph::Pause => ("pause", filled(PAUSE)),
        Glyph::SkipNext => ("next", skip),
        Glyph::SkipPrevious => (
            "previous",
            format!(r#"<g transform="matrix(-1 0 0 1 24 0)">{skip}</g>"#),
        ),
        Glyph::VolumeMute => (
            "mute",
            filled(SPEAKER_LOW) + &stroked("M2.5 21.5L21.5 2.5", 1.8),
        ),
        Glyph::VolumeLow => (
            "low",
            filled(SPEAKER_LOW) + &stroked("M20 9C20.5 9.9 20.5 11 20.5 12s0 2.1-.5 3", 1.5),
        ),
        Glyph::VolumeHigh => (
            "high",
            format!(
                r#"<g transform="translate(-1 0)">{}</g>"#,
                filled(SPEAKER_LOW)
            ) + &stroked("M18.3 9c.5.9.8 1.9.8 3s-.3 2.1-.8 3", 1.5)
                + &stroked("M20 5.9C21 7.6 21.6 9.700 21.6 12s-.6 4.400-1.6 6.1", 1.5),
        ),
    };
    (
        name,
        format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">{body}</svg>"#),
    )
}

pub(super) fn glyph(glyph: Glyph, side: f32, color: Hsla) -> impl IntoElement {
    let (name, data) = svg_of(glyph);
    let key: SharedString = format!("liner-inline/player-{name}").into();
    canvas(
        |_, _, _| (),
        move |bounds, (), window, cx| {
            if let Err(error) = window.paint_svg(
                bounds,
                key.clone(),
                Some(data.as_bytes()),
                TransformationMatrix::unit(),
                color,
                cx,
            ) {
                log::debug!("{key} not painted: {error}");
            }
        },
    )
    .flex_none()
    .size(px(side))
}

/// Which bar of the column.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Bar {
    Seek,
    Volume,
}

/// The slot of the volume fader and its cap.
fn paint_fader(bounds: Bounds<Pixels>, value: f32, lit: bool, window: &mut Window) {
    let middle = bounds.center().y;
    let slot = Bounds::new(
        point(bounds.left(), middle - px(2.)),
        size(bounds.size.width, px(4.)),
    );
    window.paint_quad(fill(slot, black(0.45)).corner_radii(px(2.)));
    let cap = size(px(12.), px(20.));
    let left = bounds.left() + (bounds.size.width - cap.width) * value.clamp(0., 1.);
    let level = Bounds::new(slot.origin, size(left - bounds.left(), px(4.)));
    window.paint_quad(fill(level, white(if lit { 0.9 } else { 0.7 })).corner_radii(px(2.)));
    let cap = Bounds::new(point(left, middle - cap.height / 2.), cap);
    window.paint_quad(fill(cap, white(if lit { 1. } else { 0.92 })).corner_radii(radius::XS));
    let line = Bounds::new(
        point(cap.center().x - px(0.5), cap.top() + px(4.)),
        size(px(1.), cap.size.height - px(8.)),
    );
    window.paint_quad(fill(line, black(0.5)));
}

fn ratio(bounds: Bounds<Pixels>, x: Pixels) -> f32 {
    (f32::from(x - bounds.origin.x) / f32::from(bounds.size.width).max(1.)).clamp(0., 1.)
}

/// The dial of a track of `duration_ms`, or the volume fader; pressing and dragging report the
/// pointer to the player.
pub(super) fn bar(
    which: Bar,
    value: f32,
    active: bool,
    playing: bool,
    duration_ms: u64,
    view: WeakEntity<FullscreenPlayer>,
) -> impl IntoElement {
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |bounds: Bounds<Pixels>, hitbox, window: &mut Window, cx| {
            let hovered = hitbox.is_hovered(window);
            let lit = active || hovered;
            match which {
                Bar::Volume => paint_fader(bounds, value, lit, window),
                Bar::Seek => {
                    let scale = TimeScale {
                        duration_ms,
                        at: value,
                        active: lit,
                        lit: if playing { 1. } else { 0. },
                    };
                    paint_time_scale(bounds, scale, window, cx);
                }
            }
            window.set_cursor_style(CursorStyle::PointingHand, &hitbox);
            window.on_mouse_event({
                let (view, hitbox) = (view.clone(), hitbox.clone());
                move |event: &MouseDownEvent, phase, window, cx| {
                    if phase == DispatchPhase::Bubble
                        && event.button == MouseButton::Left
                        && hitbox.is_hovered(window)
                    {
                        let at = ratio(bounds, event.position.x);
                        view.update(cx, |this, cx| this.drag_to(which, at, cx)).ok();
                        window.prevent_default();
                        cx.stop_propagation();
                    }
                }
            });
            window.on_mouse_event({
                let view = view.clone();
                move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase != DispatchPhase::Bubble {
                        return;
                    }
                    let at = ratio(bounds, event.position.x);
                    view.update(cx, |this, cx| {
                        if this.dragging(which) {
                            if event.pressed_button == Some(MouseButton::Left) {
                                this.drag_to(which, at, cx);
                            } else {
                                this.release(cx);
                            }
                        }
                    })
                    .ok();
                }
            });
            window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                if phase == DispatchPhase::Bubble {
                    view.update(cx, |this, cx| {
                        if this.dragging(which) {
                            this.release(cx);
                        }
                    })
                    .ok();
                }
            });
        },
    )
    .size_full()
}
