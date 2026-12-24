//! Port of `WaveGlyph.tsx`: a dithered dot orb that breathes, faster while the wave plays.

use std::{
    cell::RefCell,
    f32::consts::TAU,
    rc::Rc,
    time::{Duration, Instant},
};

use gpui::{
    Bounds, Context, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Render,
    StatefulInteractiveElement as _, Styled as _, Subscription, Task, Window, canvas, div, fill,
    point, px, size,
};

use super::wave;
use crate::{player::Player, theme::ActiveTheme as _};

// each step redraws the whole window, so the slow orb takes no more of them than it needs
const ACTIVE_FRAME: Duration = Duration::from_millis(50);
const IDLE_FRAME: Duration = Duration::from_millis(100);
/// The longest step, above [`IDLE_FRAME`] so that the orb keeps its speed.
const MAX_STEP: f32 = 0.15;
const CELL: f32 = 5.;
const LEVELS: usize = 8;
const BAYER: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];

#[derive(Clone, Copy, Debug, PartialEq)]
struct Dot {
    x: f32,
    y: f32,
    radius: f32,
    level: usize,
}

/// The parts of a dot that do not change while the box keeps its size.
#[derive(Clone, Copy)]
struct Cell {
    x: f32,
    y: f32,
    nx: f32,
    ny: f32,
    angle: f32,
    iso: f32,
    threshold: f32,
}

/// The grid of cells of a `width` x `height` box, computed once.
struct Grid {
    cells: Vec<Cell>,
}

impl Grid {
    fn new(width: f32, height: f32) -> Self {
        let cols = (width / CELL) as usize;
        let rows = (height / CELL) as usize;
        let offset_x = (width - cols as f32 * CELL) / 2. + CELL / 2.;
        let offset_y = (height - rows as f32 * CELL) / 2. + CELL / 2.;
        let (cx, cy) = (width * 0.52, height * 0.5);
        let (rx, ry) = (width * 0.44, height * 0.43);
        let ripple_scale = rx.min(ry);
        let mut cells = Vec::with_capacity(cols * rows);
        for gy in 0..rows {
            let y = offset_y + gy as f32 * CELL;
            let dy = y - cy;
            let ny = dy / ry;
            for gx in 0..cols {
                let x = offset_x + gx as f32 * CELL;
                let dx = x - cx;
                let nx = dx / rx;
                // the radius grows by a few percent with energy and hover; the rest never fits
                if nx.hypot(ny) > 1.25 {
                    continue;
                }
                cells.push(Cell {
                    x,
                    y,
                    nx,
                    ny,
                    angle: ny.atan2(nx),
                    iso: dx.hypot(dy) / ripple_scale,
                    threshold: (f32::from(BAYER[gy % 4][gx % 4]) + 0.5) / 16.,
                });
            }
        }
        Self { cells }
    }

    fn fill(&self, out: &mut Vec<Dot>, phase: f32, energy: f32, hover: f32) {
        out.clear();
        let radius_scale = 1. + hover * 0.05 + energy * 0.03;
        let wobble = 0.075 + energy * 0.045 + hover * 0.02;
        for cell in &self.cells {
            let nx = cell.nx / radius_scale;
            let ny = cell.ny / radius_scale;
            let distance = nx.hypot(ny);
            if distance > 1.12 {
                continue;
            }
            let contour = 1.
                + wobble * (2. * cell.angle + phase * 0.9).sin()
                + wobble * 0.6 * (3. * cell.angle - phase * 1.15).cos();
            let normal = distance / contour;
            if normal > 1.05 {
                continue;
            }
            let ripple = 0.5
                + 0.5
                    * (cell.iso * 6.2 - phase * 2.1 + (cell.angle * 2. - phase * 0.8).sin() * 0.9)
                        .sin();
            let edge = (1. - normal.powf(2.2)).max(0.);
            let ring = (-((normal - 0.66) / 0.22).powi(2)).exp();
            let intensity =
                (edge * (0.48 + 0.52 * ripple) + ring * (0.28 + 0.18 * energy)).min(1.);
            if intensity <= cell.threshold * 0.82 {
                continue;
            }
            out.push(Dot {
                x: cell.x,
                y: cell.y,
                radius: 0.75 + intensity * 1.25,
                level: ((intensity * LEVELS as f32) as usize).min(LEVELS - 1),
            });
        }
    }
}

/// The dots of a `width` x `height` box at one moment.
#[cfg(test)]
fn dots(width: f32, height: f32, phase: f32, energy: f32, hover: f32) -> Vec<Dot> {
    let grid = Grid::new(width, height);
    let mut found = Vec::new();
    grid.fill(&mut found, phase, energy, hover);
    found
}

