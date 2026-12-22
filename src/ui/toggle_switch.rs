//! Port of `ToggleSwitch.tsx`: a 38x22 switch whose knob springs across and stretches on press.

use std::rc::Rc;

use gpui::{
    AnimationExt, App, ElementId, IntoElement, RenderOnce, SharedString, SpringAnimation,
    SpringConfig, Window, div, prelude::*, px,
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
        let group: SharedString = "toggle".into();
        // light: the deeper pistachio under a white knob; dark: the pale one under a dark knob
        let track = match (checked, dark) {
            (true, false) => colors.accent_brand_text,
            (true, true) => colors.accent_brand,
            (false, false) => theme::black(0.1),
            (false, true) => theme::white(0.1),
        };
        let hover = match (checked, dark) {
            (true, _) => track.opacity(0.9),
            (false, false) => theme::black(0.14),
            (false, true) => theme::white(0.14),
        };
        let knob = match (checked, dark) {
            (true, true) => colors.btn_primary_text,
            (false, true) => theme::white(0.5),
            _ => theme::white(1.),
        };
        let shadow = match (checked, dark) {
            (true, _) => theme::shadow(1., 3., 0.2),
            (false, false) => theme::shadow(1., 2., 0.12),
            (false, true) => Vec::new(),
        };
        let left = px(if checked { 18. } else { 2. });

        let thumb = div()
            .id("toggle-thumb")
            .absolute()
            .top(px(2.))
            .h(px(18.))
            .w(px(18.))
            .rounded(radius::FULL)
            .bg(knob)
            .shadow(shadow)
            .when(!disabled, |thumb| {
                thumb.group_active(group.clone(), move |s| {
                    if checked {
                        s.w(px(22.)).ml(px(-4.))
                    } else {
                        s.w(px(22.))
                    }
                })
            })
            .with_spring(
                "toggle-knob",
                // stands in for cubic-bezier(0.34, 1.3, 0.64, 1) over 300ms
                SpringAnimation::new(SpringConfig::new(420., 30., 1.)).to(left),
                |thumb, left| thumb.left(left),
            );

        let on_change = self.on_change;
        div()
            .id(self.id)
            .group(group)
            .relative()
            .flex_shrink_0()
            .w(px(38.))
            .h(px(22.))
            .rounded(radius::FULL)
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
                px(11.),
                colors.text_primary.opacity(0.25),
            ))
    }
}
