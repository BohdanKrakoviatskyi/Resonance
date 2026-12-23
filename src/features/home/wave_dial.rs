//! The dial of "My Wave". Its three stations are how far the wave strays from what is known, and
//! the needle stands at the chosen one. The marks around the needle rise like a resonance curve,
//! which breathes while the wave plays.

use std::{
    f32::consts::TAU,
    time::{Duration, Instant},
};

use gpui::{
    Bounds, Context, EventEmitter, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, Render, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, Task, Window, canvas, div, fill, point, px, relative, size,
};

use super::{
    wave,
    wave_settings_modal::{DISCOVERY, discovery_labels},
};
use crate::{
    player::Player,
    state::WavePrefs,
    theme::{dial, text},
    ui::{paint_label, paint_needle},
};

const FRAME: Duration = Duration::from_millis(33);
/// The longest step, so that the needle does not jump after a pause.
const MAX_STEP: f32 = 0.1;
/// Marks per station.
const MARKS: usize = 24;
/// Room for the names above the scale.
const NAMES: f32 = 42.;

/// Where station `index` stands on the scale, 0..1.
fn station(index: usize) -> f32 {
    (index as f32 + 0.5) / DISCOVERY.len() as f32
}

/// How far the mark at `x` is raised by a needle at `needle`, 0..1. `phase` moves the ripple.
fn resonance(x: f32, needle: f32, energy: f32, phase: f32) -> f32 {
    let off = (x - needle) / (0.055 + 0.03 * energy);
    let peak = 1. / (1. + off * off);
    let ripple = 1. - 0.3 * energy * (0.5 + 0.5 * (off * 2.2 - phase * 3.1).sin());
    peak * ripple
}

/// The listener turned the needle to another station.
pub struct Tuned;

pub struct WaveDial {
    /// The needle, on its way to the chosen station.
    at: f32,
    speed: f32,
    phase: f32,
    energy: f32,
    last: Instant,
    frame: Option<Task<()>>,
    _subscriptions: [Subscription; 3],
}

impl EventEmitter<Tuned> for WaveDial {}

fn chosen(cx: &gpui::App) -> usize {
    let discovery = WavePrefs::global(cx).read(cx).discovery();
    DISCOVERY.iter().position(|d| *d == discovery).unwrap_or(1)
}

impl WaveDial {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let player = Player::global(cx);
        let playing = wave::playing(player.read(cx).state());
        Self {
            at: station(chosen(cx)),
            speed: 0.,
            phase: 0.,
            energy: if playing { 1. } else { 0. },
            last: Instant::now(),
            frame: None,
            _subscriptions: [
                cx.observe(&player, |_, _, cx| cx.notify()),
                cx.observe(&WavePrefs::global(cx), |_, _, cx| cx.notify()),
                cx.observe_window_activation(window, |this, _, cx| {
                    this.last = Instant::now();
                    cx.notify();
                }),
            ],
        }
    }

    fn tune(&mut self, index: usize, cx: &mut Context<Self>) {
        if index == chosen(cx) {
            return;
        }
        WavePrefs::global(cx).update(cx, |prefs, cx| {
            let style = prefs.style_id().map(str::to_owned);
            prefs.set_prefs(style, DISCOVERY[index], cx);
        });
        cx.emit(Tuned);
        cx.notify();
    }

    /// Moves the needle and the ripple on; asks for the next frame only while something moves.
    fn advance(&mut self, visible: bool, window: &Window, cx: &mut Context<Self>) {
        let playing = wave::playing(Player::global(cx).read(cx).state());
        let target = station(chosen(cx));
        let lamp = if playing { 1. } else { 0. };
        let now = Instant::now();
        let dt = now.duration_since(self.last).as_secs_f32().min(MAX_STEP);
        self.last = now;
        if cx.reduce_motion() {
            (self.at, self.speed, self.energy) = (target, 0., lamp);
            return;
        }
        // a weighted needle: it runs a little past the station and settles
        let steps = 4;
        for _ in 0..steps {
            let dt = dt / steps as f32;
            self.speed += ((target - self.at) * 90. - self.speed * 13.) * dt;
            self.at += self.speed * dt;
        }
        self.energy += (lamp - self.energy) * (dt * 4.).min(1.);
        self.phase = (self.phase + dt * self.energy) % (TAU * 100.);

        let settled = (target - self.at).abs() < 0.0005 && self.speed.abs() < 0.001;
        if settled {
            (self.at, self.speed) = (target, 0.);
        }
        let moving = !settled || playing || self.energy > 0.02;
        if moving && visible && window.is_window_active() && self.frame.is_none() {
            self.frame = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(FRAME).await;
                this.update(cx, |this, cx| {
                    this.frame = None;
                    cx.notify();
                })
                .ok();
            }));
        }
    }
}

