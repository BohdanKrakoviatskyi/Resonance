//! `widgets/header`: the names of the pages, history arrows and the window controls.

use gpui::{
    Context, FontWeight, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    Render, StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
    prelude::FluentBuilder as _, px, svg,
};

use super::{
    drag::drag_area,
    window_controls::{uses_native_controls, window_control_buttons},
};
use crate::{
    i18n::t,
    router::{Route, Router, navigate},
    state::Modals,
    theme::{ActiveTheme as _, layout},
    ui::{TOOLTIP_DELAY, tooltip},
};

/// The strip above the page.
pub struct Header {
    _subscriptions: [Subscription; 2],
}

impl Header {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let router = Router::global(cx);
        let modals = Modals::global(cx);
        Self {
            _subscriptions: [
                cx.observe(&router, |_, _, cx| cx.notify()),
                cx.observe(&modals, |_, _, cx| cx.notify()),
            ],
        }
    }
}

/// The name of a page; the current one is set heavy, in full ink.
fn word(id: &'static str, label: &str, active: bool, cx: &gpui::App) -> gpui::Stateful<gpui::Div> {
    let colors = cx.colors();
    let ink = colors.text_primary;
    div()
        .id(id)
        .flex_none()
        .py(px(8.))
        .cursor_pointer()
        .text_size(px(17.))
        .line_height(px(22.))
        .font_weight(if active {
            FontWeight::EXTRA_BOLD
        } else {
            FontWeight::SEMIBOLD
        })
        .text_color(if active { ink } else { colors.text_tertiary })
        .hover(move |s| s.text_color(ink))
        .on_mouse_down(MouseButton::Left, |_, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
        })
        .child(t(label))
}

fn words(cx: &gpui::App) -> impl IntoElement + use<> {
    let (search, settings) = {
        let modals = Modals::global(cx).read(cx);
        (modals.search_open, modals.settings_open)
    };
    // one name is marked at a time: search and settings lie over the page
    let covered = search || settings;
    let route = Router::global(cx).read(cx).current();
    let home = *route == Route::Home;
    let library = matches!(
        route,
        Route::Library
            | Route::Playlist { .. }
            | Route::LocalTracks
            | Route::CachedTracks
            | Route::SavedLikes
    );
    div()
        .flex()
        .flex_none()
        .gap(px(24.))
        .child(
            word("nav-home", "common.sidebar.home", home && !covered, cx)
                .on_click(|_, _, cx| navigate(Route::Home, cx)),
        )
        .child(
            word("nav-search", "common.sidebar.search", search, cx).on_click(|_, _, cx| {
                Modals::global(cx).update(cx, |modals, cx| modals.toggle_search(cx));
            }),
        )
        .child(
            word(
                "nav-library",
                "common.sidebar.library",
                library && !covered,
                cx,
            )
            .on_click(|_, _, cx| navigate(Route::Library, cx)),
        )
        .child(
            word("nav-settings", "common.sidebar.settings", settings, cx).on_click(|_, _, cx| {
                Modals::global(cx).update(cx, |modals, cx| modals.toggle_settings(cx));
            }),
        )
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
        .size(px(32.))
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
            .gap(px(2.))
            .ml_auto()
            .mr(px(16.))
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
                .gap(px(6.))
                .children(window_control_buttons(window, cx))
        });
        drag_area("app-header", window, cx)
            .flex()
            .items_center()
            .w_full()
            .h(layout::HEADER)
            .pl(layout::PAGE_EDGE)
            .pr(px(14.))
            .child(words(cx))
            .child(history)
            .children(controls)
    }
}
