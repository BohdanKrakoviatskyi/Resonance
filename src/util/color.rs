//! Color maths of `src/shared/lib`: `color.ts`, `hsvColor.ts`, `imageTone.ts`, and the colors of a cover.

use std::{f32::consts::TAU, future::Future, sync::LazyLock};

use gpui::{Hsla, Rgba};
use image::{DynamicImage, RgbaImage, imageops::FilterType};
use parking_lot::Mutex;

use super::blur::{Lru, blocking, load_image};

/// `rgb()` with an alpha, as a GPUI color.
pub fn rgb_alpha(rgb: [u8; 3], alpha: f32) -> Hsla {
    Rgba {
        r: f32::from(rgb[0]) / 255.,
        g: f32::from(rgb[1]) / 255.,
        b: f32::from(rgb[2]) / 255.,
        a: alpha,
    }
    .into()
}

/// Hue, saturation and lightness, all 0..1.
pub fn rgb_to_hsl(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let (r, g, b) = (
        f32::from(r) / 255.,
        f32::from(g) / 255.,
        f32::from(b) / 255.,
    );
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.;
    if max == min {
        return (0., 0., l);
    }
    let d = max - min;
    let s = if l > 0.5 {
        d / (2. - max - min)
    } else {
        d / (max + min)
    };
    let h = if max == r {
        (g - b) / d + if g < b { 6. } else { 0. }
    } else if max == g {
        (b - r) / d + 2.
    } else {
        (r - g) / d + 4.
    };
    (h / 6., s, l)
}

/// The inverse of [`rgb_to_hsl`].
pub fn hsl_to_rgb(h: f32, s: f32, l: f32) -> [u8; 3] {
    let byte = |v: f32| (v * 255.).round().clamp(0., 255.) as u8;
    if s == 0. {
        return [byte(l); 3];
    }
    let q = if l < 0.5 { l * (1. + s) } else { l + s - l * s };
    let p = 2. * l - q;
    let channel = |mut t: f32| {
        if t < 0. {
            t += 1.;
        }
        if t > 1. {
            t -= 1.;
        }
        if t < 1. / 6. {
            p + (q - p) * 6. * t
        } else if t < 0.5 {
            q
        } else if t < 2. / 3. {
            p + (q - p) * (2. / 3. - t) * 6.
        } else {
            p
        }
    };
    [
        byte(channel(h + 1. / 3.)),
        byte(channel(h)),
        byte(channel(h - 1. / 3.)),
    ]
}

/// Hue in degrees, saturation and value 0..1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hsv {
    pub h: f32,
    pub s: f32,
    pub v: f32,
}

/// `#rrggbb` as bytes.
pub fn parse_hex(hex: &str) -> Option<[u8; 3]> {
    let digits = hex.strip_prefix('#')?;
    if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let value = u32::from_str_radix(digits, 16).ok()?;
    Some([(value >> 16) as u8, (value >> 8) as u8, value as u8])
}

/// Whether `value` is `#rrggbb`.
pub fn is_hex_color(value: &str) -> bool {
    parse_hex(value).is_some()
}

/// `#RRGGBB`.
pub fn hsv_to_hex(Hsv { h, s, v }: Hsv) -> String {
    let hue = h.rem_euclid(360.);
    let channel = |n: f32| {
        let k = (n + hue / 60.) % 6.;
        let value = v - v * s * k.min(4. - k).min(1.).max(0.);
        (value * 255.).round() as u8
    };
    format!("#{:02X}{:02X}{:02X}", channel(5.), channel(3.), channel(1.))
}

/// HSV of `#rrggbb`; black for anything else.
pub fn hex_to_hsv(hex: &str) -> Hsv {
    let [r, g, b] = parse_hex(hex)
        .unwrap_or_default()
        .map(|c| f32::from(c) / 255.);
    let max = r.max(g).max(b);
    let delta = max - r.min(g).min(b);
    let mut h = 0.;
    if delta > 0. {
        h = if max == r {
            ((g - b) / delta) % 6.
        } else if max == g {
            (b - r) / delta + 2.
        } else {
            (r - g) / delta + 4.
        };
        h = (h * 60. + 360.) % 360.;
    }
    Hsv {
        h,
        s: if max == 0. { 0. } else { delta / max },
        v: max,
    }
}