/// The scale itself, over the whole width of the glass.
fn paint_scale(
    bounds: Bounds<Pixels>,
    (at, energy, phase): (f32, f32, f32),
    chosen: usize,
    labels: [(SharedString, SharedString); 3],
    window: &mut Window,
    cx: &mut gpui::App,
) {
    let width = f32::from(bounds.size.width);
    let height = f32::from(bounds.size.height);
    let base = height - 12.;
    let room = base - NAMES - 6.;
    let x_of = |share: f32| bounds.left() + px(width * share);
    let count = MARKS * DISCOVERY.len();
    window.paint_layer(|window| {
        for index in 0..=count {
            let share = index as f32 / count as f32;
            let on_station = index % MARKS == MARKS / 2;
            let rest = if on_station {
                16.
            } else if index % (MARKS / 4) == 0 {
                11.
            } else {
                6.
            };
            let raised = resonance(share, at, energy, phase);
            let tall = rest + (room - rest).max(0.) * raised;
            window.paint_quad(fill(
                Bounds::new(
                    point(x_of(share) - px(1.), bounds.top() + px(base - tall)),
                    size(px(2.), px(tall)),
                ),
                dial::mark().opacity(0.34 + 0.6 * raised),
            ));
        }
    });
    window.paint_quad(fill(
        Bounds::new(
            point(bounds.left(), bounds.top() + px(base)),
            size(bounds.size.width, px(1.)),
        ),
        dial::mark().opacity(0.6),
    ));
    for (index, (name, caption)) in labels.into_iter().enumerate() {
        let x = x_of(station(index));
        let on = index == chosen;
        let (name_color, caption_color) = if on {
            (dial::bright(), dial::mark())
        } else {
            (dial::mark().opacity(0.8), dial::mark().opacity(0.65))
        };
        let weight = if on {
            FontWeight::BOLD
        } else {
            FontWeight::MEDIUM
        };
        let top = bounds.top();
        paint_label(
            name,
            point(x, top),
            true,
            16.,
            weight,
            name_color,
            window,
            cx,
        );
        paint_label(
            caption,
            point(x, top + px(19.)),
            true,
            13.,
            FontWeight::NORMAL,
            caption_color,
            window,
            cx,
        );
    }
    paint_needle(
        x_of(at),
        bounds.top() + px(NAMES),
        bounds.bottom() - px(3.),
        0.6 + 0.4 * energy,
        window,
    );
}

impl Render for WaveDial {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity();
        let labels = discovery_labels();
        let chosen = chosen(cx);
        let share = 1. / DISCOVERY.len() as f32;
        // each third of the scale is a station's key
        let keys = (0..DISCOVERY.len()).map(|index| {
            div()
                .id(("wave-station", index))
                .absolute()
                .top_0()
                .bottom_0()
                .left(relative(share * index as f32))
                .w(relative(share))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| this.tune(index, cx)))
        });
        div()
            .relative()
            .size_full()
            .text_size(text::LABEL)
            .child(
                canvas(
                    move |bounds: Bounds<Pixels>, window, cx| {
                        let visible = window.content_mask().bounds.intersects(&bounds);
                        view.update(cx, |this, cx| {
                            this.advance(visible, window, cx);
                            (this.at, this.energy, this.phase)
                        })
                    },
                    move |bounds, state, window, cx| {
                        paint_scale(bounds, state, chosen, labels, window, cx)
                    },
                )
                .size_full(),
            )
            .children(keys)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_curve_peaks_at_the_needle() {
        let at = station(2);
        for energy in [0., 1.] {
            let peak = resonance(at, at, energy, 0.4);
            assert!(peak > 0.6 && peak <= 1.);
            assert!(resonance(station(0), at, energy, 0.4) < 0.05);
        }
        assert_eq!(station(1), 0.5);
    }
}
