//! The card's background: the cover blurred, saturated and cut to the card's shape.

use std::sync::Arc;

use gpui::RenderImage;
use image::{RgbaImage, imageops};

use crate::util::blur;

const CARD: (f32, f32) = (312., 48.);
/// The original draws the blurred cover 48px past the card on every side.
const BLEED: f32 = 48.;
const SATURATION: f32 = 1.3;

/// What of a `width` by `height` thumbnail lies behind the card under `object-fit: cover`.
fn region(width: u32, height: u32) -> (u32, u32, u32, u32) {
    let (boxed_w, boxed_h) = (CARD.0 + BLEED * 2., CARD.1 + BLEED * 2.);
    let scale = (boxed_w / width as f32).max(boxed_h / height as f32);
    let w = ((CARD.0 / scale).round() as u32).clamp(1, width);
    let h = ((CARD.1 / scale).round() as u32).clamp(1, height);
    ((width - w) / 2, (height - h) / 2, w, h)
}

/// CSS `saturate()`.
fn saturate(image: &mut RgbaImage) {
    for pixel in image.pixels_mut() {
        let [r, g, b, a] = pixel.0.map(f32::from);
        let gray = 0.213 * r + 0.715 * g + 0.072 * b;
        let mix = |c: f32| (gray + (c - gray) * SATURATION).clamp(0., 255.) as u8;
        pixel.0 = [mix(r), mix(g), mix(b), a as u8];
    }
}

pub async fn load(url: String) -> anyhow::Result<Arc<RenderImage>> {
    let image = blur::load_image(url).await?;
    blur::blocking(move || {
        let thumbnail = image.thumbnail(64, 64).to_rgba8();
        // 22px of blur over the 408px box
        let blurred = imageops::fast_blur(&thumbnail, 22. * 64. / (CARD.0 + BLEED * 2.));
        let (x, y, w, h) = region(blurred.width(), blurred.height());
        let cut = imageops::crop_imm(&blurred, x, y, w, h).to_image();
        let mut card = imageops::resize(
            &cut,
            CARD.0 as u32,
            CARD.1 as u32,
            imageops::FilterType::Triangle,
        );
        saturate(&mut card);
        blur::render_image(card)
    })
    .await
}
