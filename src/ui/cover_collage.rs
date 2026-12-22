//! `CoverCollage` of `PlaylistCard.tsx`, the covers of the built-in collections and
//! `features/library/lib/likesCoverPalette.ts`.

use std::sync::{Arc, LazyLock};

use gpui::{
    App, Corners, Image, ImageFormat, IntoElement, ObjectFit, ParentElement as _, Pixels,
    RenderOnce, SharedString, Styled as _, StyledImage as _, Window, div, img,
    prelude::FluentBuilder as _, px,
};

use crate::{
    assets::Assets,
    theme::ActiveTheme as _,
    ui::CoverImage,
    util::color::{hsl_to_rgb, parse_hex, rgb_to_hsl},
};

/// A playlist cover made of up to four track covers; fills its parent.
#[derive(IntoElement)]
pub struct CoverCollage {
    urls: Vec<SharedString>,
    radius: Pixels,
    display: Pixels,
    hover_group: Option<SharedString>,
}

impl CoverCollage {
    pub fn new(urls: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        Self {
            urls: urls.into_iter().map(Into::into).take(4).collect(),
            radius: px(0.),
            display: px(180.),
            hover_group: None,
        }
    }

    /// Radius of the outer corners.
    pub fn radius(mut self, radius: Pixels) -> Self {
        self.radius = radius;
        self
    }

    /// Side of the whole collage on screen; picks the downloaded size.
    pub fn display_size(mut self, side: Pixels) -> Self {
        self.display = side;
        self
    }

    pub fn hover_group(mut self, group: impl Into<SharedString>) -> Self {
        self.hover_group = Some(group.into());
        self
    }
}

impl RenderOnce for CoverCollage {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let r = self.radius;
        let zero = px(0.);
        let half = self.display / 2.;
        let group = self.hover_group;
        let cell = |url: SharedString, corners: [bool; 4], side: Pixels| {
            let pick = |on: bool| if on { r } else { zero };
            div()
                .relative()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .overflow_hidden()
                .child(
                    CoverImage::new(url)
                        .display_size(side)
                        .corners(Corners {
                            top_left: pick(corners[0]),
                            top_right: pick(corners[1]),
                            bottom_right: pick(corners[2]),
                            bottom_left: pick(corners[3]),
                        })
                        .when_some(group.clone(), |image, group| image.hover_group(group)),
                )
        };
        let row = || div().flex().flex_1().min_h_0().gap(px(1.5));
        let column = || div().flex().flex_col().flex_1().min_w_0().gap(px(1.5));
        let urls = self.urls.clone();
        let root = div().size_full().flex().flex_col().gap(px(1.5));
        match urls.as_slice() {
            [] => root,
            [one] => root.child(cell(one.clone(), [true; 4], self.display)),
            [a, b] => root.child(
                row()
                    .child(cell(a.clone(), [true, false, false, true], self.display))
                    .child(cell(b.clone(), [false, true, true, false], self.display)),
            ),
            [a, b, c] => root.child(
                row()
                    .child(cell(a.clone(), [true, false, false, true], self.display))
                    .child(
                        column()
                            .child(cell(b.clone(), [false, true, false, false], half))
                            .child(cell(c.clone(), [false, false, true, false], half)),
                    ),
            ),
            [a, b, c, d, ..] => root
                .child(
                    row()
                        .child(cell(a.clone(), [true, false, false, false], half))
                        .child(cell(b.clone(), [false, true, false, false], half)),
                )
                .child(
                    row()
                        .child(cell(c.clone(), [false, false, false, true], half))
                        .child(cell(d.clone(), [false, false, true, false], half)),
                ),
        }
    }
}

/// The built-in collections that have their own artwork.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LibraryCoverKind {
    Likes,
    Cached,
    LocalFiles,
    AllOffline,
}

impl LibraryCoverKind {
    /// The embedded asset of the dark theme.
    pub fn asset(self) -> &'static str {
        match self {
            Self::Likes => "images/likes-cover.svg",
            Self::Cached => "images/cached-songs-cover.svg",
            Self::LocalFiles => "images/local-files-cover.svg",
            Self::AllOffline => "images/all-offline-cover.svg",
        }
    }
}

