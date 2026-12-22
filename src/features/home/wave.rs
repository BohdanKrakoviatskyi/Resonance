//! Starting "My Wave" from what is on this device.

use gpui::{App, SharedString};

use super::{feed, taste::Taste};
use crate::{
    i18n::t,
    player::{Player, PlayerState, PlayerStatus, radio::is_wave_context},
    state::{Services, WavePrefs},
    ui::{ToastOptions, ToastVariant, show_toast},
};

/// Whether the queue is a wave.
pub fn active(state: &PlayerState) -> bool {
    is_wave_context(state.context.as_deref())
}

/// Whether a wave is sounding or about to.
pub fn playing(state: &PlayerState) -> bool {
    active(state) && matches!(state.status, PlayerStatus::Playing | PlayerStatus::Loading)
}

/// Starts a wave by the stored preferences; a toast when there is nothing to start from.
pub fn start(cx: &mut App) -> bool {
    let prefs = WavePrefs::global(cx);
    let prefs = prefs.read(cx);
    let chart = feed::cached(Services::global(cx).read(cx).current(cx))
        .map(|(feed, _)| feed.tracks.clone())
        .unwrap_or_default();
    let seeds = Taste::read(cx).wave_seeds(prefs.style_id(), prefs.discovery(), &chart);
    let started = Player::global(cx).update(cx, |player, cx| {
        let started = player.start_wave(seeds, cx);
        cx.notify();
        started
    });
    if !started {
        show_toast(
            cx,
            t("home.myWaveUnavailable"),
            ToastVariant::Info,
            ToastOptions::default(),
        );
    }
    started
}

/// Follows one start until the player has taken it up or given up.
#[derive(Default)]
pub struct Starting {
    /// The context before the start; `None` when nothing is starting.
    before: Option<Option<SharedString>>,
}

impl Starting {
    pub fn is_on(&self) -> bool {
        self.before.is_some()
    }

    pub fn begin(&mut self, cx: &mut App) -> bool {
        let before = Player::global(cx).read(cx).state().context.clone();
        let started = start(cx);
        self.before = started.then_some(before);
        started
    }

    /// Call on player changes. `Some(true)` once the new wave is there, `Some(false)` if it failed.
    pub fn settle(&mut self, state: &PlayerState) -> Option<bool> {
        let before = self.before.as_ref()?;
        let arrived = active(state) && state.context != *before;
        if !arrived && state.status == PlayerStatus::Loading {
            return None;
        }
        self.before = None;
        Some(arrived)
    }
}
