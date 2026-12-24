//! The stand-in for `KawarpWrapper.tsx`: a small frame is composed from three turning, drifting
//! and warped samples of the blurred cover and stretched over the window. It is composed only
//! while drawn, so a hidden player costs nothing.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use gpui::{
    Bounds, Context, Corners, IntoElement, Pixels, RenderImage, Styled as _, Task, Window, canvas,
    point, px, size,
};
use image::{Frame, RgbaImage};

use crate::util::{blur, cover};

const WIDTH: u32 = 96;
const STEP: Duration = Duration::from_millis(50);
const SCALE: f32 = 1.18;
const WARP: f32 = 0.11;
const SATURATION: f32 = 1.3;
const SWITCH: Duration = Duration::from_millis(1_000);
const FADE_IN: Duration = Duration::from_millis(500);

/// The pixels of a blurred cover, in the BGRA order of `RenderImage`.
struct Source<'a> {
    bytes: &'a [u8],
    width: usize,
    height: usize,
}

impl<'a> Source<'a> {
    fn of(image: &'a RenderImage) -> Option<Self> {
        let size = image.size(0);
        let (width, height) = (size.width.0.max(0) as usize, size.height.0.max(0) as usize);
        let bytes = image.as_bytes(0)?;
        (width > 0 && height > 0 && bytes.len() >= width * height * 4).then_some(Self {
            bytes,
            width,
            height,
        })
    }

    /// Bilinear sample at `(u, v)`, mirrored outside 0..1.
    fn sample(&self, u: f32, v: f32) -> [f32; 3] {
        let mirror = |t: f32| 1. - (t.rem_euclid(2.) - 1.).abs();
        let x = mirror(u) * (self.width - 1) as f32;
        let y = mirror(v) * (self.height - 1) as f32;
        let (x0, y0) = (x as usize, y as usize);
        let (x1, y1) = ((x0 + 1).min(self.width - 1), (y0 + 1).min(self.height - 1));
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let at = |x: usize, y: usize, c: usize| f32::from(self.bytes[(y * self.width + x) * 4 + c]);
        std::array::from_fn(|c| {
            let top = at(x0, y0, c) * (1. - fx) + at(x1, y0, c) * fx;
            let bottom = at(x0, y1, c) * (1. - fx) + at(x1, y1, c) * fx;
            top * (1. - fy) + bottom * fy
        })
    }
}

/// One turning and drifting copy of the source.
struct Layer {
    sin: f32,
    cos: f32,
    zoom: f32,
    drift_u: f32,
    drift_v: f32,
    share: f32,
}

/// The layers at `t` seconds; their trigonometry is the same for every pixel of a frame.
fn layers(t: f32) -> [Layer; 3] {
    // (turn per second, zoom, drift, share)
    [
        (0.045_f32, 1.0_f32, 0.0_f32, 0.5_f32),
        (-0.07, 0.72, 0.23, 0.3),
        (0.11, 1.45, -0.31, 0.2),
    ]
    .map(|(turn, zoom, drift, share)| {
        let (sin, cos) = (t * turn + drift * 9.).sin_cos();
        Layer {
            sin,
            cos,
            zoom,
            drift_u: drift * (t * 0.11).sin(),
            drift_v: drift * (t * 0.13).cos(),
            share,
        }
    })
}

/// The color of the frame at `(x, y)` in -0.5..0.5 after `t` seconds.
fn warped(source: &Source, x: f32, y: f32, t: f32, layers: &[Layer; 3]) -> [f32; 3] {
    let (x, y) = (x / SCALE, y / SCALE);
    let x = x + WARP * ((y * 5.1 + t * 0.37).sin() + 0.5 * (y * 9.3 - t * 0.23).sin());
    let y = y + WARP * ((x * 4.3 - t * 0.29).cos() + 0.5 * (x * 8.1 + t * 0.19).cos());
    let mut color = [0.; 3];
    for layer in layers {
        let u = (x * layer.cos - y * layer.sin) * layer.zoom + 0.5 + layer.drift_u;
        let v = (x * layer.sin + y * layer.cos) * layer.zoom + 0.5 + layer.drift_v;
        for (into, value) in color.iter_mut().zip(source.sample(u, v)) {
            *into += value * layer.share;
        }
    }
    color
}

fn saturate([b, g, r]: [f32; 3]) -> [u8; 4] {
    let grey = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let push = |c: f32| (grey + (c - grey) * SATURATION).clamp(0., 255.) as u8;
    [push(b), push(g), push(r), 255]
}

/// One frame, mixing from `previous` while a new cover arrives.
fn compose(
    source: &Source,
    previous: Option<(&Source, f32)>,
    height: u32,
    t: f32,
) -> Option<RgbaImage> {
    let layers = layers(t);
    let mut frame = RgbaImage::new(WIDTH, height);
    for (x, y, pixel) in frame.enumerate_pixels_mut() {
        let u = x as f32 / (WIDTH - 1) as f32 - 0.5;
        let v = (y as f32 / (height.max(2) - 1) as f32 - 0.5) * height as f32 / WIDTH as f32;
        let mut color = warped(source, u, v, t, &layers);
        if let Some((previous, left)) = previous {
            let old = warped(previous, u, v, t, &layers);
            for (into, old) in color.iter_mut().zip(old) {
                *into += (old - *into) * left;
            }
        }
        pixel.0 = saturate(color);
    }
    Some(frame)
}

