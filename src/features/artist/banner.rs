//! `ArtistBanner.tsx`: the name and the actions on the bare ground, and beside them the artist's
//! photograph printed in the two inks, out to the edge of the page.

use gpui::{
    AnyElement, App, Div, ParentElement as _, SharedString, Styled as _, Window, div,
    prelude::FluentBuilder as _, px, relative,
};

use crate::{
    theme::{ActiveTheme as _, layout},
    ui::InkPrint,
};

/// Height of the photograph.
pub const HEIGHT: f32 = 380.;
/// The share of the page the photograph takes.
pub const PHOTO: f32 = 0.46;

pub struct ArtistBanner {
    pub image_url: Option<SharedString>,
    pub title: AnyElement,
    pub subtitle: Option<AnyElement>,
    pub actions: AnyElement,
    /// The latest release, cut into the photograph's corner.
    pub aside: Option<AnyElement>,
}

impl ArtistBanner {
    pub fn render(self, window: &mut Window, cx: &mut App) -> Div {
        let ground = cx.colors().bg_primary;
        let wide = window.viewport_size().width >= px(1180.);
        let photo = self.image_url.map(|url| {
            let id = format!("artist-photo-{url}");
            div()
                .relative()
                .flex_none()
                .w(relative(PHOTO))
                .h_full()
                .child(InkPrint::new(id, url, 1200))
                .children(self.aside.filter(|_| wide).map(|aside| {
                    div()
                        .absolute()
                        .left_0()
                        .bottom_0()
                        .w(px(300.))
                        .max_w_full()
                        .bg(ground)
                        .child(aside)
                }))
        });
        let column = div()
            .flex()
            .flex_col()
            .justify_end()
            .flex_1()
            .min_w_0()
            .px(layout::PAGE_EDGE)
            .pb(px(12.))
            .child(div().min_w_0().child(self.title))
            .children(
                self.subtitle
                    .map(|subtitle| div().mt(px(12.)).min_w_0().child(subtitle)),
            )
            .child(
                div()
                    .mt(px(24.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(self.actions),
            );
        div()
            .flex()
            .flex_none()
            .w_full()
            .min_w_0()
            .map(|banner| match photo.is_some() {
                true => banner.h(px(HEIGHT)),
                false => banner.pt(px(64.)),
            })
            .child(column)
            .children(photo)
    }
}
