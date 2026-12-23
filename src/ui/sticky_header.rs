//! `StickyHeader.tsx`. GPUI has no `position: sticky`: place it over the scroll container as
//! its sibling inside a `relative` box.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, AnyElement, App, ClickEvent, ElementId, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, px,
    svg,
};

use crate::{
    i18n::t,
    router::{Route, Router},
    theme::{ActiveTheme as _, radius, text},
    util::ease::cubic_bezier,
};

type OnBack = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// A 56px strip at the top of a page: back, and the page's name once scrolled.
#[derive(IntoElement)]
pub struct StickyHeader {
    id: ElementId,
    scrolled: bool,
    title: Option<SharedString>,
    thumbnail: Option<AnyElement>,
    show_back: bool,
    on_back: Option<OnBack>,
    right: Vec<AnyElement>,
    fallback: Route,
}

impl StickyHeader {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            scrolled: false,
            title: None,
            thumbnail: None,
            show_back: true,
            on_back: None,
            right: Vec::new(),
            fallback: Route::Library,
        }
    }

    /// Whether the name pill is shown.
    pub fn scrolled(mut self, scrolled: bool) -> Self {
        self.scrolled = scrolled;
        self
    }

    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn thumbnail(mut self, thumbnail: impl IntoElement) -> Self {
        self.thumbnail = Some(thumbnail.into_any_element());
        self
    }

    pub fn show_back(mut self, show: bool) -> Self {
        self.show_back = show;
        self
    }

    /// Replaces the default of going back in history.
    pub fn on_back(
        mut self,
        on_back: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_back = Some(Box::new(on_back));
        self
    }

    pub fn right(mut self, element: impl IntoElement) -> Self {
        self.right.push(element.into_any_element());
        self
    }

    /// Where back goes when there is no history.
    pub fn fallback_route(mut self, route: Route) -> Self {
        self.fallback = route;
        self
    }
}

#[derive(Default)]
struct PillState {
    scrolled: bool,
    changes: usize,
}

impl RenderOnce for StickyHeader {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.colors().clone();
        let scrolled = self.scrolled;
        let state = window.use_keyed_state(self.id.clone(), cx, |_, _| PillState {
            scrolled,
            changes: 0,
        });
        if state.read(cx).scrolled != scrolled {
            state.update(cx, |state, _| {
                state.scrolled = scrolled;
                state.changes += 1;
            });
        }
        let changes = state.read(cx).changes;
        let max_width = (window.viewport_size().width - px(510.)).max(px(0.));

        let back = self.show_back.then(|| {
            let on_back = self.on_back;
            let fallback = self.fallback;
            div()
                .id("sticky-back")
                .group("sticky-back")
                .flex()
                .flex_none()
                .items_center()
                .h(px(32.))
                .px(px(10.))
                .gap(px(6.))
                .rounded(radius::CONTROL)
                .bg(colors.bg_panel)
                .text_size(text::BODY)
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors.text_primary)
                .cursor_pointer()
                .block_mouse_except_scroll()
                .child(
                    div()
                        .relative()
                        .group_hover("sticky-back", |style| style.left(px(-2.)))
                        .child(
                            svg()
                                .path("icons/mingcute/arrow-left-line.svg")
                                .size(px(16.))
                                .text_color(colors.text_primary),
                        ),
                )
                .child(
                    div()
                        .relative()
                        .left(px(-1.5))
                        .top(px(1.))
                        .child(t("common.back")),
                )
                .on_click(move |event, window, cx| {
                    if let Some(on_back) = &on_back {
                        on_back(event, window, cx);
                        return;
                    }
                    let router = Router::global(cx);
                    let can_go_back = router.read(cx).can_go_back();
                    router.update(cx, |router, cx| {
                        if can_go_back {
                            router.back(cx);
                        } else {
                            router.push(fallback.clone(), cx);
                        }
                    });
                })
        });

        let pill = (self.thumbnail.is_some() || self.title.is_some()).then(|| {
            let pill = div()
                .relative()
                .flex()
                .items_center()
                .gap(px(8.))
                .h(px(32.))
                .pl(px(4.))
                .pr(px(12.))
                .rounded(radius::CONTROL)
                .min_w_0()
                .max_w(max_width)
                .bg(colors.bg_panel)
                .when(scrolled, |pill| pill.block_mouse_except_scroll())
                .children(self.thumbnail)
                .children(self.title.map(|title| {
                    div()
                        .min_w_0()
                        .truncate()
                        .text_size(text::BODY)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.text_primary)
                        .child(title)
                }));
            let place = move |pill: gpui::Div, shown: f32| {
                pill.opacity(shown).left(px(-10. * (1. - shown)))
            };
            let target = if scrolled { 1. } else { 0. };
            if changes == 0 {
                place(pill, target).into_any_element()
            } else {
                pill.with_animation(
                    ("sticky-pill", changes),
                    Animation::new(Duration::from_millis(200))
                        .with_easing(cubic_bezier(0., 0., 0.2, 1.)),
                    move |pill, delta| place(pill, if scrolled { delta } else { 1. - delta }),
                )
                .into_any_element()
            }
        });

        div()
            .absolute()
            .top_0()
            .left_0()
            .w_full()
            .h(px(56.))
            .flex()
            .items_center()
            .justify_between()
            .px(px(32.))
            .min_w_0()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .min_w_0()
                    .children(back)
                    .children(pill),
            )
            .when(!self.right.is_empty(), |header| {
                header.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .block_mouse_except_scroll()
                        .children(self.right),
                )
            })
    }
}