/// WCAG relative luminance of `#rrggbb`.
pub fn relative_luminance(hex: &str) -> f32 {
    let linear = |channel: u8| {
        let c = f32::from(channel) / 255.;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let [r, g, b] = parse_hex(hex).unwrap_or_default();
    0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
}

fn square(image: &DynamicImage, side: u32) -> RgbaImage {
    image
        .resize_exact(side, side, FilterType::Triangle)
        .to_rgba8()
}

/// The most vivid mid-tone of the image, darkened to a deep fill (`extractDarkDominantRgb`).
pub fn extract_dark_dominant(image: &DynamicImage) -> [u8; 3] {
    let pixels = square(image, 32);
    let mut sum = [0u32; 3];
    let mut count = 0u32;
    let mut best = [35u8, 35, 42];
    let mut best_score = -1.0f32;
    for pixel in pixels.pixels() {
        let [r, g, b, a] = pixel.0;
        if a < 128 {
            continue;
        }
        let diff = f32::from(r.max(g).max(b) - r.min(g).min(b));
        let lum = 0.299 * f32::from(r) + 0.587 * f32::from(g) + 0.114 * f32::from(b);
        if !(15. ..=240.).contains(&lum) {
            continue;
        }
        let score = diff * (1. - (lum - 128.).abs() / 140.);
        if score > best_score {
            best_score = score;
            best = [r, g, b];
        }
        sum[0] += u32::from(r);
        sum[1] += u32::from(g);
        sum[2] += u32::from(b);
        count += 1;
    }
    if best_score <= 8. && count > 0 {
        best = sum.map(|channel| (f64::from(channel) / f64::from(count)).round() as u8);
    }
    let (h, s, _) = rgb_to_hsl(best[0], best[1], best[2]);
    hsl_to_rgb(h, (s * 1.15).clamp(0.4, 0.85), 0.17)
}

const HUE_BUCKETS: usize = 24;

/// The hue that covers most of the image as a deep fill for a page header; `None` for a
/// fully transparent image (`extractBannerRgb`).
pub fn extract_banner_rgb(image: &DynamicImage) -> Option<[u8; 3]> {
    let pixels = square(image, 48);
    let mut weight = [0.0f32; HUE_BUCKETS];
    let mut sat = [0.0f32; HUE_BUCKETS];
    let mut hue_x = [0.0f32; HUE_BUCKETS];
    let mut hue_y = [0.0f32; HUE_BUCKETS];
    let (mut total, mut colored) = (0u32, 0u32);
    for pixel in pixels.pixels() {
        let [r, g, b, a] = pixel.0;
        if a < 128 {
            continue;
        }
        total += 1;
        let (h, s, l) = rgb_to_hsl(r, g, b);
        if s < 0.2 || !(0.1..=0.9).contains(&l) {
            continue;
        }
        colored += 1;
        let w = s * (1. - (l - 0.5).abs());
        let bucket = ((h * HUE_BUCKETS as f32) as usize).min(HUE_BUCKETS - 1);
        weight[bucket] += w;
        sat[bucket] += s * w;
        // hue is circular, so it is averaged as an angle
        hue_x[bucket] += (h * TAU).cos() * w;
        hue_y[bucket] += (h * TAU).sin() * w;
    }
    if total == 0 {
        return None;
    }
    if (colored as f32) / (total as f32) < 0.06 {
        return Some(hsl_to_rgb(0., 0., 0.22));
    }
    let mut best = 0;
    let mut best_score = -1.0f32;
    for b in 0..HUE_BUCKETS {
        let prev = weight[(b + HUE_BUCKETS - 1) % HUE_BUCKETS];
        let next = weight[(b + 1) % HUE_BUCKETS];
        let score = weight[b] + 0.5 * (prev + next);
        if score > best_score {
            best_score = score;
            best = b;
        }
    }
    let (mut x, mut y, mut w, mut s) = (0., 0., 0., 0.);
    for offset in [HUE_BUCKETS - 1, 0, 1] {
        let k = (best + offset) % HUE_BUCKETS;
        x += hue_x[k];
        y += hue_y[k];
        w += weight[k];
        s += sat[k];
    }
    let hue = (f32::atan2(y, x) / TAU).rem_euclid(1.);
    let average = if w > 0. { s / w } else { 0.5 };
    Some(hsl_to_rgb(hue, (average * 1.2).clamp(0.5, 0.8), 0.27))
}

/// The same hue as a pale tint for the light theme.
pub fn light_banner_rgb(deep: [u8; 3]) -> [u8; 3] {
    let (h, s, _) = rgb_to_hsl(deep[0], deep[1], deep[2]);
    hsl_to_rgb(h, s.min(0.6) * 0.85, 0.84)
}

/// Brightness and colorfulness of a picture (`ImageTone`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ImageTone {
    pub luminance: f32,
    pub colorfulness: f32,
    pub hue: Option<f32>,
}

