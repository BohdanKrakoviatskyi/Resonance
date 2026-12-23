//! The shell both square release cards share: cover, two text lines and the right-click menu.

use gpui::{
    App, ClickEvent, ElementId, FontWeight, InteractiveElement as _, IntoElement, MouseButton,
    MouseDownEvent, ParentElement as _, Pixels, Point, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, px,
};

use crate::{
    theme::{ActiveTheme as _, radius, text},
    ui::{CoverImage, DropdownMenu, MenuItem},
};

#[derive(Default)]
struct ContextMenu {
    at: Option<Point<Pixels>>,
}

/// The 3px separator of a facts line.
pub(super) fn dot(cx: &App) -> gpui::Div {
    div()
        .flex_none()
        .size(px(3.))
        .rounded_full()
        .bg(cx.colors().text_tertiary.opacity(0.4))
}

pub(super) struct CardParts {
    pub id: ElementId,
    pub title: SharedString,
    pub cover_url: SharedString,
    pub facts: Vec<gpui::AnyElement>,
    pub menu_items: Vec<MenuItem>,
}

pub(super) fn square_card(
    parts: CardParts,
    on_press: impl Fn(&mut Window, &mut App) + 'static,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let CardParts {
        id,
        title,
        cover_url,
        facts,
        menu_items,
    } = parts;
    let menu = window.use_keyed_state(id.clone(), cx, |_, _| ContextMenu::default());
    let at = menu.read(cx).at;
    let has_menu = !menu_items.is_empty();
    let group = SharedString::from(format!("release-card-{id}"));
    let colors = cx.colors().clone();
    let ink = colors.text_primary;

    let cover = div()
        .relative()
        .w_full()
        .aspect_square()
        .overflow_hidden()
        .rounded(radius::CONTROL)
        .bg(colors.fill_hover)
        .when(!cover_url.is_empty(), |cover| {
            cover
                .child(
                    CoverImage::new(cover_url)
                        .display_size(px(180.))
                        .radius(radius::CONTROL),
                )
                // stands in for `brightness-[1.15]`
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(radius::CONTROL)
                        .group_hover(group.clone(), |overlay| overlay.bg(ink.opacity(0.14))),
                )
        });

    let card = div()
        .id(id)
        .group(group)
        .w_full()
        .flex()
        .flex_col()
        .gap(px(8.))
        .cursor_pointer()
        .child(cover)
        .child(
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .child(
                    div()
                        .truncate()
                        .text_size(text::LABEL)
                        .font_weight(FontWeight::SEMIBOLD)
                        .line_height(px(21.))
                        .text_color(colors.text_primary)
                        .child(title),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(5.))
                        .min_w_0()
                        .overflow_hidden()
                        .h(px(19.5))
                        .text_size(text::BODY)
                        .line_height(px(19.5))
                        .text_color(colors.text_tertiary)
                        .children(facts),
                ),
        )
        .on_mouse_down(MouseButton::Left, move |_, window, cx| on_press(window, cx))
        .on_click(on_click);

    let open = menu.clone();
    div()
        .relative()
        .w_full()
        .min_w_0()
        .when(has_menu, |root| {
            root.on_mouse_down(
                MouseButton::Right,
                move |event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    window.prevent_default();
                    let at = event.position;
                    open.update(cx, |menu, cx| {
                        menu.at = Some(at);
                        cx.notify();
                    });
                },
            )
        })
        .child(card)
        .when(has_menu, |root| {
            root.child(
                div().absolute().child(
                    DropdownMenu::new("card-menu")
                        .items(menu_items)
                        .open(at.is_some())
                        .position(at)
                        .on_open_change(move |open, _, cx| {
                            if !open {
                                menu.update(cx, |menu, cx| {
                                    menu.at = None;
                                    cx.notify();
                                });
                            }
                        }),
                ),
            )
        })
}
