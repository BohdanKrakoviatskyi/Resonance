//! Port of `DynamicBlurBackground.tsx` and `PageCoverBackdrop.tsx`: the blurred cover glowing
//! behind the top half of a page. A cover change crossfades.
//!
//! CSS `filter` and `mask-image` become: blurred thumbnails with brightness and saturation applied
//! to their pixels, the top layer's own mask baked into its alpha, and the box's fade drawn as
//! gradients of the page color.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use gpui::{
    AnyElement, Context, Hsla, IntoElement, Render, RenderImage, SharedString, Subscription, Task,
    Window, div, img, linear_color_stop, linear_gradient, prelude::*, px, relative,
};
use image::{Rgba, RgbaImage, imageops};

use crate::{
    state::PageBackdrop,
    theme::{self, ActiveTheme as _, radius},
    util::blur,
};

const FADE: Duration = Duration::from_millis(380);
const DEFAULT_BLUR: f32 = 56.;
const DEFAULT_DIM: f32 = 0.22;
/// CSS px of the page that 64 thumbnail pixels are stretched over.
const BOX_WIDTH: f32 = 1050.;
/// The box is about three times wider than tall; the square cover is cropped to it.
const ASPECT: u32 = 3;
const SIDE: u32 = 256;

/// The two pictures of one cover.
struct Art {
    base: Arc<RenderImage>,
    top: Arc<RenderImage>,
    dark_cover: bool,
}

struct Layer {
    url: SharedString,
    art: Art,
    shown_at: Instant,
    /// Set once it is on its way out: when, and how visible it was then.
    leaving: Option<(Instant, f32)>,
}

fn fade_progress(since: Instant) -> f32 {
    let t = (since.elapsed().as_secs_f32() / FADE.as_secs_f32()).min(1.);
    // CSS `ease-out`
    crate::util::ease::cubic_bezier(0., 0., 0.58, 1.)(t)
}

impl Layer {
    fn visibility(&self) -> f32 {
        match self.leaving {
            Some((since, from)) => from * (1. - fade_progress(since)),
            None => fade_progress(self.shown_at),
        }
    }

    fn animating(&self) -> bool {
        match self.leaving {
            Some((since, _)) => since.elapsed() < FADE,
            None => self.shown_at.elapsed() < FADE,
        }
    }
}

/// The backdrop layer; the shell puts it behind the page, filling the page's box.
pub struct PageBackdropLayer {
    layers: Vec<Layer>,
    wanted: Option<SharedString>,
    load: Option<Task<()>>,
    _subscription: Subscription,
}

fn brightness(luma: f32) -> f32 {
    if luma < 0.28 {
        (1. + (0.28 - luma) * 5.5).min(2.6)
    } else {
        1.
    }
}

/// Average relative luminance, 0..1.
fn luma(pixels: &RgbaImage) -> f32 {
    let total: f32 = pixels
        .pixels()
        .map(|p| 0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2]))
        .sum();
    total / 255. / (pixels.width() * pixels.height()).max(1) as f32
}

/// CSS `brightness()` then `saturate()`.
fn filter(pixels: &mut RgbaImage, brightness: f32, saturation: f32) {
    for pixel in pixels.pixels_mut() {
        let [r, g, b] = [0, 1, 2].map(|i| (f32::from(pixel[i]) * brightness).min(255.));
        let gray = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        for (i, value) in [r, g, b].into_iter().enumerate() {
            pixel[i] = (gray + (value - gray) * saturation).clamp(0., 255.) as u8;
        }
    }
}

/// `buildSliceShiftUrl`: vertical strips of the cover, each shifted by its own amount, their
/// seams smeared. Works at half the original's 512px canvas.
fn slice_shift(source: &RgbaImage) -> RgbaImage {
    let noise = |seed: f64| {
        let h = seed.sin() * 43758.5453;
        h - h.floor()
    };
    let side = source.width();
    let scale = f64::from(side) / 512.;
    let mut out = source.clone();
    let (mut x, mut i) = (0f64, 0u32);
    while x < 512. {
        let step = f64::from(i);
        let width = (14. + noise(step * 127.1 + 311.7) * 28.).round().max(12.);
        let strip = (width + 6.).min(512. - x);
        let shift = (noise(step * 269.5 + 183.3) * 512.).round();
        let alpha = if i == 0 { 1. } else { 0.82 };
        let (from, to) = ((x * scale) as u32, ((x + strip) * scale).ceil() as u32);
        let shift = (shift * scale) as u32;
        for column in from..to.min(side) {
            for row in 0..side {
                let new = *source.get_pixel(column, (row + shift) % side);
                let old = out.get_pixel(column, row);
                let mixed =
                    Rgba([0, 1, 2, 3].map(|c| {
                        (f64::from(new[c]) * alpha + f64::from(old[c]) * (1. - alpha)) as u8
                    }));
                out.put_pixel(column, row, mixed);
            }
        }
        x += width;
        i += 1;
    }
    let near = imageops::fast_blur(&out, 6.);
    let far = imageops::fast_blur(&out, 12.);
    RgbaImage::from_fn(side, side, |x, y| {
        let (a, b) = (near.get_pixel(x, y), far.get_pixel(x, y));
        Rgba([0, 1, 2, 3].map(|c| ((u16::from(a[c]) + u16::from(b[c])) / 2) as u8))
    })
}

