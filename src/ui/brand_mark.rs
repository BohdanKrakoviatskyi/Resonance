//! The Resonance mark, tinted for the active theme.

use std::sync::{Arc, LazyLock};

use gpui::{Hsla, Img, ObjectFit, RenderImage, Rgba, StyledImage as _, img};
use image::RgbaImage;
use parking_lot::Mutex;

use crate::{assets::Assets, util::blur::Lru};

const MARK: &str = "images/rs-mark.png";
const CACHE_SIZE: usize = 16;

static SOURCE: LazyLock<Option<RgbaImage>> = LazyLock::new(|| {
    let file = Assets::get(MARK)?;
    image::load_from_memory(&file.data).ok().map(|image| image.to_rgba8())
});

static CACHE: LazyLock<Mutex<Lru<u32, Arc<RenderImage>>>> =
    LazyLock::new(|| Mutex::new(Lru::new(CACHE_SIZE)));

fn channel(value: f32) -> u32 {
    (value.clamp(0., 1.) * 255.).round() as u32
}

fn key(color: Rgba) -> u32 {
    (channel(color.r) << 24) | (channel(color.g) << 16) | (channel(color.b) << 8) | channel(color.a)
}

fn tinted(source: &RgbaImage, color: Rgba) -> RgbaImage {
    let mut out = RgbaImage::new(source.width(), source.height());
    let (r, g, b) = (
        (color.r.clamp(0., 1.) * 255.).round() as u8,
        (color.g.clamp(0., 1.) * 255.).round() as u8,
        (color.b.clamp(0., 1.) * 255.).round() as u8,
    );
    let alpha = color.a.clamp(0., 1.);
    for (source, target) in source.pixels().zip(out.pixels_mut()) {
        let alpha = (f32::from(source[3]) * alpha).round() as u8;
        *target = image::Rgba([b, g, r, alpha]);
    }
    out
}

fn image(color: Hsla) -> Option<Arc<RenderImage>> {
    let source = SOURCE.as_ref()?;
    let rgba = Rgba::from(color);
    let key = key(rgba);
    if let Some(found) = CACHE.lock().get(&key) {
        return Some(found);
    }
    let pixels = tinted(source, rgba);
    let image = Arc::new(RenderImage::new(vec![image::Frame::new(pixels)]));
    CACHE.lock().insert(key, image.clone());
    Some(image)
}

/// The Resonance mark in `color`, fitted into its box.
pub fn brand_mark(color: Hsla) -> Img {
    match image(color) {
        Some(image) => img(image).object_fit(ObjectFit::Contain),
        None => img(MARK).object_fit(ObjectFit::Contain),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mark_is_embedded_and_tinted() {
        let source = SOURCE.as_ref().expect("rs-mark.png is embedded");
        assert_eq!((source.width(), source.height()), (256, 178));
        let tinted = tinted(source, gpui::rgb(0xff8000));
        let opaque = tinted.pixels().find(|pixel| pixel[3] == 255).unwrap();
        assert_eq!([opaque[0], opaque[1], opaque[2]], [0, 128, 255]);
    }
}
