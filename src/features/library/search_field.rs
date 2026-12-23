//! The 220px glass search field of the library controls and of `TrackSearch.tsx`.

use gpui::{
    App, Div, ElementId, Entity, Focusable as _, Hsla, InteractiveElement as _, ParentElement as _,
    Pixels, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _, px, svg,
};

use crate::{
    theme::{ActiveTheme as _, text},
    ui::TextInput,
};

/// `clear` is shown while the field has text; `count` stands before it.
pub(super) fn search_field(
    id: impl Into<ElementId>,
    input: &Entity<TextInput>,
    background: Hsla,
    count: Option<SharedString>,
    clear: (&'static str, Pixels),
    on_clear: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> Stateful<Div> {
    let colors = cx.colors();
    let has_text = !input.read(cx).text().trim().is_empty();
    let focus = input.read(cx).focus_handle(cx);
    let primary = colors.text_primary;
    div()
        .id(id.into())
        .flex()
        .flex_none()
        .h(px(40.))
        .w(px(220.))
        .items_center()
        .gap(px(8.))
        .rounded(crate::theme::radius::CONTROL)
        .px(px(10.))
        .bg(background)
        .cursor_text()
        .on_click(move |_, window, cx| window.focus(&focus, cx))
        .child(
            svg()
                .path("icons/mingcute/search2-line.svg")
                .size(px(16.))
                .flex_none()
                .text_color(colors.text_secondary),
        )
        .child(
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .h(px(40.))
                .items_center()
                .text_size(text::LABEL)
                .line_height(px(20.))
                .text_color(primary)
                .child(input.clone()),
        )
        .children(count.map(|count| {
            div()
                .flex_none()
                .text_size(text::CAPTION)
                .text_color(colors.text_tertiary)
                .child(count)
        }))
        .when(has_text, |field| {
            field.child(
                div()
                    .id("search-clear")
                    .group("search-clear")
                    .mr(px(-2.))
                    .flex_none()
                    .cursor_pointer()
                    .child(
                        svg()
                            .path(clear.0)
                            .size(clear.1)
                            .text_color(colors.text_tertiary)
                            .group_hover("search-clear", move |s| s.text_color(primary)),
                    )
                    .on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        on_clear(window, cx);
                    }),
            )
        })
}
