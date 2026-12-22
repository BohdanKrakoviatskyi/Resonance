//! `QrCode.tsx`: error correction M, no quiet zone, drawn in the text color.

use std::sync::Arc;

use gpui::{
    App, Bounds, Hsla, IntoElement, Pixels, RenderOnce, SharedString, Styled as _, Window, canvas,
    fill, point, px, size,
};
use qrcode::{Color, EcLevel, QrCode as Encoder};

use crate::theme::ActiveTheme as _;

/// Dark modules as horizontal runs `(x, y, length)`, and the side in modules.
fn runs(value: &str) -> (usize, Vec<(usize, usize, usize)>) {
    let Ok(code) = Encoder::with_error_correction_level(value, EcLevel::M) else {
        return (0, Vec::new());
    };
    let side = code.width();
    let colors = code.to_colors();
    let mut runs = Vec::new();
    for (y, row) in colors.chunks(side.max(1)).enumerate() {
        let mut x = 0;
        while x < row.len() {
            let length = row[x..].iter().take_while(|c| **c == Color::Dark).count();
            if length > 0 {
                runs.push((x, y, length));
            }
            x += length.max(1);
        }
    }
    (side, runs)
}

#[derive(IntoElement)]
pub struct QrCode {
    value: SharedString,
    size: Option<Pixels>,
    color: Option<Hsla>,
}

impl QrCode {
    pub fn new(value: impl Into<SharedString>) -> Self {
        Self {
            value: value.into(),
            size: None,
            color: None,
        }
    }

    /// Side of the square; fills its parent when unset.
    pub fn size(mut self, side: Pixels) -> Self {
        self.size = Some(side);
        self
    }

    pub fn color(mut self, color: Hsla) -> Self {
        self.color = Some(color);
        self
    }
}

impl RenderOnce for QrCode {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let color = self.color.unwrap_or(cx.colors().text_primary);
        let value = self.value;
        let cache = window.use_keyed_state(value.clone(), cx, |_, _| Arc::new(runs(&value)));
        let code = cache.read(cx).clone();
        let element = canvas(
            |_, _, _| (),
            move |bounds, (), window, _| {
                let (side, ref runs) = *code;
                if side == 0 {
                    return;
                }
                let scale = window.scale_factor();
                let module = f32::from(bounds.size.width.min(bounds.size.height)) / side as f32;
                // edges on device pixels, so neighbours meet without seams
                let snap = |v: f32| px((v * module * scale).round() / scale);
                for &(x, y, length) in runs {
                    let (left, top) = (snap(x as f32), snap(y as f32));
                    window.paint_quad(fill(
                        Bounds::new(
                            bounds.origin + point(left, top),
                            size(snap((x + length) as f32) - left, snap(y as f32 + 1.) - top),
                        ),
                        color,
                    ));
                }
            },
        );
        match self.size {
            Some(side) => element.size(side).flex_none(),
            None => element.size_full(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finder_pattern_is_in_the_corner() {
        let (side, runs) = runs("https://youtube.com/activate");
        assert!(side >= 21);
        assert_eq!(runs.first(), Some(&(0, 0, 7)));
    }
}
