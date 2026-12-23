//! `AccentPicker.tsx`: the inks of the playing cover, preset pairs of inks, a color wheel for a
//! custom one, and a gliding frame.

use std::{f32::consts::TAU, rc::Rc};

use gpui::{
    Anchor, Animation, AnimationExt, App, Bounds, Context, Entity, IntoElement, PathBuilder,
    Pixels, Point, Render, SharedString, SpringAnimation, SpringConfig, Window, anchored, canvas,
    deferred, div, point, prelude::*, px, rgb,
};

use crate::{
    state::{
        Accent, Press,
        accent_store::{ACCENT_COLORS, FROM_COVER, MONO_ACCENT, is_custom_accent, print_of},
    },
    theme::ActiveTheme,
    ui::{ColorField, sync_layer, use_layer},
    util::ease,
};

const SIZE: f32 = 26.;
const GAP: f32 = 10.;
const RING_PAD: f32 = 4.;
const RING_WIDTH: f32 = 2.;
const HEIGHT: f32 = SIZE + RING_PAD * 2.;
const FIRST_CUSTOM: &str = "#FF7A59";
const POPOVER_WIDTH: f32 = 216.;
/// Above the settings dialog.
const POPOVER_PRIORITY: usize = 8000;
const WHEEL_STOPS: [[f32; 3]; 7] = [
    [255., 95., 95.],
    [255., 212., 95.],
    [124., 255., 107.],
    [95., 240., 255.],
    [107., 123., 255.],
    [255., 95., 225.],
    [255., 95., 95.],
];
const WHEEL_SLICES: usize = 72;

fn wheel_color(turn: f32) -> u32 {
    let at = turn * (WHEEL_STOPS.len() - 1) as f32;
    let from = (at.floor() as usize).min(WHEEL_STOPS.len() - 2);
    let mix = at - from as f32;
    (0..3).fold(0, |color, i| {
        let value = WHEEL_STOPS[from][i] + (WHEEL_STOPS[from + 1][i] - WHEEL_STOPS[from][i]) * mix;
        color << 8 | value.round() as u32
    })
}

fn wheel() -> impl IntoElement {
    canvas(
        |_, _, _| (),
        |bounds, _, window, _| {
            let center = bounds.center();
            let radius = SIZE / 2. - 0.3;
            let at = |turn: f32| {
                let angle = turn * TAU;
                center + point(px(angle.sin() * radius), px(-angle.cos() * radius))
            };
            for slice in 0..WHEEL_SLICES {
                let turn = |i: f32| i / WHEEL_SLICES as f32;
                let mut path = PathBuilder::fill();
                path.move_to(center);
                path.line_to(at(turn(slice as f32)));
                // overlaps the next slice, so that no seam shows between them
                path.line_to(at(turn(slice as f32 + 1.3)));
                path.close();
                if let Ok(path) = path.build() {
                    window.paint_path(path, rgb(wheel_color(turn(slice as f32 + 0.5))));
                }
            }
        },
    )
    .size_full()
}

/// The accent swatches. Picking applies at once.
pub struct AccentPicker {
    open: bool,
    last_custom: SharedString,
    row: Bounds<Pixels>,
}

impl AccentPicker {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let accent = Accent::global(cx).read(cx).accent().to_owned();
        cx.observe(&Accent::global(cx), |_, _, cx| cx.notify())
            .detach();
        Self {
            open: false,
            last_custom: if is_custom_accent(&accent) {
                accent.into()
            } else {
                FIRST_CUSTOM.into()
            },
            row: Bounds::default(),
        }
    }

    fn set(&mut self, color: &str, cx: &mut Context<Self>) {
        Accent::global(cx).update(cx, |accent, cx| accent.set_accent(color, cx));
        cx.notify();
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        if self.open {
            self.open = false;
            cx.notify();
        }
    }

    fn popover(&self, anchor: Point<Pixels>, picker: Entity<Self>, cx: &App) -> impl IntoElement {
        let outside = picker.clone();
        let row = self.row;
        let body = div()
            .id("accent-popover")
            .occlude()
            .w(px(POPOVER_WIDTH))
            .p(px(14.))
            .rounded(crate::theme::radius::XL2)
            .bg(cx.colors().bg_panel)
            .on_mouse_down_out(move |event, _, cx| {
                // the swatches handle their own clicks
                if !row.contains(&event.position) {
                    outside.update(cx, |this, cx| this.close(cx));
                }
            })
            .child(
                ColorField::new("accent-field", self.last_custom.clone()).on_change(
                    move |color, _, cx| {
                        picker.update(cx, |this, cx| {
                            this.last_custom = color.clone();
                            this.set(&color, cx);
                        })
                    },
                ),
            )
            .with_animation(
                "accent-popover-enter",
                Animation::new(std::time::Duration::from_millis(160))
                    .with_easing(ease::cubic_bezier(0.32, 0.72, 0., 1.)),
                |body, delta| body.opacity(delta).mt(px(-4. * (1. - delta))),
            );
        deferred(
            anchored()
                .position(anchor)
                .anchor(Anchor::TopRight)
                .snap_to_window_with_margin(px(8.))
                .child(body),
        )
        .with_priority(POPOVER_PRIORITY)
    }
}

