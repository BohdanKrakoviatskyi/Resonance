//! Port of `Dialog.tsx`, and the stack of layers that Escape closes from the top.

use std::{
    rc::Rc,
    time::{Duration, Instant},
};

use gpui::{
    Animation, AnimationExt, AnyElement, App, ElementId, Entity, Global, Hsla, IntoElement,
    MouseButton, Pixels, Refineable, RenderOnce, StyleRefinement, WeakEntity, Window, WindowId,
    anchored, canvas, deferred, div, point, prelude::*, px,
};

use crate::theme::{self, ActiveTheme, radius};

type CloseHandler = Rc<dyn Fn(&mut Window, &mut App)>;

/// Draw priority of dialogs; menus and toasts go above.
pub(crate) const DIALOG_PRIORITY: usize = 200;

/// One open overlay (dialog, menu) that Escape can close.
pub(crate) struct Layer {
    window: WindowId,
    close: Option<CloseHandler>,
}

#[derive(Default)]
struct Layers {
    stack: Vec<WeakEntity<Layer>>,
    escape_guards: usize,
}

impl Global for Layers {}

/// While guarded (a shortcut recorder is waiting for keys) Escape closes nothing.
pub fn set_escape_guard(cx: &mut App, guarded: bool) {
    ensure_layers(cx);
    let layers = cx.global_mut::<Layers>();
    if guarded {
        layers.escape_guards += 1;
    } else {
        layers.escape_guards = layers.escape_guards.saturating_sub(1);
    }
}

fn ensure_layers(cx: &mut App) {
    if cx.has_global::<Layers>() {
        return;
    }
    cx.set_global(Layers::default());
    cx.intercept_keystrokes(|event, window, cx| {
        let key = &event.keystroke;
        if key.key != "escape" || key.modifiers.modified() {
            return;
        }
        if cx.global::<Layers>().escape_guards > 0 {
            return;
        }
        cx.global_mut::<Layers>()
            .stack
            .retain(|layer| layer.upgrade().is_some());
        let id = window.window_handle().window_id();
        let top = cx
            .global::<Layers>()
            .stack
            .iter()
            .rev()
            .filter_map(WeakEntity::upgrade)
            .find(|layer| layer.read(cx).window == id);
        let Some(close) = top.and_then(|layer| layer.read(cx).close.clone()) else {
            return;
        };
        cx.stop_propagation();
        close(window, cx);
    })
    .detach();
}

/// A layer kept under `key` for as long as its element is rendered.
pub(crate) fn use_layer(key: ElementId, window: &mut Window, cx: &mut App) -> Entity<Layer> {
    ensure_layers(cx);
    window.use_keyed_state(key, cx, |window, _| Layer {
        window: window.window_handle().window_id(),
        close: None,
    })
}

/// Puts the layer on the stack while `close` is given, and takes it off otherwise.
pub(crate) fn sync_layer(layer: &Entity<Layer>, close: Option<CloseHandler>, cx: &mut App) {
    let weak = layer.downgrade();
    let open = close.is_some();
    layer.update(cx, |layer, _| layer.close = close);
    let stack = &mut cx.global_mut::<Layers>().stack;
    let position = stack.iter().position(|entry| *entry == weak);
    match (open, position) {
        (true, None) => stack.push(weak),
        (false, Some(ix)) => {
            stack.remove(ix);
        }
        _ => {}
    }
}

#[derive(Default)]
struct Height {
    from: Pixels,
    to: Pixels,
    changes: usize,
    started: Option<Instant>,
}

impl Height {
    const DURATION: Duration = Duration::from_millis(220);

    fn current(&self) -> Pixels {
        let Some(started) = self.started else {
            return self.to;
        };
        let t = (started.elapsed().as_secs_f32() / Self::DURATION.as_secs_f32()).min(1.);
        self.from + (self.to - self.from) * dialog_ease(t)
    }

    fn retarget(&mut self, height: Pixels) -> bool {
        if (height - self.to).abs() < px(0.5) || height <= px(0.) {
            return false;
        }
        self.from = if self.to > px(0.) {
            self.current()
        } else {
            height
        };
        self.to = height;
        self.changes += 1;
        self.started = Some(Instant::now());
        true
    }
}

/// `cubic-bezier(0.22, 1, 0.36, 1)`.
fn dialog_ease(t: f32) -> f32 {
    cubic_bezier(0.22, 1., 0.36, 1.)(t)
}

/// The CSS timing function with these two control points.
pub(crate) fn cubic_bezier(x1: f32, y1: f32, x2: f32, y2: f32) -> impl Fn(f32) -> f32 + Clone {
    let sample = |a: f32, b: f32, t: f32| {
        let u = 1. - t;
        3. * u * u * t * a + 3. * u * t * t * b + t * t * t
    };
    move |x: f32| {
        if x <= 0. {
            return 0.;
        }
        if x >= 1. {
            return 1.;
        }
        let (mut low, mut high) = (0.0f32, 1.0f32);
        for _ in 0..24 {
            let mid = (low + high) / 2.;
            if sample(x1, x2, mid) < x {
                low = mid;
            } else {
                high = mid;
            }
        }
        sample(y1, y2, (low + high) / 2.)
    }
}

/// A modal panel over a dimmed backdrop. Render it wherever its owner lives, open or not.
/// `Styled` methods restyle the panel.
#[derive(IntoElement)]
pub struct Dialog {
    id: ElementId,
    open: bool,
    max_width: Pixels,
    min_height: Option<Pixels>,
    max_height: Option<Pixels>,
    animate_height: bool,
    padding_top: Pixels,
    backdrop: Option<Hsla>,
    priority: usize,
    style: StyleRefinement,
    on_close: Option<CloseHandler>,
    children: Vec<AnyElement>,
}