/// The animated background of the fullscreen player.
pub(super) struct Backdrop {
    url: String,
    source: Option<Arc<RenderImage>>,
    previous: Option<Arc<RenderImage>>,
    switched: Instant,
    shown: Option<Instant>,
    started: Instant,
    composed: Option<(Instant, u32)>,
    frame: Option<Arc<RenderImage>>,
    /// The frame before, still referenced by the last drawn scene.
    retired: Option<Arc<RenderImage>>,
    load: Option<Task<()>>,
    tick: Option<Task<()>>,
}

impl Backdrop {
    pub(super) fn new() -> Self {
        Self {
            url: String::new(),
            source: None,
            previous: None,
            switched: Instant::now(),
            shown: None,
            started: Instant::now(),
            composed: None,
            frame: None,
            retired: None,
            load: None,
            tick: None,
        }
    }

    /// Stops the animation and frees the frames; the next `element` starts it again.
    pub(super) fn stop(&mut self, window: &mut Window) {
        self.tick = None;
        self.composed = None;
        self.shown = None;
        for image in [self.frame.take(), self.retired.take()]
            .into_iter()
            .flatten()
        {
            if let Err(error) = window.drop_image(image) {
                log::debug!("backdrop frame not freed: {error}");
            }
        }
    }

    fn set_cover<V: 'static>(
        &mut self,
        url: &str,
        get: fn(&mut V) -> &mut Self,
        cx: &mut Context<V>,
    ) {
        if self.url == url {
            return;
        }
        self.url = url.to_owned();
        if url.is_empty() {
            self.load = None;
            self.source = None;
            self.previous = None;
            return;
        }
        let request = blur::blurred(cover::sized(url, 226), 5.);
        self.load = Some(cx.spawn(async move |this, cx| {
            let answer = request.await;
            this.update(cx, |this, cx| {
                let backdrop = get(this);
                match answer {
                    Ok(image) => {
                        backdrop.previous = backdrop.source.replace(image);
                        backdrop.switched = Instant::now();
                        backdrop.composed = None;
                        cx.notify();
                    }
                    Err(error) => log::debug!("backdrop cover: {error}"),
                }
            })
            .ok();
        }));
    }

    fn advance(&mut self, height: u32, window: &mut Window) {
        let now = Instant::now();
        if self
            .composed
            .is_some_and(|(at, rows)| now - at < STEP && rows == height)
        {
            return;
        }
        let Some(source) = self.source.as_deref().and_then(Source::of) else {
            return;
        };
        let left = 1. - (self.switched.elapsed().as_secs_f32() / SWITCH.as_secs_f32()).min(1.);
        if left <= 0. {
            self.previous = None;
        }
        let previous = self.previous.as_deref().and_then(Source::of);
        let t = self.started.elapsed().as_secs_f32();
        let Some(pixels) = compose(&source, previous.as_ref().map(|p| (p, left)), height, t) else {
            return;
        };
        let next = Arc::new(RenderImage::new(vec![Frame::new(pixels)]));
        if let Some(old) = std::mem::replace(&mut self.retired, self.frame.replace(next))
            && let Err(error) = window.drop_image(old)
        {
            log::debug!("backdrop frame not freed: {error}");
        }
        self.composed = Some((now, height));
        self.shown.get_or_insert(now);
    }

    /// The layer filling its parent; asks for the next frame of `V` while it is drawn.
    pub(super) fn element<V: 'static>(
        &mut self,
        url: &str,
        get: fn(&mut V) -> &mut Self,
        window: &mut Window,
        cx: &mut Context<V>,
    ) -> impl IntoElement + use<V> {
        self.set_cover(url, get, cx);
        let viewport = window.viewport_size();
        let ratio = f32::from(viewport.height) / f32::from(viewport.width).max(1.);
        let height = ((WIDTH as f32 * ratio).round() as u32).clamp(24, 160);
        self.advance(height, window);
        if self.source.is_some() {
            self.tick = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(STEP).await;
                this.update(cx, |_, cx| cx.notify()).ok();
            }));
        }
        let fade = self.shown.map_or(0., |at| {
            (at.elapsed().as_secs_f32() / FADE_IN.as_secs_f32()).min(1.)
        });
        let frame = self.frame.clone();
        canvas(
            |_, _, _| (),
            move |bounds: Bounds<Pixels>, (), window, _| {
                let Some(frame) = frame else {
                    return;
                };
                // bleed past the edges so the stretched border never samples outside the frame
                let (dx, dy) = (bounds.size.width * 0.02, bounds.size.height * 0.02);
                let stretched = Bounds::new(
                    bounds.origin - point(dx, dy),
                    size(bounds.size.width + dx * 2., bounds.size.height + dy * 2.),
                );
                window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
                    if let Err(error) =
                        window.paint_image(bounds, stretched, Corners::all(px(0.)), frame, 0, false)
                    {
                        log::debug!("backdrop not painted: {error}");
                    }
                });
            },
        )
        .size_full()
        .opacity(fade)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flat_cover_stays_flat_and_frames_move() {
        let flat = [40u8, 40, 40, 255].repeat(16);
        let source = Source {
            bytes: &flat,
            width: 4,
            height: 4,
        };
        let frame = compose(&source, None, 40, 3.).unwrap();
        assert!(
            frame
                .pixels()
                .all(|p| p.0[0].abs_diff(40) <= 1 && p.0[3] == 255)
        );

        let ramp: Vec<u8> = (0..16u8)
            .flat_map(|i| [i * 16, 0, 255 - i * 16, 255])
            .collect();
        let source = Source {
            bytes: &ramp,
            width: 4,
            height: 4,
        };
        assert_ne!(
            compose(&source, None, 40, 0.).unwrap().as_raw(),
            compose(&source, None, 40, 8.).unwrap().as_raw()
        );
    }
}
