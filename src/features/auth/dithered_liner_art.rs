//! Port of `DitheredLinerArt.tsx`: the zig-zag ribbon in 1-bit ordered dithering.

use std::{cell::RefCell, rc::Rc, sync::Arc};

use gpui::{App, Bounds, Corners, IntoElement, RenderImage, Styled as _, Window, canvas};
use image::RgbaImage;

use super::raster::{self, Stroke};

const BAYER_4X4: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
const PIXEL_SIZE: f32 = 3.;
const PATH: [(f32, f32); 6] = [
    (-72.3133, 578.495),
    (-97., 266.762),
    (134.584, 585.),
    (134.584, -83.),
    (432., 432.886),
    (408.489, -83.),
];
const GRADIENT: [(f32, f32); 4] = [(0., 0.22), (0.45, 0.42), (0.85, 0.26), (1., 0.08)];

fn gradient_alpha(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    GRADIENT
        .windows(2)
        .find(|pair| t <= pair[1].0)
        .map_or(GRADIENT[3].1, |pair| {
            let at = (t - pair[0].0) / (pair[1].0 - pair[0].0);
            pair[0].1 + (pair[1].1 - pair[0].1) * at
        })
}

/// Which cells of the `cols` by `rows` grid carry a dot.
fn lit_cells(cols: usize, rows: usize) -> Vec<bool> {
    // the 435x598 login-mark space, scaled to fill the panel
    let scale = (cols as f32 / 435.).max(rows as f32 / 598.);
    let offset = (
        (cols as f32 - 435. * scale) * 0.35,
        (rows as f32 - 598. * scale) * 0.5,
    );
    let points: Vec<(f32, f32)> = PATH
        .iter()
        .map(|p| (offset.0 + p.0 * scale, offset.1 + p.1 * scale))
        .collect();
    let stroke = Stroke {
        points: &points,
        width: 148. * scale,
        miter_limit: 10.,
    };
    let coverage = raster::coverage(&stroke, cols, rows);
    let alpha: Vec<f32> = coverage
        .iter()
        .enumerate()
        .map(|(ix, coverage)| {
            let x = ((ix % cols) as f32 + 0.5 - offset.0) / scale;
            let y = ((ix / cols) as f32 + 0.5 - offset.1) / scale;
            let t = (x * 435. + y * 598.) / (435. * 435. + 598. * 598.);
            coverage * gradient_alpha(t)
        })
        .collect();
    // `shadowBlur = 24` with a 25% white shadow, under the stroke
    let mut shadow = alpha.clone();
    raster::blur(&mut shadow, cols, rows, 12.);
    alpha
        .iter()
        .zip(shadow)
        .enumerate()
        .map(|(ix, (alpha, shadow))| {
            let luminance = alpha + shadow * 0.25 * (1. - alpha);
            let threshold = (f32::from(BAYER_4X4[(ix / cols) & 3][(ix % cols) & 3]) + 0.5) / 16.;
            luminance > threshold
        })
        .collect()
}

/// The art for a `width` by `height` panel, fading out from 55% to the right edge.
fn render(width: f32, height: f32, scale: f32, dark: bool) -> Option<Arc<RenderImage>> {
    let cols = (width / PIXEL_SIZE).ceil() as usize;
    let rows = (height / PIXEL_SIZE).ceil() as usize;
    let (w, h) = ((width * scale) as u32, (height * scale) as u32);
    if cols == 0 || rows == 0 || w == 0 || h == 0 {
        return None;
    }
    let lit = lit_cells(cols, rows);
    let (shade, opacity) = if dark { (255, 0.22) } else { (0, 0.16) };
    let mut image = RgbaImage::new(w, h);
    let cell = PIXEL_SIZE * scale;
    let dot = ((PIXEL_SIZE - 0.5) * scale).round().max(1.) as u32;
    for (ix, _) in lit.iter().enumerate().filter(|(_, lit)| **lit) {
        let left = ((ix % cols) as f32 * cell).round() as u32;
        let top = ((ix / cols) as f32 * cell).round() as u32;
        for y in top..(top + dot).min(h) {
            for x in left..(left + dot).min(w) {
                let across = (x as f32 + 0.5) / w as f32;
                let mask = (1. - (across - 0.55) / 0.45).clamp(0., 1.);
                let alpha = (opacity * mask * 255.).round() as u8;
                image.put_pixel(x, y, image::Rgba([shade, shade, shade, alpha]));
            }
        }
    }
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(image)])))
}

/// The last drawn picture and what it was drawn for.
#[derive(Default)]
pub struct ArtCache(Option<((u32, u32, bool), Arc<RenderImage>)>);

/// Fills its parent; redrawn only when the size or the theme changes.
pub fn dithered_liner_art(cache: &Rc<RefCell<ArtCache>>, dark: bool) -> impl IntoElement {
    let cache = cache.clone();
    canvas(
        move |bounds: Bounds<gpui::Pixels>, window: &mut Window, _: &mut App| {
            let width = f32::from(bounds.size.width).floor().max(1.);
            let height = f32::from(bounds.size.height).floor().max(1.);
            let key = (width as u32, height as u32, dark);
            let mut cache = cache.borrow_mut();
            if cache.0.as_ref().is_none_or(|(drawn, _)| *drawn != key) {
                let next = render(width, height, window.scale_factor(), dark);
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
                log::warn!("login art: {error}");
            }
        },
    )
    .size_full()
}