/// The cover of likes, cached songs or local files, following the theme; fills its parent.
#[derive(IntoElement)]
pub struct LibraryCover {
    kind: LibraryCoverKind,
    radius: Pixels,
    size: Option<Pixels>,
}

impl LibraryCover {
    pub fn new(kind: LibraryCoverKind) -> Self {
        Self {
            kind,
            radius: px(0.),
            size: None,
        }
    }

    pub fn radius(mut self, radius: Pixels) -> Self {
        self.radius = radius;
        self
    }

    pub fn size(mut self, side: Pixels) -> Self {
        self.size = Some(side);
        self
    }
}

fn svg_image(source: String) -> Arc<Image> {
    Arc::new(Image::from_bytes(ImageFormat::Svg, source.into_bytes()))
}

static LIGHT_LIKES: LazyLock<Arc<Image>> =
    LazyLock::new(|| svg_image(light_likes_cover_svg(STOCK_COLOR_1, STOCK_COLOR_2)));
static LIGHT_CACHED: LazyLock<Arc<Image>> = LazyLock::new(|| svg_image(light_cached_cover_svg()));
static LIGHT_LOCAL: LazyLock<Arc<Image>> =
    LazyLock::new(|| svg_image(light_local_files_cover_svg()));

impl RenderOnce for LibraryCover {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let dark = cx.theme().is_dark;
        let picture = match (dark, self.kind) {
            (false, LibraryCoverKind::Likes) => img(LIGHT_LIKES.clone()),
            (false, LibraryCoverKind::Cached) => img(LIGHT_CACHED.clone()),
            (false, LibraryCoverKind::LocalFiles) => img(LIGHT_LOCAL.clone()),
            _ => img(self.kind.asset()),
        };
        let picture = picture.object_fit(ObjectFit::Cover).rounded(self.radius);
        match self.size {
            Some(side) => picture.flex_none().size(side),
            None => picture.size_full(),
        }
    }
}

const STOP_INNER: &str = "#111224";
const STOP_OUTER: &str = "#433277";
const GLOW_BOTTOM: &str = "#4D71FF";
const GLOW_TOP: &str = "#7A4DFF";
const GLOW_LEFT: &str = "#534DFF";
const STOCK_COLOR_1: [u8; 3] = [83, 77, 255];
const STOCK_COLOR_2: [u8; 3] = [122, 77, 255];
const SHADE: &str = r#"fill="black" fill-opacity="0.2""#;
const HEART: &str = r#"fill="white" fill-opacity="0.7""#;
const LIGHT_SHADE: &str = r#"fill="white" fill-opacity="0.15""#;
const LIGHT_HEART: &str = r#"fill="white" fill-opacity="0.92""#;
const FULL_COLOUR_SATURATION: f32 = 0.45;

fn source(kind: LibraryCoverKind) -> String {
    Assets::get(kind.asset())
        .map(|file| String::from_utf8_lossy(&file.data).into_owned())
        .unwrap_or_default()
}

