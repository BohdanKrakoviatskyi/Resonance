//! The two inks the window is printed in: a ground and what stands on it, both read off a cover.
//! docs/DESIGN.md explains the rule; the maths is OKLab.

use std::{
    f32::consts::{PI, TAU},
    future::Future,
    sync::LazyLock,
};

use gpui::{Hsla, Rgba};
use image::{DynamicImage, imageops::FilterType};
use parking_lot::Mutex;

use crate::util::{
    blur::{Lru, blocking, load_image},
    color::parse_hex,
};

/// A color in OKLab.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lab {
    pub l: f32,
    a: f32,
    b: f32,
}

fn to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn from_linear(c: f32) -> f32 {
    let c = c.clamp(0., 1.);
    if c <= 0.0031308 {
        12.92 * c
    } else {
        1.055 * c.powf(1. / 2.4) - 0.055
    }
}

impl Lab {
    pub fn from_rgb(rgb: [u8; 3]) -> Self {
        let [r, g, b] = rgb.map(|c| to_linear(f32::from(c) / 255.));
        let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
        let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
        let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
        Self {
            l: 0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
            a: 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
            b: 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
        }
    }

    fn chroma(self) -> f32 {
        self.a.hypot(self.b)
    }

    /// Radians, 0..TAU.
    fn hue(self) -> f32 {
        self.b.atan2(self.a).rem_euclid(TAU)
    }

    fn linear(self) -> [f32; 3] {
        let l = (self.l + 0.396_337_78 * self.a + 0.215_803_76 * self.b).powi(3);
        let m = (self.l - 0.105_561_346 * self.a - 0.063_854_17 * self.b).powi(3);
        let s = (self.l - 0.089_484_18 * self.a - 1.291_485_5 * self.b).powi(3);
        [
            4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s,
            -1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s,
            -0.004_196_086 * l - 0.703_418_6 * m + 1.707_614_7 * s,
        ]
    }

    /// The color of this lightness and hue with as much of `chroma` as a screen can show.
    fn fitted(l: f32, mut chroma: f32, hue: f32) -> Self {
        loop {
            let lab = Self {
                l,
                a: chroma * hue.cos(),
                b: chroma * hue.sin(),
            };
            let fits = lab.linear().iter().all(|c| (-0.002..=1.002).contains(c));
            if fits || chroma <= 0. {
                return lab;
            }
            chroma = (chroma - 0.004).max(0.);
        }
    }

    pub fn mix(self, other: Self, t: f32) -> Self {
        let mix = |from: f32, to: f32| from + (to - from) * t;
        Self {
            l: mix(self.l, other.l),
            a: mix(self.a, other.a),
            b: mix(self.b, other.b),
        }
    }

    pub fn rgb(self) -> [u8; 3] {
        self.linear().map(|c| (from_linear(c) * 255.).round() as u8)
    }

    pub fn color(self) -> Hsla {
        let [r, g, b] = self.linear().map(from_linear);
        Rgba { r, g, b, a: 1. }.into()
    }

    #[cfg(test)]
    fn luminance(self) -> f32 {
        let [r, g, b] = self.linear().map(|c| c.clamp(0., 1.));
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }
}

/// A ground and the ink on it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Inks {
    pub ground: Lab,
    pub ink: Lab,
}

impl Inks {
    fn mix(self, other: Self, t: f32) -> Self {
        Self {
            ground: self.ground.mix(other.ground, t),
            ink: self.ink.mix(other.ink, t),
        }
    }
}

/// One cover's inks for both themes: deep ground with a light ink, or the reverse of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Print {
    pub dark: Inks,
    pub light: Inks,
}

/// Hues between these make mud when they are dark, so such a ground keeps little color.
const MUD: std::ops::Range<f32> = 75. ..125.;
const BUCKETS: usize = 24;
/// Below this much color per pixel a cover counts as black and white.
const COLORLESS: f32 = 0.012;

/// A hue the cover has a lot of, with its average chroma and lightness.
#[derive(Clone, Copy)]
struct Peak {
    hue: f32,
    chroma: f32,
    l: f32,
}

