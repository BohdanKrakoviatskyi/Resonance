//! Port of `LogoPattern.tsx`: the blurred zig-zag in the card's bottom right corner.

use std::{cell::RefCell, rc::Rc, sync::Arc};

use gpui::{
    App, Bounds, Corners, Hsla, IntoElement, Pixels, RenderImage, Rgba, Styled as _, Window, canvas,
};
use image::RgbaImage;

use crate::features::auth::raster::{self, Stroke};

const PATH: [(f32, f32); 7] = [
    (113.26, 280.51),
    (0., 155.32),
    (321.65, 280.51),
    (202.12, 95.77),
    (459.83, 309.),
    (282.96, 0.),
    (504., 142.58),
];

/// The last drawn picture and what it was drawn for.
#[derive(Default)]
pub struct PatternCache(Option<((u32, u32, u32), Arc<RenderImage>)>);

/// Clips to the card itself, since GPUI does not clip to rounded corners.
fn inside(x: f32, y: f32, width: f32, height: f32, radius: f32) -> bool {
    let dx = (radius - x).max(x - (width - radius)).max(0.);
    let dy = (radius - y).max(y - (height - radius)).max(0.);
    dx * dx + dy * dy <= radius * radius
}

fn render(width: f32, height: f32, radius: f32, color: Hsla) -> Option<Arc<RenderImage>> {
    let (w, h) = (width.round() as usize, height.round() as usize);
    if w == 0 || h == 0 {
        return None;
    }
    // the 504x309 drawing hangs 90px past the right edge and 70px past the bottom
    let origin = (width + 90. - 504., height + 70. - 309.);
    let points: Vec<(f32, f32)> = PATH
        .iter()
        .map(|p| (origin.0 + p.0, origin.1 + p.1))
        .collect();
    let stroke = Stroke {
        points: &points,
        width: 34.,
        miter_limit: 4.,
    };
    let mut coverage = raster::coverage(&stroke, w, h);
    raster::blur(&mut coverage, w, h, 8.);
    let rgba = Rgba::from(color);
    let mut image = RgbaImage::new(w as u32, h as u32);
    for (ix, coverage) in coverage.into_iter().enumerate() {
        let (x, y) = ((ix % w) as u32, (ix / w) as u32);
        if inside(x as f32 + 0.5, y as f32 + 0.5, width, height, radius) {
            let alpha = (coverage * 0.05 * 255.).round() as u8;
            // BGRA
            image.put_pixel(
                x,
                y,
                image::Rgba([
                    (rgba.b * 255.) as u8,
                    (rgba.g * 255.) as u8,
                    (rgba.r * 255.) as u8,
                    alpha,
                ]),
            );
        }
    }
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(image)])))
}

/// Fills the card; place it absolutely under the content.
pub fn logo_pattern(
    cache: &Rc<RefCell<PatternCache>>,
    radius: f32,
    color: Hsla,
) -> impl IntoElement {
    let cache = cache.clone();
    canvas(
        move |bounds: Bounds<Pixels>, window: &mut Window, _: &mut App| {
            let width = f32::from(bounds.size.width);
            let height = f32::from(bounds.size.height);
            let key = (width as u32, height as u32, u32::from(color.l > 0.5));
            let mut cache = cache.borrow_mut();
            if cache.0.as_ref().is_none_or(|(drawn, _)| *drawn != key) {
                let next = render(width, height, radius, color);
                if let Some((_, old)) = cache.0.take() {
                    let _ = window.drop_image(old);
                }
                cache.0 = next.map(|image| (key, image));
            }
            cache.0.as_ref().map(|(_, image)| image.clone())
        },
        |bounds, image, window, _| {
            if let Some(image) = image
                && let Err(error) =
                    window.paint_image(bounds, bounds, Corners::default(), image, 0, false)
            {
                log::warn!("sign-in pattern: {error}");
            }
        },
    )
    .size_full()
}