pub struct WaveGlyph {
    phase: f32,
    energy: f32,
    hover: f32,
    hovered: bool,
    last: Instant,
    frame: Option<Task<()>>,
    /// The cell layout of the current box size.
    grid: Option<(f32, f32, Grid)>,
    /// Reused between frames so drawing allocates no new vectors.
    dots: Rc<RefCell<Vec<Dot>>>,
    _subscriptions: [Subscription; 2],
}

impl WaveGlyph {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let player = Player::global(cx);
        let playing = wave::playing(player.read(cx).state());
        Self {
            phase: 0.,
            energy: if playing { 1. } else { 0. },
            hover: 0.,
            hovered: false,
            last: Instant::now(),
            frame: None,
            grid: None,
            dots: Rc::default(),
            _subscriptions: [
                cx.observe(&player, |_, _, cx| cx.notify()),
                cx.observe_window_activation(window, |this, _, cx| {
                    this.last = Instant::now();
                    cx.notify();
                }),
            ],
        }
    }

    /// Moves the animation on and asks for the next frame while it can be seen.
    fn advance(&mut self, visible: bool, window: &Window, cx: &mut Context<Self>) -> Vec<f32> {
        let playing = wave::playing(Player::global(cx).read(cx).state());
        let now = Instant::now();
        let still = cx.reduce_motion();
        let dt = now.duration_since(self.last).as_secs_f32().min(MAX_STEP);
        self.last = now;
        self.energy += (f32::from(u8::from(playing)) - self.energy) * (dt * 5.).min(1.);
        self.hover += (f32::from(u8::from(self.hovered)) - self.hover) * (dt * 8.).min(1.);
        if !still {
            self.phase += dt * (0.75 + self.energy * 1.15 + self.hover * 0.35);
            // every term repeats within 40 turns, so the phase stays small
            self.phase %= TAU * 40. * 100.;
        }
        if visible && !still && window.is_window_active() && self.frame.is_none() {
            let wait = if playing || self.hovered || self.energy > 0.05 {
                ACTIVE_FRAME
            } else {
                IDLE_FRAME
            };
            self.frame = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(wait).await;
                this.update(cx, |this, cx| {
                    this.frame = None;
                    cx.notify();
                })
                .ok();
            }));
        }
        vec![self.phase, self.energy, self.hover]
    }

    /// Recomputes the dots of a box of this size into the shared buffer.
    fn fill_dots(&mut self, width: f32, height: f32) {
        let same = self
            .grid
            .as_ref()
            .is_some_and(|(w, h, _)| *w == width && *h == height);
        if !same {
            self.grid = Some((width, height, Grid::new(width, height)));
        }
        if let Some((_, _, grid)) = &self.grid {
            grid.fill(
                &mut self.dots.borrow_mut(),
                self.phase,
                self.energy,
                self.hover,
            );
        }
    }
}

impl Render for WaveGlyph {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity();
        let color = cx.colors().accent_brand_text;
        let light = !cx.theme().is_dark;
        div()
            .id("wave-glyph")
            .size_full()
            .on_hover(cx.listener(|this, hovered, _, cx| {
                this.hovered = *hovered;
                cx.notify();
            }))
            .child(
                canvas(
                    move |bounds: Bounds<Pixels>, window, cx| {
                        let visible = window.content_mask().bounds.intersects(&bounds);
                        view.update(cx, |this, cx| {
                            this.advance(visible, window, cx);
                            this.fill_dots(
                                f32::from(bounds.size.width).round(),
                                f32::from(bounds.size.height).round(),
                            );
                            this.dots.clone()
                        })
                    },
                    move |bounds, dots, window, _| {
                        // the dots never overlap, so one layer spares GPUI ordering each of them
                        window.paint_layer(|window| {
                            for dot in dots.borrow().iter() {
                                let level = (dot.level as f32 + 0.5) / LEVELS as f32;
                                let alpha = if light {
                                    0.48 + level * 0.52
                                } else {
                                    0.32 + level * 0.68
                                };
                                let origin = bounds.origin
                                    + point(px(dot.x - dot.radius), px(dot.y - dot.radius));
                                let side = px(dot.radius * 2.);
                                window.paint_quad(
                                    fill(
                                        Bounds::new(origin, size(side, side)),
                                        color.opacity(alpha),
                                    )
                                    .corner_radii(px(dot.radius)),
                                );
                            }
                        });
                    },
                )
                .size_full(),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_orb_stays_inside_its_box_and_moves() {
        let still = dots(390., 211., 0., 0., 0.);
        assert!(still.len() > 500);
        assert!(
            still
                .iter()
                .all(|d| d.x > 0. && d.x < 390. && d.y > 0. && d.y < 211.)
        );
        assert_ne!(still, dots(390., 211., 1., 0., 0.));
    }
}
