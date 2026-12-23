//! `ArtistBanner.tsx`: the photo across the page, fading into it, with a scrim under the name.
//! The fade and the two scrims of the original are composited into one stretched image.
//! The pictures are painted on canvases: `img()` in a box sized in percent takes the
//! picture's own aspect ratio and stops covering the banner.

use std::{
    collections::HashMap,
    sync::{Arc, LazyLock},
    time::Duration,
};

use gpui::{
    Animation, AnimationExt as _, AnyElement, App, Asset, Corners, Div, ObjectFit,
    ParentElement as _, RenderImage, SharedString, Styled as _, Window, canvas, div, px,
};
use image::{GenericImageView as _, Rgba, RgbaImage};
use parking_lot::Mutex;

use crate::{
    theme::ActiveTheme as _,
    util::{blur, color, cover},
};

/// Scroll distance over which the photo reaches full blur.
pub const BLUR_DISTANCE: f32 = 260.;
const BRIGHT: f32 = 0.55;
const SIDE: u32 = 128;
/// Longest side the photo is kept at.
const PHOTO_SIDE: u32 = 2400;

/// How bright the lower part of the photo is, where the text sits.
enum PhotoLuminance {}

impl Asset for PhotoLuminance {
    type Source = SharedString;
    type Output = f32;

    // the trait needs a `Send + 'static` future; an `async fn` would capture `&mut App`
    #[allow(clippy::manual_async_fn)]
    fn load(url: SharedString, _: &mut App) -> impl Future<Output = f32> + Send + 'static {
        async move { luminance(url.to_string()).await.unwrap_or(0.35) }
    }
}

async fn luminance(url: String) -> anyhow::Result<f32> {
    let image = blur::load_image(url).await?;
    blur::blocking(move || {
        let small = image.thumbnail_exact(32, 32);
        let pixels: Vec<u8> = small
            .view(0, 12, 32, 20)
            .pixels()
            .flat_map(|(_, _, pixel)| pixel.0)
            .collect();
        color::tone_from_pixels(&pixels).luminance
    })
    .await
}

/// The photo itself; `None` when it cannot be loaded.
enum Photo {}

impl Asset for Photo {
    type Source = SharedString;
    type Output = Option<Arc<RenderImage>>;

    // the trait needs a `Send + 'static` future; an `async fn` would capture `&mut App`
    #[allow(clippy::manual_async_fn)]
    fn load(url: SharedString, _: &mut App) -> impl Future<Output = Self::Output> + Send + 'static {
        async move { photo(url.to_string()).await.ok() }
    }
}

async fn photo(url: String) -> anyhow::Result<Arc<RenderImage>> {
    let image = blur::load_image(cover::sized(&url, PHOTO_SIDE)).await?;
    blur::blocking(move || {
        let image = if image.width().max(image.height()) > PHOTO_SIDE {
            image.thumbnail(PHOTO_SIDE, PHOTO_SIDE)
        } else {
            image
        };
        blur::render_image(image.to_rgba8())
    })
    .await
}

/// The blurred copy shown while scrolled.
enum BlurredPhoto {}

impl Asset for BlurredPhoto {
    type Source = SharedString;
    type Output = Option<Arc<RenderImage>>;

    // the trait needs a `Send + 'static` future; an `async fn` would capture `&mut App`
    #[allow(clippy::manual_async_fn)]
    fn load(url: SharedString, _: &mut App) -> impl Future<Output = Self::Output> + Send + 'static {
        async move { blur::blurred(url.to_string(), 1.2).await.ok() }
    }
}

/// Piecewise linear `stops` of (position, alpha) at `at`.
fn ramp(at: f32, stops: &[(f32, f32)]) -> f32 {
    let mut before = stops[0];
    if at <= before.0 {
        return before.1;
    }
    for &after in &stops[1..] {
        if at <= after.0 {
            let t = (at - before.0) / (after.0 - before.0).max(f32::EPSILON);
            return before.1 + (after.1 - before.1) * t;
        }
        before = after;
    }
    before.1
}

/// Alpha of the page color over the photo at (`x`, `y`), both 0..1 from the top left.
fn cover_alpha(x: f32, y: f32, dark: bool, bright: bool) -> f32 {
    // `mask-image`: the photo is whole down to 42%, gone at the bottom
    let faded = ramp(y, &[(0.42, 0.), (1., 1.)]);
    let up = 1. - y;
    let linear: &[(f32, f32)] = match (dark, bright) {
        (false, true) => &[(0., 1.), (0.42, 0.56), (0.78, 0.)],
        (false, false) => &[(0., 1.), (0.40, 0.84), (0.72, 0.36), (1., 0.)],
        (true, true) => &[(0., 1.), (0.44, 0.68), (0.76, 0.20), (1., 0.)],
        (true, false) => &[(0., 1.), (0.46, 0.36), (0.80, 0.)],
    };
    // `radial-gradient(ellipse 75% 85% at 18% 82%, …)`
    let radial: Option<(f32, f32)> = match (dark, bright) {
        (false, false) => Some((0.72, 0.28)),
        (true, true) => Some((0.65, 0.25)),
        _ => None,
    };
    let radial = radial.map_or(0., |(center, middle)| {
        let distance = ((x - 0.18) / 0.75).hypot((y - 0.82) / 0.85);
        ramp(distance, &[(0., center), (0.52, middle), (0.82, 0.)])
    });
    1. - (1. - faded) * (1. - ramp(up, linear)) * (1. - radial)
}

