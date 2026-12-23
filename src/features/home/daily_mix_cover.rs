//! The cover of a mix: the picture over a plate in its color, with the mix's number and the
//! needle standing at that number.

use std::sync::Arc;

use gpui::{
    App, Asset, Bounds, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderImage, RenderOnce, SharedString, Styled, StyledImage as _, Window, canvas, div, fill,
    img, point, px, size,
};
use image::imageops::FilterType;

use super::fluid_colors::{self, FluidColors};
use crate::{
    i18n,
    theme::{self, ActiveTheme as _, font, radius},
    ui::paint_needle,
    util::{
        blur,
        color::{hsl_to_rgb, rgb_alpha, rgb_to_hsl},
        cover,
    },
};

const SIDE: u32 = 175;
/// Device pixels per logical one.
const SCALE: u32 = 2;
/// Marks on the plate; the needle stands at the mix's number.
const MARKS: usize = 16;

#[derive(Clone)]
struct Art {
    picture: Arc<RenderImage>,
    colors: FluidColors,
}

enum MixArt {}

impl Asset for MixArt {
    type Source = SharedString;
    type Output = Option<Art>;

    fn load(url: SharedString, _: &mut App) -> impl Future<Output = Self::Output> + Send + 'static {
        async move {
            let source = cover::sized(&url, SIDE * SCALE);
            let work = async {
                let image = blur::load_image(source).await?;
                blur::blocking(move || Art {
                    colors: fluid_colors::extract(&image),
                    picture: blur::render_image(
                        image
                            .resize_to_fill(SIDE * SCALE, SIDE * SCALE, FilterType::Triangle)
                            .to_rgba8(),
                    ),
                })
                .await
            };
            work.await
                .inspect_err(|error: &anyhow::Error| log::warn!("mix cover: {error}"))
                .ok()
        }
    }
}

/// The 175px square of a mix card.
#[derive(IntoElement)]
pub struct DailyMixCover {
    url: SharedString,
    number: SharedString,
    group: SharedString,
}

impl DailyMixCover {
    /// `group` is the hover group of the card.
    pub fn new(
        url: impl Into<SharedString>,
        number: impl Into<SharedString>,
        group: impl Into<SharedString>,
    ) -> Self {
        Self {
            url: url.into(),
            number: number.into(),
            group: group.into(),
        }
    }
}

impl RenderOnce for DailyMixCover {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let art = if self.url.is_empty() {
            None
        } else {
            window.use_asset::<MixArt>(&self.url, cx).flatten()
        };
        let colors = art.as_ref().map_or(fluid_colors::DEFAULT, |art| art.colors);
        let side = px(SIDE as f32);
        let layer = || {
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .rounded(radius::CONTROL)
        };
        let label = if i18n::locale() == "ru" {
            "МИКС"
        } else {
            "MIX"
        };
        let place = self.number.parse::<usize>().unwrap_or(1).min(MARKS);
        let marks = canvas(
            |_, _, _| (),
            move |bounds, (), window, _| {
                let gap = bounds.size.width / MARKS as f32;
                for index in 0..=MARKS {
                    let x = bounds.left() + gap * index as f32;
                    let height = px(if index % 4 == 0 { 9. } else { 5. });
                    window.paint_quad(fill(
                        Bounds::new(point(x, bounds.bottom() - height), size(px(1.), height)),
                        theme::white(0.6),
                    ));
                }
                let x = bounds.left() + gap * place as f32;
                paint_needle(x, bounds.top(), bounds.bottom(), 0.6, window);
            },
        )
        .flex_1()
        .h(px(20.));

        div()
            .relative()
            .flex_none()
            .size(side)
            .rounded(radius::CONTROL)
            .children(match art {
                Some(art) => vec![
                    img(art.picture)
                        .size(side)
                        .rounded(radius::CONTROL)
                        .object_fit(gpui::ObjectFit::Cover)
                        .into_any_element(),
                    layer()
                        .group_hover(self.group, |style| style.bg(theme::white(0.1)))
                        .into_any_element(),
                ],
                None => vec![layer().bg(cx.colors().border_alpha_14).into_any_element()],
            })
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .h(px(46.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .pl(px(10.))
                    .pr(px(12.))
                    .rounded_b(radius::CONTROL)
                    .bg(rgb_alpha(plate(colors.color1), 1.))
                    .font_family(font::DISPLAY)
                    .font_weight(FontWeight::EXTRA_BOLD)
                    .text_color(theme::white(1.))
                    .child(
                        div()
                            .text_size(px(38.))
                            .line_height(px(40.))
                            .child(self.number),
                    )
                    .child(
                        div()
                            .mr(px(6.))
                            .text_size(px(20.))
                            .line_height(px(40.))
                            .text_color(theme::white(0.8))
                            .child(label),
                    )
                    .child(marks),
            )
    }
}

/// The tint deep enough for white lettering.
fn plate(color: [u8; 3]) -> [u8; 3] {
    let (h, s, l) = rgb_to_hsl(color[0], color[1], color[2]);
    hsl_to_rgb(h, s.min(0.6), l.clamp(0.14, 0.26))
}