impl Render for AccentPicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entity = cx.entity();
        let layer = use_layer("accent-popover-layer".into(), window, cx);
        let closing = entity.clone();
        sync_layer(
            &layer,
            self.open.then(|| {
                Rc::new(move |_: &mut Window, cx: &mut App| {
                    closing.update(cx, |this, cx| this.close(cx))
                }) as Rc<dyn Fn(&mut Window, &mut App)>
            }),
            cx,
        );

        let dark = cx.theme().is_dark;
        let value = Accent::global(cx).read(cx).accent().to_owned();
        let presets: Vec<&'static str> = [FROM_COVER, MONO_ACCENT]
            .into_iter()
            .chain(ACCENT_COLORS)
            .collect();
        let custom = is_custom_accent(&value);
        let index = if custom {
            presets.len()
        } else {
            presets.iter().position(|c| *c == value).unwrap_or(0)
        };

        let ring = div()
            .absolute()
            .top(px(-RING_PAD))
            .size(px(HEIGHT))
            .border(px(RING_WIDTH))
            .border_color(cx.colors().text_primary)
            .with_spring(
                "accent-ring",
                SpringAnimation::new(SpringConfig::new(420., 41., 1.))
                    .to(px(index as f32 * (SIZE + GAP) - RING_PAD)),
                |ring, left| ring.left(left),
            );

        let sleeve = Press::global(cx).read(cx).sleeve();
        let swatches = presets.into_iter().enumerate().map(|(ix, color)| {
            let print = if color == FROM_COVER {
                sleeve
            } else {
                print_of(color)
            };
            let inks = if dark { print.dark } else { print.light };
            div()
                .id(("accent", ix))
                .relative()
                .flex_shrink_0()
                .size(px(SIZE))
                .overflow_hidden()
                .cursor_pointer()
                .bg(inks.ink.color())
                // a small sleeve: the ground rises in the corner of the ink
                .child(
                    div()
                        .absolute()
                        .left(px(SIZE * 0.25))
                        .top(px(SIZE * 0.25))
                        .size(px(SIZE * 1.5))
                        .rounded_full()
                        .bg(inks.ground.color()),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.open = false;
                    this.set(color, cx);
                }))
        });

        let custom_swatch = div()
            .id("accent-custom")
            .flex_shrink_0()
            .size(px(SIZE))
            .rounded_full()
            .cursor_pointer()
            .child(wheel())
            .on_click(cx.listener(move |this, _, _, cx| {
                if this.open {
                    this.close(cx);
                    return;
                }
                if !custom {
                    let last = this.last_custom.clone();
                    this.set(&last, cx);
                }
                this.open = true;
                cx.notify();
            }));

        let measured = entity.clone();
        let measure = canvas(
            move |bounds, _, cx| {
                measured.update(cx, |this, cx| {
                    if this.row != bounds {
                        this.row = bounds;
                        cx.notify();
                    }
                })
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();

        let anchor = point(self.row.right() + px(RING_PAD), self.row.bottom() + px(10.));
        let popover =
            (self.open && self.row.size.width > px(0.)).then(|| self.popover(anchor, entity, cx));

        div()
            .relative()
            .flex()
            .items_center()
            .gap(px(GAP))
            .child(measure)
            .child(ring)
            .children(swatches)
            .child(custom_swatch)
            .children(popover)
    }
}
