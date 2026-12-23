//! A picture printed in the two inks of the window: photographs of artists, covers of mixes.

use std::sync::Arc;

use gpui::{
    App, Asset, IntoElement, ObjectFit, ParentElement as _, RenderImage, RenderOnce, SharedString,
    Styled as _, StyledImage as _, Window, div, img,
};
use image::imageops::FilterType;

use crate::{
    inks::{self, Lab},
    state::Press,
    theme::ActiveTheme as _,
    util::{blur, cover},
};

/// The picture as shares of the ink, dark and light spread over the whole range.
enum Plate {}

impl Asset for Plate {
    type Source = (SharedString, u32);
    type Output = Option<Arc<image::GrayImage>>;

    fn load(
        (url, pixels): Self::Source,
        _: &mut App,
    ) -> impl Future<Output = Self::Output> + Send + 'static {
        async move {
            let source = cover::sized(&url, pixels);
            let work = async {
                let image = blur::load_image(source).await?;
                blur::blocking(move || {
                    // a tall portrait keeps its upper part, where the face is
                    let tallest = (image.width() as f32 * 1.1) as u32;
                    let image = match image.height() > tallest {
                        true => image.crop_imm(
                            0,
                            (image.height() - tallest) / 5,
                            image.width(),
                            tallest,
                        ),
                        false => image,
                    };
                    let gray = image
                        .resize(pixels, pixels, FilterType::Triangle)
                        .to_luma8();
                    Arc::new(stretched(gray))
                })
                .await
            };
            work.await
                .inspect_err(|error: &anyhow::Error| log::warn!("ink print: {error}"))
                .ok()
        }
    }
}

/// Spreads the gray values between the 4th and the 96th percentile over 0..255.
fn stretched(mut gray: image::GrayImage) -> image::GrayImage {
    let mut counts = [0u32; 256];
    for pixel in gray.pixels() {
        counts[pixel[0] as usize] += 1;
    }
    let total = gray.width() * gray.height();
    let at = |share: f32| {
        let mut left = (total as f32 * share) as u32;
        let found = counts.iter().position(|count| {
            let here = *count >= left;
            left = left.saturating_sub(*count);
            here
        });
        found.unwrap_or(255) as f32
    };
    let (low, high) = (at(0.04), at(0.96));
    let range = (high - low).max(24.);
    for pixel in gray.pixels_mut() {
        pixel[0] = ((f32::from(pixel[0]) - low) / range * 255.).clamp(0., 255.) as u8;
    }
    gray
}

/// The plate printed with `dark` in its shadows and `light` in its lights.
fn printed(plate: &image::GrayImage, dark: Lab, light: Lab) -> Arc<RenderImage> {
    let tones: Vec<[u8; 3]> = (0..=255u16)
        .map(|gray| dark.mix(light, f32::from(gray) / 255.).rgb())
        .collect();
    let image = image::RgbaImage::from_fn(plate.width(), plate.height(), |x, y| {
        let [r, g, b] = tones[plate.get_pixel(x, y)[0] as usize];
        image::Rgba([r, g, b, 255])
    });
    blur::render_image(image)
}

/// The last print of one cover and the inks it was made with.
#[derive(Default)]
struct Kept(Option<(SharedString, inks::Inks, Arc<RenderImage>)>);

/// A print that fills its box. While the picture loads the box is a tint of the ink.
#[derive(IntoElement)]
pub struct InkPrint {
    id: SharedString,
    url: SharedString,
    pixels: u32,
}

impl InkPrint {
    /// `pixels` is the longest side the picture is prepared at.
    pub fn new(id: impl Into<SharedString>, url: impl Into<SharedString>, pixels: u32) -> Self {
        Self {
            id: id.into(),
            url: url.into(),
            pixels,
        }
    }
}

impl RenderOnce for InkPrint {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let plate = if self.url.is_empty() {
            None
        } else {
            window
                .use_asset::<Plate>(&(self.url.clone(), self.pixels), cx)
                .flatten()
        };
        let theme = cx.theme();
        let inks = if theme.is_dark {
            theme.print.dark
        } else {
            theme.print.light
        };
        let kept = window.use_keyed_state(self.id, cx, |_, _| Kept::default());
        // while the window is being reprinted the old print stays: it is made anew once, at the end
        let settled = !Press::global(cx).read(cx).is_running();
        let picture = plate.map(|plate| {
            if let Some((url, with, picture)) = &kept.read(cx).0
                && *url == self.url
                && (*with == inks || !settled)
            {
                return picture.clone();
            }
            // the shadows stay a step away from the ground, so the card keeps its edges
            let (dark, light) = if inks.ground.l < inks.ink.l {
                (
                    inks.ground.mix(inks.ink, 0.1),
                    inks.ink.mix(inks.ground, 0.25),
                )
            } else {
                (inks.ink, inks.ground.mix(inks.ink, 0.14))
            };
            let picture = printed(&plate, dark, light);
            let print = (self.url.clone(), inks, picture.clone());
            kept.update(cx, |kept, _| kept.0 = Some(print));
            picture
        });
        div()
            .size_full()
            .overflow_hidden()
            .bg(cx.colors().fill_hover)
            .children(picture.map(|picture| img(picture).size_full().object_fit(ObjectFit::Cover)))
    }
}

#[cfg(test)]
mod tests {
    use super::stretched;

    #[test]
    fn a_flat_picture_gets_its_full_range() {
        let gray = image::GrayImage::from_fn(64, 64, |x, _| image::Luma([100 + x as u8]));
        let gray = stretched(gray);
        let (low, high) = gray
            .pixels()
            .fold((255, 0), |(l, h), p| (p[0].min(l), p[0].max(h)));
        assert_eq!((low, high), (0, 255));
    }
}
