//! Port of `HomePageSkeleton.tsx`.

use gpui::{ElementId, IntoElement, ParentElement as _, Styled as _, Window, div, px, relative};

use crate::{
    theme::{layout, radius},
    ui::Skeleton,
};

const TITLE_WIDTHS: [f32; 7] = [0.78, 0.88, 0.68, 0.82, 0.72, 0.85, 0.64];
const ARTIST_WIDTHS: [f32; 7] = [0.52, 0.44, 0.60, 0.48, 0.56, 0.40, 0.50];

struct Section {
    name: &'static str,
    margin_top: f32,
    title: (f32, f32),
    icon: bool,
}

fn section(section: Section, window: &Window, cx: &gpui::App) -> impl IntoElement {
    use crate::theme::ActiveTheme as _;
    let name = section.name;
    let block =
        move |part: usize| Skeleton::new().id(ElementId::NamedInteger(name.into(), part as u64));
    let (width, height) = section.title;
    let (_, side) = layout::cards(window.viewport_size());
    let cards = (0..7).map(|i| {
        div()
            .flex_none()
            .w(side)
            .child(
                div()
                    .size(side)
                    .rounded(radius::CONTROL)
                    .bg(cx.colors().border_alpha_14)
                    .child(block(i * 3 + 2).size_full().rounded(radius::CONTROL)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .mt(px(8.))
                    .gap(px(6.))
                    .child(
                        block(i * 3 + 3)
                            .h(px(14.))
                            .w(relative(TITLE_WIDTHS[i]))
                            .rounded(radius::XS),
                    )
                    .child(
                        block(i * 3 + 4)
                            .h(px(12.))
                            .w(relative(ARTIST_WIDTHS[i]))
                            .rounded(radius::XS),
                    ),
            )
    });
    div()
        .flex()
        .flex_col()
        .child(
            div()
                .mt(px(section.margin_top))
                .px(layout::PAGE_EDGE)
                .flex()
                .items_center()
                .gap(px(12.))
                .children(
                    section
                        .icon
                        .then(|| block(0).flex_none().size(px(32.)).rounded(radius::LG)),
                )
                .child(
                    block(1)
                        .h(px(height))
                        .w(px(width))
                        .rounded(crate::theme::radius::CONTROL),
                ),
        )
        .child(
            div()
                .flex()
                .gap(layout::CARD_GAP)
                .px(layout::PAGE_EDGE)
                .mt(px(12.))
                .pb(px(2.))
                .overflow_hidden()
                .children(cards),
        )
}

/// The row of mixes while they are being built.
pub fn mixes_skeleton(window: &Window, cx: &gpui::App) -> impl IntoElement {
    section(
        Section {
            name: "home-skeleton-mixes",
            margin_top: 30.,
            title: (190., 26.),
            icon: false,
        },
        window,
        cx,
    )
}

/// The whole page while the shelves load.
pub fn home_page_skeleton(window: &Window, cx: &gpui::App) -> impl IntoElement {
    let shelf = |name, width| {
        section(
            Section {
                name,
                margin_top: 22.,
                title: (width, 24.),
                icon: false,
            },
            window,
            cx,
        )
    };
    div()
        .w_full()
        .pb(px(16.))
        .overflow_hidden()
        .child(mixes_skeleton(window, cx))
        .child(shelf("home-skeleton-first", 170.))
        .child(shelf("home-skeleton-second", 210.))
}