fn hex(h: f32, s: f32, l: f32) -> String {
    let [r, g, b] = hsl_to_rgb(h.rem_euclid(1.), s.clamp(0., 1.), l.clamp(0., 1.));
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn hsl(rgb: [u8; 3]) -> (f32, f32, f32) {
    rgb_to_hsl(rgb[0], rgb[1], rgb[2])
}

fn lerp(from: f32, to: f32, t: f32) -> f32 {
    from + (to - from) * t
}

/// The likes artwork tinted by two colors; `vividness` is `util::color::vividness` of the source.
pub fn likes_cover_svg(color1: [u8; 3], color2: [u8; 3], t: f32) -> String {
    let (h1, s1, _) = hsl(color1);
    let (h2, s2, _) = hsl(color2);
    let shade = format!(r#"fill="black" fill-opacity="{:.2}""#, lerp(0.45, 0.12, t));
    source(LibraryCoverKind::Likes)
        .replacen(SHADE, &shade, 1)
        .replace(
            STOP_INNER,
            &hex(h2, s2 * lerp(0.4, 0.85, t), lerp(0.03, 0.2, t)),
        )
        .replace(
            STOP_OUTER,
            &hex(h2, s2 * lerp(0.6, 0.95, t), lerp(0.16, 0.42, t)),
        )
        .replace(
            GLOW_BOTTOM,
            &hex(h2, s2 * lerp(0.8, 1., t), lerp(0.42, 0.58, t)),
        )
        .replace(
            GLOW_TOP,
            &hex(h2 + 0.06, s2 * lerp(0.8, 1., t), lerp(0.4, 0.62, t)),
        )
        .replace(GLOW_LEFT, &hex(h1, s1.max(0.4), lerp(0.36, 0.5, t)))
}

/// The light theme likes artwork.
pub fn light_likes_cover_svg(color1: [u8; 3], color2: [u8; 3]) -> String {
    let (h1, s1, _) = hsl(color1);
    let (h2, s2, _) = hsl(color2);
    source(LibraryCoverKind::Likes)
        .replacen(SHADE, LIGHT_SHADE, 1)
        .replacen(HEART, LIGHT_HEART, 1)
        .replace(STOP_INNER, &hex(h1, s1 * 0.55, 0.84))
        .replace(STOP_OUTER, &hex(h2, s2 * 0.6, 0.7))
        .replace(GLOW_BOTTOM, &hex(h2, s2 * 0.9, 0.62))
        .replace(GLOW_TOP, &hex(h2 + 0.06, s2 * 0.9, 0.66))
        .replace(GLOW_LEFT, &hex(h1, s1.max(0.5), 0.6))
}

/// The likes artwork with its hues rotated to the accent `color`.
pub fn accent_backdrop_svg(color: [u8; 3]) -> String {
    let (accent_hue, accent_saturation, _) = hsl(color);
    let stock = |value: &str| hsl(parse_hex(value).unwrap_or_default());
    let shift = accent_hue - stock(GLOW_LEFT).0;
    let scale = (accent_saturation / FULL_COLOUR_SATURATION).min(1.);
    [STOP_INNER, STOP_OUTER, GLOW_BOTTOM, GLOW_TOP, GLOW_LEFT]
        .iter()
        .fold(source(LibraryCoverKind::Likes), |svg, value| {
            let (h, s, l) = stock(value);
            svg.replace(value, &hex(h + shift, s * scale, l))
        })
}

/// The light theme cached songs artwork.
pub fn light_cached_cover_svg() -> String {
    source(LibraryCoverKind::Cached)
        .replacen(SHADE, LIGHT_SHADE, 1)
        .replace(
            r#"stroke="white" stroke-opacity="0.7""#,
            r#"stroke="white" stroke-opacity="0.92""#,
        )
        .replace("#1E110A", "#FFE4D1")
        .replace("#94441A", "#FFA770")
        .replace("#FF7A33", "#FF8642")
        .replace("#FFA640", "#FFB35C")
        .replace("#FF5A2E", "#FF6E47")
}

/// The light theme local files artwork.
pub fn light_local_files_cover_svg() -> String {
    source(LibraryCoverKind::LocalFiles)
        .replacen(SHADE, LIGHT_SHADE, 1)
        .replacen(HEART, LIGHT_HEART, 1)
        .replace("#0E1C1F", "#D6F3EE")
        .replace("#1F5C5A", "#7DD4C8")
        .replace("#2EC4B6", "#35CFC0")
        .replace("#3DDC97", "#4FE3A4")
        .replace("#2E8BC4", "#4AA8E0")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palettes_replace_the_stock_colors() {
        let light = light_likes_cover_svg(STOCK_COLOR_1, STOCK_COLOR_2);
        assert!(!light.is_empty() && !light.contains(STOP_INNER) && light.contains(LIGHT_HEART));
        assert!(!likes_cover_svg([200, 40, 40], [40, 200, 40], 0.5).contains(GLOW_TOP));
        assert!(light_cached_cover_svg().contains("#FFE4D1"));
    }
}
