//! `shared/hooks/useWindowDrag.ts`: empty areas at the top of the window move it, and a double
//! click maximizes.

use gpui::{
    App, Div, ElementId, InteractiveElement as _, MouseButton, Pixels, Point, Stateful, Window,
    WindowControlArea, div, px,
};

use super::window_controls::{system_handles_controls, toggle_maximize};

/// Pointer travel before the window starts to move.
const THRESHOLD: Pixels = px(5.);

/// An element that drags the window. Buttons inside it must stop the press from reaching it.
pub(super) fn drag_area(
    id: impl Into<ElementId>,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let id: ElementId = id.into();
    let press = window.use_keyed_state(id.clone(), cx, |_, _| None::<Point<Pixels>>);
    let (down, moved, up, out) = (press.clone(), press.clone(), press.clone(), press);
    div()
        .id(id)
        .window_control_area(WindowControlArea::Drag)
        .on_mouse_down(MouseButton::Left, move |event, window, cx| {
            if system_handles_controls(window) {
                return;
            }
            if event.click_count == 2 {
                down.update(cx, |press, _| *press = None);
                toggle_maximize(window);
            } else {
                down.update(cx, |press, _| *press = Some(event.position));
            }
        })
        .on_mouse_move(move |event, window, cx| {
            let Some(from) = *moved.read(cx) else { return };
            let delta = event.position - from;
            if delta.x.abs() >= THRESHOLD || delta.y.abs() >= THRESHOLD {
                moved.update(cx, |press, _| *press = None);
                window.start_window_move();
            }
        })
        .on_mouse_up(MouseButton::Left, move |_, _, cx| {
            up.update(cx, |press, _| *press = None);
        })
        .on_mouse_up_out(MouseButton::Left, move |_, _, cx| {
            out.update(cx, |press, _| *press = None);
        })
}
