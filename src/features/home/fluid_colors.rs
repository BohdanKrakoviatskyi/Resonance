//! Port of `lib/extractFluidColors.ts` and `lib/colorAnalysis.ts`: the tint of a mix cover.

use image::{DynamicImage, imageops::FilterType};

use crate::util::color::{hsl_to_rgb, rgb_to_hsl};

/// The gradient color and the logo color of a cover.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FluidColors {
    pub color1: [u8; 3],
    pub logo: [u8; 3],
}

pub const DEFAULT: FluidColors = FluidColors {
    color1: [20, 22, 28],
    logo: [235, 242, 250],
};

#[derive(Clone, Copy, Default)]
struct Bucket {
    count: f32,
    saturation: f32,
    hue: f32,
}

fn best(buckets: &[Bucket; 12], exclude: Option<usize>) -> Option<usize> {
    let threshold = exclude.map_or(0., |at| buckets[at].count * 0.2);
    let mut found = None;
    let mut top = -1.;
    for (at, bucket) in buckets.iter().enumerate() {
        if exclude.is_some_and(|skip| {
            let diff = at.abs_diff(skip);
            diff.min(12 - diff) < 2
        }) {
            continue;
        }
        if bucket.count == 0. || bucket.count < threshold {
            continue;
        }
        let score = bucket.count * (0.3 + bucket.saturation / bucket.count * 0.7);
        if score > top {
            top = score;
            found = Some(at);
        }
    }
    found
}

pub fn extract(image: &DynamicImage) -> FluidColors {
    let small = image.resize_exact(48, 48, FilterType::Triangle).to_rgba8();
    let mut buckets = [Bucket::default(); 12];
    let (mut colored, mut total, mut dark_count) = (0u32, 0u32, 0u32);
    let mut dark = [0u32; 3];
    for pixel in small.pixels() {
        let [r, g, b, a] = pixel.0;
        if a < 128 {
            continue;
        }
        total += 1;
        let (h, s, l) = rgb_to_hsl(r, g, b);
        if l < 0.25 {
            for (sum, value) in dark.iter_mut().zip([r, g, b]) {
                *sum += u32::from(value);
            }
            dark_count += 1;
        }
        if s >= 0.16 && (0.12..=0.88).contains(&l) {
            colored += 1;
            let bucket = &mut buckets[((h * 12.) as usize).min(11)];
            bucket.count += 1.;
            bucket.saturation += s;
            bucket.hue += h;
        }
    }
    if total == 0 {
        return DEFAULT;
    }
    if (colored as f32) / (total as f32) < 0.05 {
        let color1 = if dark_count > 0 {
            dark.map(|sum| (sum as f32 / dark_count as f32).round().min(30.) as u8)
        } else {
            [18, 20, 24]
        };
        return FluidColors {
            color1,
            logo: DEFAULT.logo,
        };
    }
    let Some(first) = best(&buckets, None) else {
        return DEFAULT;
    };
    let dominant = buckets[first];
    let hue = dominant.hue / dominant.count;
    let saturation = dominant.saturation / dominant.count;
    let logo = hsl_to_rgb(hue, (saturation * 0.7).min(0.45), 0.88);
    let color1 = match best(&buckets, Some(first)) {
        Some(second) => {
            let second = buckets[second];
            hsl_to_rgb(
                second.hue / second.count,
                (second.saturation / second.count * 0.85).max(0.35),
                0.24,
            )
        }
        None => hsl_to_rgb(hue, (saturation * 0.9).max(0.35), 0.24),
    };
    FluidColors { color1, logo }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};

    fn flat(color: [u8; 3]) -> DynamicImage {
        let [r, g, b] = color;
        DynamicImage::ImageRgba8(RgbaImage::from_pixel(8, 8, Rgba([r, g, b, 255])))
    }

    #[test]
    fn a_red_cover_tints_dark_red_and_a_grey_one_stays_neutral() {
        let red = extract(&flat([220, 30, 30]));
        assert!(red.color1[0] > red.color1[1] * 2);
        assert!(red.logo[0] > 200);
        let grey = extract(&flat([40, 40, 40]));
        assert_eq!(grey.color1, [30, 30, 30]);
        assert_eq!(grey.logo, DEFAULT.logo);
    }
}