impl Print {
    /// What the player wears while nothing has been played.
    pub fn house() -> Self {
        Self::of_peaks(
            Peak {
                hue: 0.36,
                chroma: 0.12,
                l: 0.42,
            },
            Peak {
                hue: 0.85,
                chroma: 0.105,
                l: 0.8,
            },
        )
    }

    /// Black on white, or white on black.
    pub fn mono() -> Self {
        let grey = |l: f32| Lab { l, a: 0.001, b: 0.003 };
        Self {
            dark: Inks {
                ground: grey(0.19),
                ink: grey(0.95),
            },
            light: Inks {
                ground: grey(0.93),
                ink: grey(0.19),
            },
        }
    }

    /// Both inks from one picked color.
    pub fn of_hex(hex: &str) -> Self {
        let Some(rgb) = parse_hex(hex) else {
            return Self::house();
        };
        let lab = Lab::from_rgb(rgb);
        if lab.chroma() < 0.02 {
            return Self::mono();
        }
        let peak = Peak {
            hue: lab.hue(),
            chroma: lab.chroma(),
            l: lab.l,
        };
        Self::of_peaks(peak, peak)
    }

    /// The two hues that cover most of the picture; the darker of them becomes the ground.
    pub fn of_image(image: &DynamicImage) -> Self {
        let pixels = image.resize_exact(48, 48, FilterType::Triangle).to_rgba8();
        let labs: Vec<Lab> = pixels
            .pixels()
            .filter(|pixel| pixel.0[3] >= 128)
            .map(|pixel| Lab::from_rgb([pixel.0[0], pixel.0[1], pixel.0[2]]))
            .collect();
        // grey has no say
        let weight = |lab: &Lab| (lab.chroma() - 0.02).max(0.);
        let mut bins = [0.0f32; BUCKETS];
        for lab in &labs {
            let bin = (lab.hue() / TAU * BUCKETS as f32) as usize % BUCKETS;
            bins[bin] += weight(lab);
        }
        if labs.is_empty() || bins.iter().sum::<f32>() / (labs.len() as f32) < COLORLESS {
            return Self::mono();
        }
        let smooth: [f32; BUCKETS] = std::array::from_fn(|i| {
            bins[i] + 0.5 * (bins[(i + 1) % BUCKETS] + bins[(i + BUCKETS - 1) % BUCKETS])
        });
        let strongest = |allowed: &dyn Fn(usize) -> bool| {
            (0..BUCKETS)
                .filter(|&i| allowed(i))
                .max_by(|&i, &j| smooth[i].total_cmp(&smooth[j]))
        };
        let peak = |bin: usize| {
            let center = (bin as f32 + 0.5) * TAU / BUCKETS as f32;
            let (mut x, mut y, mut chroma, mut l, mut sum) = (0., 0., 0., 0., 0.);
            for lab in &labs {
                let off = (lab.hue() - center + PI).rem_euclid(TAU) - PI;
                if off.abs() < 0.45 {
                    let w = weight(lab);
                    x += w * lab.hue().cos();
                    y += w * lab.hue().sin();
                    chroma += w * lab.chroma();
                    l += w * lab.l;
                    sum += w;
                }
            }
            let sum = sum.max(f32::EPSILON);
            Peak {
                hue: y.atan2(x),
                chroma: chroma / sum,
                l: l / sum,
            }
        };
        let first = strongest(&|_| true).unwrap_or(0);
        // another hue, at least 45 degrees away and not just a speck
        let second = strongest(&|i| {
            let apart = i.abs_diff(first);
            apart.min(BUCKETS - apart) >= 3
        })
        .filter(|&i| smooth[i] > 0.1 * smooth[first]);
        let one = peak(first);
        match second.map(peak) {
            None => Self::of_peaks(one, one),
            Some(two) if one.l <= two.l + 0.12 => Self::of_peaks(one, two),
            Some(two) => Self::of_peaks(two, one),
        }
    }