/// The middle of the square cover as the box shows it after CSS `scale(zoom)`.
fn crop(square: &RgbaImage, zoom: f32) -> RgbaImage {
    let side = square.width();
    let width = (side as f32 / zoom) as u32;
    let height = width / ASPECT;
    imageops::crop_imm(
        square,
        (side - width) / 2,
        (side - height) / 2,
        width,
        height,
    )
    .to_image()
}

/// The top layer's own `mask-image`: 0.35 at the top, 0.82 at 32%, solid from 65%.
fn mask_alpha(at: f32) -> f32 {
    if at < 0.32 {
        0.35 + (0.82 - 0.35) * at / 0.32
    } else if at < 0.65 {
        0.82 + 0.18 * (at - 0.32) / 0.33
    } else {
        1.
    }
}

/// RGBA pixels of a `RenderImage`, which holds BGRA.
fn pixels_of(image: &RenderImage) -> Option<RgbaImage> {
    let size = image.size(0);
    let mut bytes = image.as_bytes(0)?.to_vec();
    for pixel in bytes.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    RgbaImage::from_raw(size.width.0 as u32, size.height.0 as u32, bytes)
}

fn compose(sharp: &RenderImage, soft: &RenderImage) -> Option<Art> {
    let (sharp, soft) = (pixels_of(sharp)?, pixels_of(soft)?);
    let luma = luma(&soft);
    let dark_cover = luma < 0.28;
    let saturation = if dark_cover { 1.75 } else { 1.35 };
    let square =
        |pixels: &RgbaImage| imageops::resize(pixels, SIDE, SIDE, imageops::FilterType::Triangle);

    let mut base = crop(&slice_shift(&square(&sharp)), 1.08);
    filter(&mut base, brightness(luma), saturation + 0.1);
    let mut top = crop(&square(&soft), 1.16);
    filter(&mut top, brightness(luma), saturation);
    let height = top.height() as f32;
    for (_, y, pixel) in top.enumerate_pixels_mut() {
        pixel[3] = (f32::from(pixel[3]) * mask_alpha(y as f32 / height)) as u8;
    }
    Some(Art {
        base: blur::render_image(base),
        top: blur::render_image(top),
        dark_cover,
    })
}

async fn load(url: String, radius: f32) -> anyhow::Result<Art> {
    let sharp = blur::blurred(url.clone(), 0.5).await?;
    // a CSS blur of `radius` px over the box, in thumbnail pixels
    let soft = blur::blurred(url, radius * 64. / BOX_WIDTH).await?;
    blur::blocking(move || compose(&sharp, &soft))
        .await?
        .ok_or_else(|| anyhow::anyhow!("the backdrop picture is empty"))
}

impl PageBackdropLayer {
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        let store = PageBackdrop::global(cx);
        let subscription = cx.observe(&store, |this, _, cx| this.sync(cx));
        let mut this = Self {
            layers: Vec::new(),
            wanted: None,
            load: None,
            _subscription: subscription,
        };
        this.sync(cx);
        this
    }

    fn sync(&mut self, cx: &mut Context<Self>) {
        let store = PageBackdrop::global(cx).read(cx);
        let (url, options) = (store.cover_url.clone(), store.options);
        cx.notify();
        if url == self.wanted {
            return;
        }
        self.wanted = url.clone();
        self.load = None;
        let Some(url) = url else {
            self.hide();
            return;
        };
        if self
            .layers
            .last()
            .is_some_and(|top| top.url == url && top.leaving.is_none())
        {
            return;
        }
        let radius = (options.blur.unwrap_or(DEFAULT_BLUR) + 8.).max(60.);
        // what is on screen stays until the next cover is ready
        self.load = Some(cx.spawn(async move |this, cx| {
            let art = load(url.to_string(), radius).await;
            let _ = this.update(cx, |this, cx| {
                match art {
                    Ok(art) => this.show(url, art, cx),
                    Err(error) => {
                        log::warn!("page backdrop: {error}");
                        this.hide();
                    }
                }
                cx.notify();
            });
        }));
    }

    fn hide(&mut self) {
        for layer in &mut self.layers {
            if layer.leaving.is_none() {
                layer.leaving = Some((Instant::now(), layer.visibility()));
            }
        }
    }

    /// At most two layers live at once: the new one and the one it replaces.
    fn show(&mut self, url: SharedString, art: Art, cx: &mut Context<Self>) {
        self.hide();
        while self.layers.len() > 1 {
            let old = self.layers.remove(0);
            drop_art(old.art, cx);
        }
        self.layers.push(Layer {
            url,
            art,
            shown_at: Instant::now(),
            leaving: None,
        });
    }

    fn drop_gone(&mut self, cx: &mut Context<Self>) {
        let mut index = 0;
        while index < self.layers.len() {
            let layer = &self.layers[index];
            if layer.leaving.is_some() && !layer.animating() {
                let layer = self.layers.remove(index);
                drop_art(layer.art, cx);
            } else {
                index += 1;
            }
        }
    }

    fn picture(image: &Arc<RenderImage>, opacity: f32) -> AnyElement {
        img(image.clone())
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .object_fit(gpui::ObjectFit::Fill)
            .rounded_t(radius::XL2)
            .opacity(opacity)
            .into_any_element()
    }
}

