//! Port of `DailyMixCover.tsx`: the cover as a Bayer-dithered dot matrix under a tinted gradient,
//! with the logo, "MIX" and the number.

use std::sync::Arc;

use gpui::{
    App, Asset, InteractiveElement as _, IntoElement, ParentElement as _, RenderImage, RenderOnce,
    SharedString, Styled, StyledImage as _, Window, div, img, linear_color_stop, linear_gradient,
    px,
};
use image::{DynamicImage, Rgba, RgbaImage, imageops::FilterType};

use super::fluid_colors::{self, FluidColors};
use crate::{
    i18n,
    theme::{self, ActiveTheme as _, font, radius},
    ui::brand_mark,
    util::{blur, color::rgb_alpha, cover, image_cache},
};

const SIDE: u32 = 175;
/// Device pixels per logical one.
const SCALE: u32 = 2;
const CELL: f32 = 5.;
const BAYER: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];

#[derive(Clone)]
struct Art {
    picture: Arc<RenderImage>,
    colors: FluidColors,
}

enum MixArt {}

impl Asset for MixArt {
    type Source = SharedString;
    type Output = Option<Art>;

    // the trait needs a `Send + 'static` future; an `async fn` would capture `&mut App`
    #[allow(clippy::manual_async_fn)]
    fn load(url: SharedString, _: &mut App) -> impl Future<Output = Self::Output> + Send + 'static {
        async move {
            let source = cover::sized(&url, SIDE * SCALE);
            let work = async {
                let image = blur::load_image(source).await?;
                blur::blocking(move || Art {
                    colors: fluid_colors::extract(&image),
                    picture: blur::render_image(dither(&image)),
                })
                .await
            };
            work.await
                .inspect_err(|error: &anyhow::Error| log::warn!("mix cover: {error}"))
                .ok()
        }
    }
}

/// A dot per 5px cell, coloured by the picture and sized by its lightness, on near black.
fn dither(image: &DynamicImage) -> RgbaImage {
    let source = image
        .resize_to_fill(SIDE, SIDE, FilterType::Triangle)
        .to_rgba8();
    let scale = SCALE as f32;
    let mut canvas = RgbaImage::from_pixel(SIDE * SCALE, SIDE * SCALE, Rgba([11, 11, 11, 255]));
    let cells = (SIDE as f32 / CELL) as u32;
    let offset = (SIDE as f32 - cells as f32 * CELL) / 2. + CELL / 2.;
    for gy in 0..cells {
        let py = offset + gy as f32 * CELL;
        for gx in 0..cells {
            let px = offset + gx as f32 * CELL;
            let [r, g, b, _] = source
                .get_pixel((px as u32).min(SIDE - 1), (py as u32).min(SIDE - 1))
                .0;
            let lum = (0.299 * f32::from(r) + 0.587 * f32::from(g) + 0.114 * f32::from(b)) / 255.;
            let threshold = (f32::from(BAYER[gy as usize % 4][gx as usize % 4]) + 0.5) / 16.;
            if lum < 0.08 && lum <= threshold * 0.25 {
                continue;
            }
            let boost = if lum > threshold * 0.65 { 1. } else { 0.72 };
            dot(
                &mut canvas,
                (px * scale, py * scale),
                (0.85 + lum * 1.4) * boost * scale,
                [r, g, b],
            );
        }
    }
    canvas
}

/// An anti-aliased filled circle.
fn dot(canvas: &mut RgbaImage, (cx, cy): (f32, f32), radius: f32, color: [u8; 3]) {
    let low = |v: f32| (v - radius - 1.).floor().max(0.) as u32;
    let high = |v: f32, side: u32| ((v + radius + 1.).ceil().max(0.) as u32).min(side);
    for y in low(cy)..high(cy, canvas.height()) {
        for x in low(cx)..high(cx, canvas.width()) {
            let distance = (x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy);
            let cover = (radius + 0.5 - distance).clamp(0., 1.);
            if cover <= 0. {
                continue;
            }
            let pixel = canvas.get_pixel_mut(x, y);
            for (channel, value) in color.iter().enumerate() {
                let under = f32::from(pixel[channel]);
                pixel[channel] = (under + (f32::from(*value) - under) * cover).round() as u8;
            }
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
            let fetched = window.use_asset::<MixArt>(&self.url, cx);
            if let Some(Some(art)) = &fetched {
                let asset_id = image_cache::asset_id::<MixArt>(&self.url);
                let bytes = image_cache::image_bytes(&art.picture);
                let key = self.url.clone();
                image_cache::track(
                    asset_id,
                    bytes,
                    move || {
                        Box::new(move |cx| {
                            if let Some(Some(art)) = cx.fetch_asset::<MixArt>(&key) {
                                cx.drop_image(art.picture, None);
                            }
                            cx.remove_asset::<MixArt>(&key);
                        })
                    },
                    cx,
                );
            }
            fetched.flatten()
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
        let russian = i18n::locale() == "ru";
        let lines: &[&str] = if russian { &["МИ", "КС"] } else { &["MIX"] };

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
                        .group_hover(self.group, |style| style.bg(theme::white(0.08)))
                        .into_any_element(),
                ],
                None => vec![layer().bg(cx.colors().border_alpha_14).into_any_element()],
            })
            .child(layer().bg(linear_gradient(
                45.,
                linear_color_stop(rgb_alpha(colors.color1, 1.), 0.),
                linear_color_stop(theme::black(0.2), 1.),
            )))
            .child(
                brand_mark(rgb_alpha(colors.logo, 1.))
                    .absolute()
                    .top(px(12.))
                    .left(px(12.))
                    .w(px(22.))
                    .h(px(15.3)),
            )
            .child(
                div()
                    .absolute()
                    .bottom(px(8.))
                    .left(px(10.))
                    .flex()
                    .flex_col()
                    .font_family(font::MIX_LABEL)
                    .text_size(px(44.))
                    .line_height(px(35.2))
                    .text_color(theme::white(1.))
                    .children(lines.iter().map(|line| div().child(*line))),
            )
            .child(
                div()
                    .absolute()
                    .bottom(px(8.))
                    .right(px(10.))
                    .font_family(font::MIX_NUMBER)
                    .text_size(px(46.))
                    .line_height(px(36.8))
                    .text_color(theme::white(1.))
                    .child(self.number),
            )
    }
}
