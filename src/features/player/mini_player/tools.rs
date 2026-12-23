//! The last line of the sleeve: volume, equalizer, speed, queue and fullscreen.

use std::{cell::Cell, rc::Rc};

use gpui::{
    App, Bounds, Context, EventEmitter, IntoElement, Pixels, Render, Subscription, Window, canvas,
    div, prelude::*, px,
};

use super::super::{
    controls::{ButtonLook, ControlButton, equalizer_button, speed_button},
    volume_picker::{VolumeControl, VolumeLook},
};
use crate::{i18n::t, player::Player, state::Modals};

/// The pickers that pop up over the player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Picker {
    Equalizer,
    Speed,
}

/// What the pane asks of the player around it.
pub(super) enum ToolsEvent {
    Toggle(Picker),
    ClosePopups,
}

#[derive(Clone, PartialEq, Default)]
struct Shown {
    enabled: bool,
    gains: Vec<f32>,
    rate: f32,
    pitch: f32,
    volume: f32,
    saved: (bool, bool),
}

fn shown(cx: &App) -> Shown {
    let state = Player::global(cx).read(cx).state();
    Shown {
        enabled: state.eq_enabled,
        gains: state.eq_gains.clone(),
        rate: state.playback_rate,
        pitch: state.pitch_semitones,
        volume: state.volume,
        saved: (state.has_saved_eq(), state.has_saved_speed_pitch()),
    }
}

/// The line of tools.
pub(super) struct ToolsPane {
    shown: Shown,
    pub(super) open: Option<Picker>,
    /// Where the two toggles were last drawn.
    eq_bounds: Rc<Cell<Bounds<Pixels>>>,
    speed_bounds: Rc<Cell<Bounds<Pixels>>>,
    _player: Subscription,
}

impl EventEmitter<ToolsEvent> for ToolsPane {}

impl ToolsPane {
    pub(super) fn new(cx: &mut Context<Self>) -> Self {
        let player = Player::global(cx);
        let _player = cx.observe(&player, |this, _, cx| {
            let now = shown(cx);
            if now != this.shown {
                this.shown = now;
                cx.notify();
            }
        });
        Self {
            shown: shown(cx),
            open: None,
            eq_bounds: Rc::default(),
            speed_bounds: Rc::default(),
            _player,
        }
    }

    pub(super) fn toggle_bounds(&self, picker: Picker) -> Rc<Cell<Bounds<Pixels>>> {
        match picker {
            Picker::Equalizer => self.eq_bounds.clone(),
            Picker::Speed => self.speed_bounds.clone(),
        }
    }

    fn measured(
        &self,
        picker: Picker,
        button: ControlButton,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let bounds = self.toggle_bounds(picker);
        div()
            .relative()
            .child(button.on_click(cx.listener(move |_, _, _, cx| {
                cx.emit(ToolsEvent::Toggle(picker));
            })))
            .child(
                canvas(move |new, _, _| bounds.set(new), |_, (), _, _| {})
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
            )
    }
}

impl Render for ToolsPane {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = ButtonLook::mini(cx);
        let eq = equalizer_button("mini-eq", self.open == Some(Picker::Equalizer), look, cx);
        let speed = speed_button("mini-speed", self.open == Some(Picker::Speed), look, cx);
        let eq = self.measured(Picker::Equalizer, eq, cx);
        let speed = self.measured(Picker::Speed, speed, cx);
        let queue = ControlButton::new(
            "mini-queue",
            "icons/player/sidebar-outline.svg",
            px(18.),
            look,
        )
        .tooltip(t("player.queue"))
        .on_click(cx.listener(|_, _, _, cx| {
            cx.emit(ToolsEvent::ClosePopups);
            Modals::global(cx).update(cx, |modals, cx| modals.toggle_right_drawer(cx));
        }));
        let this = cx.weak_entity();
        let volume =
            VolumeControl::new("mini-volume", VolumeLook::mini(cx)).on_interact(move |_, cx| {
                this.update(cx, |_, cx| cx.emit(ToolsEvent::ClosePopups))
                    .ok();
            });
        let maximize = ControlButton::new(
            "mini-fullscreen",
            "icons/player/maximize-square3-outline.svg",
            px(18.),
            look,
        )
        .tooltip(t("player.open_player"))
        .on_click(cx.listener(|_, _, _, cx| {
            cx.emit(ToolsEvent::ClosePopups);
            Player::global(cx).update(cx, |player, cx| player.set_fullscreen(true, cx));
        }));

        div()
            .flex()
            .size_full()
            .items_center()
            .gap(px(2.))
            // the icons, not their boxes, stand on the text's edges
            .ml(px(-6.))
            .mr(px(-6.))
            .child(div().flex_1().min_w_0().mr(px(12.)).child(volume))
            .child(eq)
            .child(speed)
            .child(queue)
            .child(maximize)
    }
}
