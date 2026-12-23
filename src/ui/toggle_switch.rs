//! A 40x22 switch: a square in a box, both reversed out while the switch is on.

use std::rc::Rc;

use gpui::{
    AnimationExt, App, ElementId, IntoElement, RenderOnce, SpringAnimation, SpringConfig, Window,
    div, prelude::*, px,
};

use super::{control_focus, focus_ring};
use crate::theme::{ActiveTheme, radius};

type ChangeHandler = Rc<dyn Fn(bool, &mut Window, &mut App)>;

/// An on/off switch.
#[derive(IntoElement)]
pub struct ToggleSwitch {
    id: ElementId,
    checked: bool,
    disabled: bool,
    on_change: Option<ChangeHandler>,
}

impl ToggleSwitch {
    /// A switch in the given position.
    pub fn new(id: impl Into<ElementId>, checked: bool) -> Self {
        Self {
            id: id.into(),
            checked,
            disabled: false,
            on_change: None,
        }
    }

    /// Dims the switch and ignores the pointer.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Receives the new position on click.
    pub fn on_change(mut self, handler: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for ToggleSwitch {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let focus = control_focus(&self.id, window, cx);
        let colors = cx.colors();
        let checked = self.checked;
        let disabled = self.disabled;
        let (track, hover, mark) = if checked {
            let ink = colors.btn_primary_bg;
            (ink, ink.opacity(0.86), colors.btn_primary_text)
        } else {
            (colors.fill_hover, colors.fill_strong, colors.text_secondary)
        };
        let left = px(if checked { 22. } else { 4. });

        let thumb = div()
            .id("toggle-thumb")
            .absolute()
            .top(px(4.))
            .h(px(14.))
            .w(px(14.))
            .bg(mark)
            .with_spring(
                "toggle-knob",
                // settles without a bounce
                SpringAnimation::new(SpringConfig::new(420., 41., 1.)).to(left),
                |thumb, left| thumb.left(left),
            );

        let on_change = self.on_change;
        div()
            .id(self.id)
            .relative()
            .flex_shrink_0()
            .w(px(40.))
            .h(px(22.))
            .rounded(radius::CONTROL)
            .bg(track)
            .map(|switch| {
                if disabled {
                    switch.opacity(0.4)
                } else {
                    switch
                        .cursor_pointer()
                        .track_focus(&focus)
                        .on_mouse_down(gpui::MouseButton::Left, |_, window, _| {
                            window.prevent_default()
                        })
                        .hover(move |s| s.bg(hover))
                        .on_click(move |_, window, cx| {
                            if let Some(on_change) = &on_change {
                                on_change(!checked, window, cx);
                            }
                        })
                }
            })
            .child(thumb)
            .children(focus_ring(
                &focus,
                window,
                radius::CONTROL,
                colors.text_primary.opacity(0.9),
            ))
    }
}