    fn of_peaks(ground: Peak, ink: Peak) -> Self {
        let muddy = MUD.contains(&ground.hue.rem_euclid(TAU).to_degrees());
        let (deep_l, deep_c) = if muddy {
            ((ground.l * 0.5).clamp(0.2, 0.27), 0.04)
        } else {
            (
                (ground.l * 0.62).clamp(0.23, 0.37),
                (ground.chroma * 0.95).clamp(0.045, 0.13),
            )
        };
        Self {
            dark: Inks {
                ground: Lab::fitted(deep_l, deep_c, ground.hue),
                ink: Lab::fitted(0.87, ink.chroma.clamp(0.06, 0.13), ink.hue),
            },
            light: Inks {
                ground: Lab::fitted(ink.l.clamp(0.81, 0.88), ink.chroma.clamp(0.05, 0.12), ink.hue),
                ink: Lab::fitted(
                    (ground.l * 0.5).clamp(0.22, 0.28),
                    ground.chroma.clamp(0.04, 0.12),
                    ground.hue,
                ),
            },
        }
    }

    pub fn mix(self, other: Self, t: f32) -> Self {
        Self {
            dark: self.dark.mix(other.dark, t),
            light: self.light.mix(other.light, t),
        }
    }
}

static PRINTS: LazyLock<Mutex<Lru<String, Print>>> = LazyLock::new(|| Mutex::new(Lru::new(128)));

/// The print of the cover at `url`, cached.
pub fn of_cover(url: String) -> impl Future<Output = anyhow::Result<Print>> {
    async move {
        if let Some(found) = PRINTS.lock().get(&url) {
            return Ok(found);
        }
        let image = load_image(url.clone()).await?;
        let print = blocking(move || Print::of_image(&image)).await?;
        PRINTS.lock().insert(url, print);
        Ok(print)
    }
}

#[cfg(test)]
mod tests {
    use image::RgbaImage;

    use super::*;

    fn halves(top: [u8; 3], bottom: [u8; 3]) -> DynamicImage {
        DynamicImage::ImageRgba8(RgbaImage::from_fn(48, 48, |_, y| {
            let [r, g, b] = if y < 24 { top } else { bottom };
            image::Rgba([r, g, b, 255])
        }))
    }

    fn contrast(a: Lab, b: Lab) -> f32 {
        let (a, b) = (a.luminance() + 0.05, b.luminance() + 0.05);
        a.max(b) / a.min(b)
    }

    #[test]
    fn the_darker_hue_is_the_ground() {
        let print = Print::of_image(&halves([250, 180, 60], [30, 40, 120]));
        let blue = print.dark.ground.color();
        assert!(print.dark.ground.l < 0.4 && (0.55..0.75).contains(&blue.h), "{blue:?}");
        assert!(print.dark.ink.l > 0.8);
        assert!(print.light.ground.l > 0.8 && print.light.ink.l < 0.3);
    }

    #[test]
    fn a_picture_without_color_prints_in_black_and_white() {
        assert_eq!(Print::of_image(&halves([20; 3], [230; 3])), Print::mono());
    }

    #[test]
    fn every_hue_stays_readable_in_both_themes() {
        for hue in (0..360).step_by(5) {
            for other in (0..360).step_by(15) {
                for (l, chroma) in [(0.15, 0.02), (0.5, 0.1), (0.9, 0.3)] {
                    let peak = |hue: i32| Peak {
                        hue: (hue as f32).to_radians(),
                        chroma,
                        l,
                    };
                    let print = Print::of_peaks(peak(hue), peak(other));
                    for inks in [print.dark, print.light] {
                        let ratio = contrast(inks.ground, inks.ink);
                        assert!(ratio >= 6., "{hue} {other} {l}: {ratio}");
                        // the quietest text of the theme: 80% of the ink on the ground
                        let [ground, ink] = [inks.ground.rgb(), inks.ink.rgb()];
                        let quiet = Lab::from_rgb(std::array::from_fn(|ix| {
                            let [from, to] = [ground[ix], ink[ix]].map(f32::from);
                            (from + (to - from) * 0.8).round() as u8
                        }));
                        let ratio = contrast(inks.ground, quiet);
                        assert!(ratio >= 4.5, "quiet {hue} {other} {l}: {ratio}");
                    }
                }
            }
        }
    }

    #[test]
    fn halfway_between_two_prints_is_still_readable() {
        let from = Print::of_hex("#c03020");
        let to = Print::of_hex("#2050c0");
        for step in 0..=10 {
            let print = from.mix(to, step as f32 / 10.);
            assert!(contrast(print.dark.ground, print.dark.ink) >= 6.);
            assert!(contrast(print.light.ground, print.light.ink) >= 6.);
        }
    }
}
