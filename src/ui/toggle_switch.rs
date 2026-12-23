//! A 40x22 slide switch: a ribbed cap in a slot that is lit while the switch is on.

use std::rc::Rc;

use gpui::{
    AnimationExt, App, ElementId, IntoElement, RenderOnce, SpringAnimation, SpringConfig, Window,
    div, prelude::*, px,
};

use super::{control_focus, focus_ring};
use crate::theme::{self, ActiveTheme, radius};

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
        let dark = cx.theme().is_dark;
        let colors = cx.colors();
        let checked = self.checked;
        let disabled = self.disabled;
        // the slot is lit in the accent
        let track = match (checked, dark) {
            (true, false) => colors.accent_brand_text,
            (true, true) => colors.accent_brand,
            (false, false) => theme::black(0.18),
            (false, true) => theme::black(0.45),
        };
        let hover = match (checked, dark) {
            (true, _) => track.opacity(0.9),
            (false, false) => theme::black(0.24),
            (false, true) => theme::black(0.3),
        };
        let left = px(if checked { 20. } else { 2. });

        let thumb = div()
            .id("toggle-thumb")
            .absolute()
            .top(px(2.))
            .h(px(18.))
            .w(px(18.))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(2.))
            .rounded(radius::XS)
            .bg(theme::key_face(dark))
            .shadow(theme::key_shadow(dark))
            .children((0..3).map(|_| {
                div()
                    .w(px(1.))
                    .h(px(8.))
                    .bg(colors.text_primary.opacity(0.4))
            }))
            .with_spring(
                "toggle-knob",
                // stands in for cubic-bezier(0.34, 1.3, 0.64, 1) over 300ms
                SpringAnimation::new(SpringConfig::new(420., 30., 1.)).to(left),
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
                colors.text_primary.opacity(0.25),
            ))
    }
}