/// The scrims already painted, by page color and the two flags.
type Scrims = HashMap<(u32, bool, bool), Arc<RenderImage>>;

fn scrim(page: gpui::Hsla, dark: bool, bright: bool) -> Arc<RenderImage> {
    static MADE: LazyLock<Mutex<Scrims>> = LazyLock::new(Default::default);
    let rgb = gpui::Rgba::from(page);
    let channel = |value: f32| (value * 255.).round() as u8;
    let (r, g, b) = (channel(rgb.r), channel(rgb.g), channel(rgb.b));
    let key = (u32::from_be_bytes([0, r, g, b]), dark, bright);
    MADE.lock()
        .entry(key)
        .or_insert_with(|| {
            let last = (SIDE - 1) as f32;
            blur::render_image(RgbaImage::from_fn(SIDE, SIDE, |x, y| {
                let alpha = cover_alpha(x as f32 / last, y as f32 / last, dark, bright);
                Rgba([r, g, b, channel(alpha)])
            }))
        })
        .clone()
}

/// `image` over the whole box, stretched or cropped as `fit` says.
fn stretched(image: Arc<RenderImage>, fit: ObjectFit) -> Div {
    div().absolute().inset_0().child(
        canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                let target = match fit {
                    // the edge texels of a stretched picture would let the photo through:
                    // they are pushed outside the box
                    ObjectFit::Fill => bounds.dilate(px(3.)),
                    _ => fit.get_bounds(bounds, image.size(0)),
                };
                // a picture that cannot be uploaded leaves the page color
                let _ = window.paint_image(bounds, target, Corners::default(), image, 0, false);
            },
        )
        .size_full(),
    )
}

pub struct ArtistBanner {
    pub image_url: Option<SharedString>,
    pub title: AnyElement,
    pub subtitle: Option<AnyElement>,
    pub actions: AnyElement,
    /// The latest release, at the bottom right.
    pub aside: Option<AnyElement>,
    /// How far the page is scrolled, in pixels.
    pub scrolled: f32,
}

impl ArtistBanner {
    pub fn render(self, window: &mut Window, cx: &mut App) -> Div {
        let page = cx.colors().bg_primary;
        let dark = cx.theme().is_dark;
        let wide = window.viewport_size().width >= px(1024.);
        let k = (self.scrolled / BLUR_DISTANCE).clamp(0., 1.);

        let mut photo = div().absolute().inset_0().overflow_hidden();
        match self.image_url {
            Some(url) => {
                let luminance = window.use_asset::<PhotoLuminance>(&url, cx);
                match window.use_asset::<Photo>(&url, cx) {
                    Some(Some(sharp)) => {
                        photo = photo.child(stretched(sharp, ObjectFit::Cover).with_animation(
                            "banner-photo",
                            Animation::new(Duration::from_millis(220)),
                            |layer, delta| layer.opacity(delta),
                        ));
                    }
                    Some(None) => photo = photo.bg(cx.colors().bg_elevated),
                    None => {
                        photo = photo.child(crate::ui::pulse(
                            "banner-placeholder",
                            div().size_full().bg(cx.colors().border_alpha_14),
                        ));
                    }
                }
                if let Some(Some(blurred)) = window.use_asset::<BlurredPhoto>(&url, cx)
                    && k > 0.
                {
                    photo = photo.child(stretched(blurred, ObjectFit::Cover).opacity(k));
                }
                if let Some(luminance) = luminance {
                    let image = scrim(page, dark, luminance >= BRIGHT);
                    photo = photo.child(
                        stretched(image, ObjectFit::Fill).with_animation(
                            "banner-scrim",
                            Animation::new(Duration::from_millis(450))
                                .with_easing(crate::util::ease::out_quint_ui()),
                            |scrim, delta| scrim.opacity(delta),
                        ),
                    );
                }
            }
            None => {
                photo = photo
                    .bg(cx.colors().bg_elevated)
                    .child(stretched(scrim(page, dark, false), ObjectFit::Fill));
            }
        }

        let column = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .child(div().min_w_0().child(self.title))
            .children(
                self.subtitle
                    .map(|subtitle| div().mt(px(6.)).min_w_0().child(subtitle)),
            )
            .child(
                div()
                    .mt(px(16.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(self.actions),
            );

        div()
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .justify_end()
            // a definite height: the pictures inside are sized in percent of it
            .h(px(340.))
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .child(photo)
            .child(
                div()
                    .relative()
                    .flex()
                    .items_end()
                    .gap(px(32.))
                    .min_w_0()
                    .px(px(24.))
                    .pb(px(20.))
                    .child(column)
                    .children(
                        self.aside
                            .filter(|_| wide)
                            .map(|aside| div().w(px(320.)).flex_none().child(aside)),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::cover_alpha;

    #[test]
    fn the_bottom_is_the_page() {
        for dark in [false, true] {
            for bright in [false, true] {
                assert_eq!(cover_alpha(0.9, 1., dark, bright), 1.);
                assert!(cover_alpha(0.9, 0., dark, bright) < 0.01);
            }
        }
    }
}
