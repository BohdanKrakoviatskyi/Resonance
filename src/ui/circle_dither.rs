//! `CircleDitherCanvas.tsx`: a picture redrawn as a grid of dots in its own colors.

use std::sync::Arc;

use gpui::{
    App, Bounds, Context, ElementId, IntoElement, Pixels, RenderOnce, Rgba, SharedString,
    Styled as _, Task, Window, canvas, fill, point, px, size,
};
use image::{RgbaImage, imageops};

use crate::util::blur;

/// Longest side of the kept copy of the source; a dot samples one pixel.
const SAMPLE_SIDE: u32 = 2048;

/// The dot grid of the original.
#[derive(Clone, Copy, Debug)]
struct Grid {
    dot: f32,
    gap: f32,
    padding: f32,
    corner: f32,
    hex: bool,
}

impl Grid {
    fn radius(&self) -> f32 {
        ((self.dot.max(2.) - self.gap.max(0.)) / 2.).max(0.4)
    }

    /// Centres of the dots on a `width`×`height` surface.
    fn dots(&self, width: f32, height: f32) -> Vec<(f32, f32)> {
        let step = self.dot.max(2.);
        let radius = self.radius();
        let diameter = radius * 2.;
        let padding = self.padding.max(0.);
        let row_height = if self.hex { step * 0.866_025_4 } else { step };
        let cols = 1. + ((width - 2. * padding - diameter) / step).floor();
        let rows = 1. + ((height - 2. * padding - diameter) / row_height).floor();
        if cols <= 0. || rows <= 0. {
            return Vec::new();
        }
        let pad_x = (width - ((cols - 1.) * step + diameter)) / 2.;
        let pad_y = (height - ((rows - 1.) * row_height + diameter)) / 2.;
        let corner = self.corner.max(0.);
        let mut dots = Vec::new();
        for row in 0..rows as usize {
            let y = pad_y + radius + row as f32 * row_height;
            let shift = if self.hex && row % 2 == 1 {
                step / 2.
            } else {
                0.
            };
            for col in 0..cols as usize {
                let x = pad_x + radius + col as f32 * step + shift;
                // skip the dots a rounded corner would slice
                if corner > 0. {
                    let cx = if x < corner {
                        Some(corner)
                    } else if x > width - corner {
                        Some(width - corner)
                    } else {
                        None
                    };
                    let cy = if y < corner {
                        Some(corner)
                    } else if y > height - corner {
                        Some(height - corner)
                    } else {
                        None
                    };
                    if let (Some(cx), Some(cy)) = (cx, cy)
                        && (x - cx).hypot(y - cy) + radius > corner
                    {
                        continue;
                    }
                }
                if x - radius < 0. || x + radius > width || y - radius < 0. || y + radius > height {
                    continue;
                }
                dots.push((x, y));
            }
        }
        dots
    }
}

/// The source pixel under surface point `(x, y)` with `object-fit` cover or contain.
fn sample(
    source: &RgbaImage,
    width: f32,
    height: f32,
    x: f32,
    y: f32,
    contain: bool,
) -> Option<[u8; 4]> {
    let (sw, sh) = (source.width() as f32, source.height() as f32);
    let (sx, sy) = (width / sw, height / sh);
    let scale = if contain { sx.min(sy) } else { sx.max(sy) };
    let u = (x - (width - sw * scale) / 2.) / scale;
    let v = (y - (height - sh * scale) / 2.) / scale;
    (u >= 0. && v >= 0. && u < sw && v < sh).then(|| source.get_pixel(u as u32, v as u32).0)
}

#[derive(Default)]
struct Source {
    url: SharedString,
    pixels: Option<Arc<RgbaImage>>,
    task: Option<Task<()>>,
}

impl Source {
    fn load(&mut self, url: SharedString, dot: f32, cx: &mut Context<Self>) {
        self.url = url.clone();
        self.pixels = None;
        self.task = Some(cx.spawn(async move |this, cx| {
            let loaded = async {
                let image = blur::load_image(url.to_string()).await?;
                blur::blocking(move || {
                    // average over about a dot, as the canvas resampling does
                    let side = (SAMPLE_SIDE as f32 / (dot.max(2.) / 2.)) as u32;
                    let image = if image.width().max(image.height()) > side {
                        image.resize(side, side, imageops::FilterType::Triangle)
                    } else {
                        (*image).clone()
                    };
                    Arc::new(image.to_rgba8())
                })
                .await
            };
            match loaded.await {
                Ok(pixels) => {
                    this.update(cx, |source, cx| {
                        source.pixels = Some(pixels);
                        cx.notify();
                    })
                    .ok();
                }
                Err(error) => log::debug!("dither source: {error}"),
            }
        }));
    }
}