fn drop_art(art: Art, cx: &mut Context<PageBackdropLayer>) {
    cx.drop_image(art.base, None);
    cx.drop_image(art.top, None);
}

/// A vertical gradient strip of the box, `from`..`to` in fractions of its height.
fn fade(color: Hsla, from: f32, to: f32, alpha: (f32, f32)) -> impl IntoElement {
    div()
        .absolute()
        .left_0()
        .right_0()
        .top(relative(from))
        .h(relative(to - from))
        .bg(linear_gradient(
            180.,
            linear_color_stop(color.alpha(alpha.0), 0.),
            linear_color_stop(color.alpha(alpha.1), 1.),
        ))
}

impl Render for PageBackdropLayer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.drop_gone(cx);
        if self.layers.iter().any(Layer::animating) {
            window.request_animation_frame();
        }
        let root = div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .overflow_hidden()
            .rounded(radius::XL2);
        // `has_page_backdrop`, plus a cover still fading out after its page has gone
        if !cx.theme().is_dark || self.layers.is_empty() {
            return root;
        }
        let page = cx.colors().bg_primary;
        let custom_dim = PageBackdrop::global(cx).read(cx).options.dim;
        let mut content = div()
            .absolute()
            .top_0()
            .left_0()
            .w_full()
            .h(relative(0.5))
            .overflow_hidden();
        let mut dim = 0.;
        for layer in &self.layers {
            let visibility = layer.visibility();
            let opacity = if layer.art.dark_cover { 0.55 } else { 0.38 };
            content = content
                .child(Self::picture(&layer.art.base, opacity * 0.9 * visibility))
                .child(Self::picture(&layer.art.top, opacity * visibility));
            let layer_dim = if layer.art.dark_cover {
                0.06
            } else {
                custom_dim.unwrap_or(DEFAULT_DIM)
            };
            dim = f32::max(dim, layer_dim * visibility);
        }
        root.child(
            content
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .rounded_t(px(14.))
                        .bg(theme::black(dim)),
                )
                // the box's mask: solid at the top, 0.9 at 45%, gone at the bottom
                .child(fade(page, 0., 0.45, (0., 0.1)))
                .child(fade(page, 0.45, 1., (0.1, 1.))),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brightens_only_dark_covers() {
        assert_eq!(brightness(0.5), 1.);
        assert!((brightness(0.18) - 1.55).abs() < 1e-4);
        assert_eq!(brightness(0.), 2.54);
    }

    #[test]
    fn slices_keep_the_size_and_move_rows() {
        let source = RgbaImage::from_fn(64, 64, |_, y| {
            let v = if y < 32 { 255 } else { 0 };
            Rgba([v, v, v, 255])
        });
        let out = slice_shift(&source);
        assert_eq!(out.dimensions(), (64, 64));
        assert_eq!(out.get_pixel(20, 20)[3], 255);
        assert_eq!(crop(&out, 1.16).dimensions(), (55, 18));
    }
}

#[cfg(test)]
mod snapshot_tests {
    use std::time::Duration;

    use gpui::AppContext as _;
    use image::{Rgba, RgbaImage};

    use super::PageBackdropLayer;
    use crate::{
        snapshot::Snapshot,
        state::{PageBackdrop, page_backdrop::BackdropOptions},
        theme::ThemeMode,
    };

    #[test]
    #[ignore = "draws pictures"]
    fn snapshot_backdrop() {
        let path = std::env::temp_dir().join("resonance-backdrop-test.png");
        RgbaImage::from_fn(300, 300, |x, y| match (x < 150, y < 150) {
            (true, true) => Rgba([230, 60, 40, 255]),
            (false, true) => Rgba([40, 90, 220, 255]),
            (true, false) => Rgba([240, 190, 30, 255]),
            (false, false) => Rgba([30, 160, 90, 255]),
        })
        .save(&path)
        .expect("the cover is written");
        let mut shot = Snapshot::open(900., 600., ThemeMode::Dark, |window, cx| {
            cx.new(|cx| PageBackdropLayer::new(window, cx))
        });
        shot.update(|_, cx| {
            PageBackdrop::global(cx).update(cx, |store, cx| {
                let url = format!("file://{}", path.display());
                store.set_cover_url(Some(url.into()), BackdropOptions::default(), cx);
            })
        });
        shot.settle(Duration::from_secs(2));
        shot.save("backdrop-dark");
    }
}
