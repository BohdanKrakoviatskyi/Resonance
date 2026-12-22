//! `widgets/header`: history arrows on the left, the window controls on the right.

use gpui::{
    Context, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
    prelude::FluentBuilder as _, px, svg,
};

use super::{
    drag::drag_area,
    window_controls::{uses_native_controls, window_control_buttons},
};
use crate::{
    i18n::t,
    router::Router,
    theme::{ActiveTheme as _, radius},
    ui::{TOOLTIP_DELAY, tooltip},
};

/// The 28px strip above the page.
pub struct Header {
    _router: Subscription,
}

impl Header {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let router = Router::global(cx);
        Self {
            _router: cx.observe(&router, |_, _, cx| cx.notify()),
        }
    }
}

/// One history arrow.
fn arrow(
    id: &'static str,
    icon: &'static str,
    label: &str,
    enabled: bool,
    cx: &gpui::App,
) -> gpui::Stateful<gpui::Div> {
    let ink = cx.colors().text_primary;
    let hover = cx.colors().fill_hover;
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(26.))
        .rounded(radius::CONTROL)
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .map(|button| {
            if enabled {
                button
                    .opacity(0.7)
                    .cursor_pointer()
                    .hover(move |s| s.opacity(1.).bg(hover))
                    .tooltip(tooltip(t(label)))
                    .tooltip_show_delay(TOOLTIP_DELAY)
            } else {
                button.opacity(0.25)
            }
        })
        .child(svg().path(icon).size(px(18.)).text_color(ink))
}

impl Render for Header {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let router = Router::global(cx);
        let (back, forward) = {
            let router = router.read(cx);
            (router.can_go_back(), router.can_go_forward())
        };
        let history = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.))
            .ml(px(8.))
            .child(
                arrow(
                    "history-back",
                    "icons/mingcute/left-line.svg",
                    "common.back",
                    back,
                    cx,
                )
                .when(back, |b| {
                    b.on_click(|_, _, cx| {
                        Router::global(cx).update(cx, |router, cx| router.back(cx));
                    })
                }),
            )
            .child(
                arrow(
                    "history-forward",
                    "icons/mingcute/right-line.svg",
                    "common.forward",
                    forward,
                    cx,
                )
                .when(forward, |b| {
                    b.on_click(|_, _, cx| {
                        Router::global(cx).update(cx, |router, cx| router.forward(cx));
                    })
                }),
            );
        let controls = (!uses_native_controls(window)).then(|| {
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .children(window_control_buttons(false, window, cx))
        });
        drag_area("app-header", window, cx)
            .flex()
            .items_center()
            .justify_between()
            .w_full()
            .h(px(28.))
            .child(history)
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .mr(px(6.))
                    .children(controls),
            )
    }
}