impl Dialog {
    /// A closed 360px dialog with 20px of top padding.
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            open: false,
            max_width: px(360.),
            min_height: None,
            max_height: None,
            animate_height: false,
            padding_top: px(20.),
            backdrop: None,
            priority: DIALOG_PRIORITY,
            style: StyleRefinement::default(),
            on_close: None,
            children: Vec::new(),
        }
    }

    /// Whether it shows.
    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    /// Called on Escape and on a click outside the panel.
    pub fn on_close(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_close = Some(Rc::new(handler));
        self
    }

    /// Widest the panel gets.
    pub fn max_width(mut self, width: Pixels) -> Self {
        self.max_width = width;
        self
    }

    /// Lowest the panel gets.
    pub fn min_height(mut self, height: Pixels) -> Self {
        self.min_height = Some(height);
        self
    }

    /// Tallest the panel gets, 85% of the window by default.
    pub fn max_height(mut self, height: Pixels) -> Self {
        self.max_height = Some(height);
        self
    }

    /// Eases the height when the content changes size.
    pub fn animate_height(mut self) -> Self {
        self.animate_height = true;
        self
    }

    /// Drops the default top padding, as passing `className` does in the original.
    pub fn bare(mut self) -> Self {
        self.padding_top = px(0.);
        self
    }

    /// Replaces the backdrop color.
    pub fn backdrop(mut self, color: Hsla) -> Self {
        self.backdrop = Some(color);
        self
    }

    /// Raises the dialog above the default layer (`zIndex`).
    pub fn priority(mut self, priority: usize) -> Self {
        self.priority = priority;
        self
    }
}

impl Styled for Dialog {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl ParentElement for Dialog {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Dialog {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let layer = use_layer(self.id.clone(), window, cx);
        let close = self.on_close.clone();
        sync_layer(
            &layer,
            self.open
                .then(|| close.clone().unwrap_or_else(|| Rc::new(|_, _| {}))),
            cx,
        );
        if !self.open {
            return div().into_any_element();
        }

        let viewport = window.viewport_size();
        let colors = cx.colors().clone();
        let max_height = self.max_height.unwrap_or(viewport.height * 0.85);
        let shadow = theme::dialog_shadow();

        let content = div().flex().flex_col().min_h_0().children(self.children);
        let body: AnyElement = if self.animate_height {
            let height = window.use_keyed_state(
                ElementId::NamedChild(std::sync::Arc::new(self.id.clone()), "height".into()),
                cx,
                |_, _| Height::default(),
            );
            let (current, animating) = {
                let height = height.read(cx);
                let current = height.current();
                (current, current != height.to)
            };
            if animating {
                window.request_animation_frame();
            }
            let measure = canvas(
                move |bounds, window, cx| {
                    height.update(cx, |height, _| {
                        if height.retarget(bounds.size.height) {
                            window.request_animation_frame();
                        }
                    });
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_full();
            div()
                .flex_shrink_0()
                .overflow_hidden()
                .when(current > px(0.), |this| this.h(current))
                .child(div().relative().child(content).child(measure))
                .into_any_element()
        } else {
            content.into_any_element()
        };

        let mut panel = div()
            .id("dialog-panel")
            .occlude()
            .relative()
            .flex()
            .flex_col()
            .w_full()
            .max_w(self.max_width.min(viewport.width - px(32.)))
            .max_h(max_height)
            .overflow_hidden()
            .rounded(radius::PANEL)
            .bg(colors.surface_glass.opacity(1.).alpha(0.97))
            .text_color(colors.text_primary)
            .shadow(shadow)
            .pt(self.padding_top);
        if let Some(min_height) = self.min_height {
            panel = panel.min_h(min_height);
        }
        panel.style().refine(&self.style);

        let dismiss = close;
        let backdrop = div()
            .id("dialog-backdrop")
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .px(px(16.))
            .w(viewport.width)
            .h(viewport.height)
            .rounded(radius::ITEM)
            .bg(self.backdrop.unwrap_or(theme::black(0.15)))
            // a press on the backdrop must not move the focus behind the dialog
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(move |event, window, cx| {
                if let gpui::ClickEvent::Mouse(click) = event {
                    let moved = click.up.position - click.down.position;
                    if f32::from(moved.x).hypot(f32::from(moved.y)) > 6. {
                        return;
                    }
                    if let Some(close) = &dismiss {
                        close(window, cx);
                    }
                }
            })
            .child(panel.child(body).with_animation(
                "dialog-rise",
                Animation::new(Duration::from_millis(200)).with_easing(dialog_ease),
                |panel, t| panel.top(px(10. * (1. - t))),
            ))
            .with_animation(
                "dialog-fade",
                Animation::new(Duration::from_millis(200)),
                |backdrop, t| backdrop.opacity(t),
            );

        deferred(
            anchored()
                .position(point(px(0.), px(0.)))
                .child(div().id(self.id).child(backdrop)),
        )
        .with_priority(self.priority)
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::cubic_bezier;

    #[test]
    fn bezier_hits_the_ends_and_overshoots() {
        let linear = cubic_bezier(0., 0., 1., 1.);
        assert!((linear(0.5) - 0.5).abs() < 0.001);
        let back = cubic_bezier(0.34, 1.3, 0.64, 1.);
        assert_eq!(back(0.), 0.);
        assert_eq!(back(1.), 1.);
        assert!(back(0.7) > 1.);
    }
}