/// Fills its parent. The grid is laid over a surface at least as large as the screen and centred,
/// so resizing the window does not reshuffle the dots.
#[derive(IntoElement)]
pub struct CircleDither {
    id: ElementId,
    url: SharedString,
    grid: Grid,
    contain: bool,
    background: Option<gpui::Hsla>,
}

impl CircleDither {
    pub fn new(id: impl Into<ElementId>, url: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            url: url.into(),
            grid: Grid {
                dot: 7.,
                gap: 0.5,
                padding: 1.5,
                corner: 12.,
                hex: false,
            },
            contain: false,
            background: None,
        }
    }

    pub fn dot_size(mut self, dot: f32) -> Self {
        self.grid.dot = dot;
        self
    }

    pub fn gap(mut self, gap: f32) -> Self {
        self.grid.gap = gap;
        self
    }

    pub fn edge_padding(mut self, padding: f32) -> Self {
        self.grid.padding = padding;
        self
    }

    pub fn corner_radius(mut self, radius: f32) -> Self {
        self.grid.corner = radius;
        self
    }

    pub fn hex_grid(mut self) -> Self {
        self.grid.hex = true;
        self
    }

    pub fn contain(mut self) -> Self {
        self.contain = true;
        self
    }

    pub fn background(mut self, color: gpui::Hsla) -> Self {
        self.background = Some(color);
        self
    }
}

impl RenderOnce for CircleDither {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let source = window.use_keyed_state(self.id, cx, |_, _| Source::default());
        if source.read(cx).url != self.url {
            let (url, dot) = (self.url.clone(), self.grid.dot);
            source.update(cx, |source, cx| source.load(url, dot, cx));
        }
        let pixels = source.read(cx).pixels.clone();
        let screen = window.display(cx).map(|display| display.bounds().size);
        let (grid, contain, background) = (self.grid, self.contain, self.background);
        canvas(
            |_, _, _| (),
            move |bounds: Bounds<Pixels>, (), window, _| {
                if let Some(color) = background {
                    window.paint_quad(fill(bounds, color).corner_radii(px(grid.corner)));
                }
                let Some(pixels) = pixels else { return };
                let width = f32::from(bounds.size.width);
                let height = f32::from(bounds.size.height);
                let surface = |own: f32, screen: Option<Pixels>| {
                    own.max(screen.map_or(0., f32::from)).floor()
                };
                let w = surface(width, screen.map(|s| s.width));
                let h = surface(height, screen.map(|s| s.height));
                let (left, top) = ((width - w) / 2., (height - h) / 2.);
                let radius = grid.radius();
                for (x, y) in grid.dots(w, h) {
                    let (at_x, at_y) = (x + left, y + top);
                    // only what the container shows
                    if at_x < radius
                        || at_y < radius
                        || at_x > width - radius
                        || at_y > height - radius
                    {
                        continue;
                    }
                    let Some([r, g, b, a]) = sample(&pixels, w, h, x, y, contain) else {
                        continue;
                    };
                    if a < 15 {
                        continue;
                    }
                    let color = Rgba {
                        r: f32::from(r) / 255.,
                        g: f32::from(g) / 255.,
                        b: f32::from(b) / 255.,
                        a: 1.,
                    };
                    let dot = Bounds::new(
                        bounds.origin + point(px(at_x - radius), px(at_y - radius)),
                        size(px(radius * 2.), px(radius * 2.)),
                    );
                    window.paint_quad(fill(dot, color).corner_radii(px(radius)));
                }
            },
        )
        .size_full()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_is_centred_and_inside() {
        let grid = Grid {
            dot: 7.,
            gap: 0.5,
            padding: 1.5,
            corner: 0.,
            hex: false,
        };
        let dots = grid.dots(100., 100.);
        assert_eq!(dots.len(), 13 * 13);
        let (first, last) = (dots[0], dots[dots.len() - 1]);
        assert!((first.0 - (100. - last.0)).abs() < 1e-3);
        assert!(dots.iter().all(|(x, y)| *x >= 4.75 && *y <= 95.25));
    }

    #[test]
    fn rounded_corners_drop_the_outer_dots() {
        let square = Grid {
            dot: 7.,
            gap: 0.5,
            padding: 1.5,
            corner: 0.,
            hex: false,
        };
        let round = Grid {
            corner: 30.,
            ..square
        };
        assert!(round.dots(100., 100.).len() < square.dots(100., 100.).len());
    }
}