/// `toneFromPixels` over RGBA bytes.
pub fn tone_from_pixels(data: &[u8]) -> ImageTone {
    let (mut luma, mut sat, mut hue_x, mut hue_y) = (0., 0., 0.0f32, 0.0f32);
    let (mut pixels, mut saturated) = (0u32, 0u32);
    for &[r, g, b, a] in data.as_chunks::<4>().0 {
        if a < 128 {
            continue;
        }
        pixels += 1;
        luma += (0.2126 * f32::from(r) + 0.7152 * f32::from(g) + 0.0722 * f32::from(b)) / 255.;
        let (h, s, l) = rgb_to_hsl(r, g, b);
        if l > 0.1 && l < 0.9 {
            sat += s;
            saturated += 1;
            hue_x += (h * TAU).cos() * s;
            hue_y += (h * TAU).sin() * s;
        }
    }
    if pixels == 0 {
        return ImageTone::default();
    }
    ImageTone {
        luminance: luma / pixels as f32,
        colorfulness: if saturated > 0 {
            sat / saturated as f32 * (saturated as f32 / pixels as f32)
        } else {
            0.
        },
        hue: (hue_x.abs() + hue_y.abs() > 1e-6).then(|| (f32::atan2(hue_y, hue_x) / TAU + 1.) % 1.),
    }
}

/// How lively a tinted surface should be for this tone, 0..1.
pub fn vividness(tone: ImageTone) -> f32 {
    let brightness = ((tone.luminance - 0.18) / 0.3).clamp(0., 1.);
    let color = (tone.colorfulness / 0.4).clamp(0., 1.);
    brightness * (0.35 + 0.65 * color)
}

/// A header fill in both themes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BannerColors {
    pub dark: [u8; 3],
    pub light: [u8; 3],
}

static DOMINANT: LazyLock<Mutex<Lru<String, [u8; 3]>>> = LazyLock::new(|| Mutex::new(Lru::new(64)));
static BANNER: LazyLock<Mutex<Lru<String, BannerColors>>> =
    LazyLock::new(|| Mutex::new(Lru::new(64)));

/// [`extract_dark_dominant`] of the image at `url`, cached.
pub fn dominant(url: String) -> impl Future<Output = anyhow::Result<[u8; 3]>> {
    async move {
        if let Some(found) = DOMINANT.lock().get(&url) {
            return Ok(found);
        }
        let image = load_image(url.clone()).await?;
        let color = blocking(move || extract_dark_dominant(&image)).await?;
        DOMINANT.lock().insert(url, color);
        Ok(color)
    }
}

/// Banner colors already read for `url`.
pub fn cached_banner(url: &str) -> Option<BannerColors> {
    BANNER.lock().get(&url.to_owned())
}

/// The banner colors of the image at `url`, cached (`useBannerColor`).
pub fn banner(url: String) -> impl Future<Output = anyhow::Result<BannerColors>> {
    async move {
        if let Some(found) = cached_banner(&url) {
            return Ok(found);
        }
        let image = load_image(url.clone()).await?;
        let deep = blocking(move || extract_banner_rgb(&image))
            .await?
            .ok_or_else(|| anyhow::anyhow!("the image is transparent"))?;
        let colors = BannerColors {
            dark: deep,
            light: light_banner_rgb(deep),
        };
        BANNER.lock().insert(url, colors);
        Ok(colors)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(rgb: [u8; 3]) -> DynamicImage {
        DynamicImage::ImageRgba8(RgbaImage::from_pixel(
            8,
            8,
            image::Rgba([rgb[0], rgb[1], rgb[2], 255]),
        ))
    }

    #[test]
    fn hsl_round_trip() {
        for rgb in [[255, 0, 0], [12, 200, 90], [83, 77, 255], [128, 128, 128]] {
            let (h, s, l) = rgb_to_hsl(rgb[0], rgb[1], rgb[2]);
            assert_eq!(hsl_to_rgb(h, s, l), rgb);
        }
    }

    #[test]
    fn hsv_round_trip() {
        for hex in ["#FF0000", "#DCF4CA", "#000000", "#4D71FF"] {
            assert_eq!(hsv_to_hex(hex_to_hsv(hex)), hex);
        }
        assert!(!is_hex_color("#fff"));
        assert!((relative_luminance("#FFFFFF") - 1.).abs() < 1e-4);
    }

    #[test]
    fn dominant_is_a_dark_tone_of_the_same_hue() {
        let [r, g, b] = extract_dark_dominant(&solid([200, 40, 40]));
        assert!(r > g && r > b && r < 100, "{r} {g} {b}");
    }

    #[test]
    fn colorless_banner_is_neutral() {
        assert_eq!(extract_banner_rgb(&solid([90, 90, 90])), Some([56, 56, 56]));
    }
}
