//! `MyWaveBackdrop`: the blurred, accent-tinted shape of `my-wave-backdrop.png` behind the hero,
//! baked into one picture because GPUI has neither masks nor blur.

use std::sync::Arc;

use gpui::{App, Asset, Corners, IntoElement, RenderImage, Styled as _, Window, canvas, px};
use image::{GrayImage, Luma, Rgba, RgbaImage, imageops};

use crate::{theme::ActiveTheme as _, util::blur};

const HEIGHT: f32 = 520.;
/// Logical pixels per baked one.
const SHRINK: f32 = 4.;
const ZOOM: f32 = 1.06;
/// Baked texels the picture reaches past its box: the atlas blends half a texel beyond the
/// picture's edge, so the box's borders must fall a texel inside it or a seam shows along them.
const RING: u32 = 1;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Key {
    width: u32,
    color: [u8; 3],
    dark: bool,
}

enum Shape {}

impl Asset for Shape {
    type Source = Key;
    type Output = Option<Arc<RenderImage>>;

    // the trait needs a `Send + 'static` future; an `async fn` would capture `&mut App`
    #[allow(clippy::manual_async_fn)]
    fn load(key: Key, _: &mut App) -> impl Future<Output = Self::Output> + Send + 'static {
        async move {
            let work = async {
                let shape = blur::load_image("images/my-wave-backdrop.png".into()).await?;
                blur::blocking(move || blur::render_image(bake(&shape.to_rgba8(), key))).await
            };
            work.await
                .inspect_err(|error: &anyhow::Error| log::warn!("wave backdrop: {error}"))
                .ok()
        }
    }
}

/// The CSS mask of the whole block: `.95 0%, .68 38%, .2 70%, 0 100%`.
fn fade(at: f32) -> f32 {
    const STOPS: [(f32, f32); 4] = [(0., 0.95), (0.38, 0.68), (0.7, 0.2), (1., 0.)];
    for pair in STOPS.windows(2) {
        let ((from, a), (to, b)) = (pair[0], pair[1]);
        if at <= to {
            return a + (b - a) * ((at - from) / (to - from)).clamp(0., 1.);
        }
    }
    0.
}

/// The shape covering a `key.width` x 520 box from the top centre, zoomed, blurred and faded.
fn bake(shape: &RgbaImage, key: Key) -> RgbaImage {
    let width = key.width as f32;
    let (w, h) = (
        (width / SHRINK) as u32 + 2 * RING,
        (HEIGHT / SHRINK) as u32 + 2 * RING,
    );
    let scale = (width / shape.width() as f32).max(HEIGHT / shape.height() as f32);
    let left = (width - shape.width() as f32 * scale) / 2.;
    let ring = RING as f32;
    let mask = GrayImage::from_fn(w, h, |x, y| {
        let x = (((x as f32 + 0.5) - ring) * SHRINK - width / 2.) / ZOOM + width / 2.;
        let y = (((y as f32 + 0.5) - ring) * SHRINK - HEIGHT / 2.) / ZOOM + HEIGHT / 2.;
        let (sx, sy) = ((x - left) / scale, y / scale);
        let inside =
            sx >= 0. && sy >= 0. && sx < shape.width() as f32 && sy < shape.height() as f32;
        Luma([if inside {
            shape.get_pixel(sx as u32, sy as u32)[3]
        } else {
            0
        }])
    });
    let (sigma, opacity) = if key.dark { (22., 0.5) } else { (18., 0.55) };
    let soft = imageops::blur(&mask, sigma / SHRINK);
    let [r, g, b] = key.color;
    RgbaImage::from_fn(w, h, |x, y| {
        let at = (((y as f32 + 0.5) - ring) * SHRINK / HEIGHT).clamp(0., 1.);
        let alpha = f32::from(soft.get_pixel(x, y)[0]) * opacity * fade(at);
        Rgba([r, g, b, alpha.round() as u8])
    })
}

/// The 520px high backdrop; size its width and position like a `div`.
pub fn wave_backdrop(cx: &App) -> impl IntoElement {
    let colors = cx.colors();
    let dark = cx.theme().is_dark;
    let accent = gpui::Rgba::from(if dark {
        colors.accent_brand
    } else {
        colors.accent_brand_text
    });
    let color = [accent.r, accent.g, accent.b].map(|c| (c * 255.).round() as u8);
    canvas(
        move |bounds, window: &mut Window, cx: &mut App| {
            // steps of 32px keep a resize from baking a picture per frame
            let width = (f32::from(bounds.size.width) / 32.).ceil() as u32 * 32;
            let key = Key { width, color, dark };
            window.use_asset::<Shape>(&key, cx).flatten()
        },
        |bounds, picture, window, _| {
            if let Some(picture) = picture {
                // the margin hangs over the page, which clips it, so the blend the atlas makes
                // at the picture's edge never shows inside it
                let run = bounds.dilate(px(RING as f32 * SHRINK));
                if let Err(error) =
                    window.paint_image(run, run, Corners::default(), picture, 0, false)
                {
                    log::warn!("wave backdrop: {error}");
                }
            }
        },
    )
    .h(px(HEIGHT))
    .w_full()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picture_covers_a_texel_past_the_box() {
        let shape = RgbaImage::from_pixel(64, 32, Rgba([255, 255, 255, 255]));
        let picture = bake(
            &shape,
            Key {
                width: 128,
                color: [0, 0, 0],
                dark: true,
            },
        );
        assert_eq!(
            picture.dimensions(),
            (
                (128. / SHRINK) as u32 + 2 * RING,
                (HEIGHT / SHRINK) as u32 + 2 * RING,
            )
        );
        // the margin carries the shape's edge, so the box's borders fall inside the picture
        let (w, h) = picture.dimensions();
        let middle = picture.get_pixel(w / 2, h / 2)[3];
        assert!(middle > 0);
        assert_eq!(picture.get_pixel(RING, h / 2)[3], middle);
        assert_eq!(picture.get_pixel(w - 1 - RING, h / 2)[3], middle);
    }
}
