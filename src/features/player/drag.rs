//! Press-and-drag over an element: the pointer capture the original's sliders use.

use gpui::{
    App, Bounds, DispatchPhase, ElementId, HitboxBehavior, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, RenderOnce, Styled as _, Window,
    canvas,
};

/// Where a drag is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragPhase {
    Start,
    Move,
    End,
}

/// A drag step: the phase, the pointer and the bounds of the surface.
pub type DragHandler = Box<dyn Fn(DragPhase, Point<Pixels>, Bounds<Pixels>, &mut Window, &mut App)>;

/// Runs on a double click.
type DoubleClick = Box<dyn Fn(&mut Window, &mut App)>;

/// Covers its (`relative`) parent and follows the pointer from a press on it until release,
/// wherever the pointer goes.
#[derive(IntoElement)]
pub struct DragSurface {
    id: ElementId,
    handler: DragHandler,
    double_click: Option<DoubleClick>,
}

impl DragSurface {
    pub fn new(
        id: impl Into<ElementId>,
        handler: impl Fn(DragPhase, Point<Pixels>, Bounds<Pixels>, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            handler: Box::new(handler),
            double_click: None,
        }
    }

    /// Runs instead of a drag on the second press of a double click.
    pub fn on_double_click(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.double_click = Some(Box::new(handler));
        self
    }
}

/// Where `x` falls across `bounds`, 0..1.
pub fn fraction_x(position: Point<Pixels>, bounds: Bounds<Pixels>) -> f32 {
    if bounds.size.width <= Pixels::ZERO {
        return 0.;
    }
    ((position.x - bounds.left()) / bounds.size.width).clamp(0., 1.)
}

/// Height of `position` above the bottom of `bounds`, 0..1.
pub fn fraction_up(position: Point<Pixels>, bounds: Bounds<Pixels>) -> f32 {
    if bounds.size.height <= Pixels::ZERO {
        return 0.;
    }
    ((bounds.bottom() - position.y) / bounds.size.height).clamp(0., 1.)
}

impl RenderOnce for DragSurface {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let dragging = window.use_keyed_state(self.id, cx, |_, _| false);
        let handler = std::rc::Rc::new(self.handler);
        let double_click = self.double_click.map(std::rc::Rc::new);
        canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |bounds, hitbox, window, _| {
                let (state, run) = (dragging.clone(), handler.clone());
                let double_click = double_click.clone();
                window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                    if phase != DispatchPhase::Bubble
                        || event.button != MouseButton::Left
                        || !hitbox.is_hovered(window)
                    {
                        return;
                    }
                    cx.stop_propagation();
                    window.prevent_default();
                    if event.click_count == 2
                        && let Some(double_click) = &double_click
                    {
                        double_click(window, cx);
                        return;
                    }
                    state.update(cx, |dragging, cx| {
                        *dragging = true;
                        cx.notify();
                    });
                    run(DragPhase::Start, event.position, bounds, window, cx);
                });
                let (state, run) = (dragging.clone(), handler.clone());
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase != DispatchPhase::Capture || !*state.read(cx) {
                        return;
                    }
                    if event.pressed_button == Some(MouseButton::Left) {
                        run(DragPhase::Move, event.position, bounds, window, cx);
                    } else {
                        // released outside the window
                        state.update(cx, |dragging, cx| {
                            *dragging = false;
                            cx.notify();
                        });
                        run(DragPhase::End, event.position, bounds, window, cx);
                    }
                });
                let (state, run) = (dragging.clone(), handler.clone());
                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                    if phase != DispatchPhase::Capture
                        || event.button != MouseButton::Left
                        || !*state.read(cx)
                    {
                        return;
                    }
                    state.update(cx, |dragging, cx| {
                        *dragging = false;
                        cx.notify();
                    });
                    run(DragPhase::End, event.position, bounds, window, cx);
                });
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }
}
