//! The filled (`weight="Bold"`) skip icons; the bundled files only have the outline.

use gpui::{Hsla, IntoElement, PathBuilder, Pixels, Styled as _, canvas, point, px};

/// `SkipNext`, or `SkipPrevious` when mirrored, in the 24 unit box of the original.
pub fn skip(side: Pixels, color: Hsla, back: bool) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let scale = f32::from(side) / 24.;
            let at = |x: f32, y: f32| {
                let x = if back { 24. - x } else { x };
                bounds.origin + point(px(x * scale), px(y * scale))
            };
            let mut triangle = PathBuilder::fill();
            triangle.move_to(at(16.66, 9.35));
            triangle.cubic_bezier_to(at(16.66, 14.65), at(18.45, 10.51), at(18.45, 13.49));
            triangle.line_to(at(5.87, 21.61));
            triangle.cubic_bezier_to(at(2., 18.97), at(4.13, 22.74), at(2., 21.28));
            triangle.line_to(at(2., 5.03));
            triangle.cubic_bezier_to(at(5.87, 2.39), at(2., 2.72), at(4.13, 1.26));
            triangle.close();
            let mut bar = PathBuilder::fill();
            bar.move_to(at(21.1, 5.));
            bar.cubic_bezier_to(at(22.9, 5.), at(21.1, 3.8), at(22.9, 3.8));
            bar.line_to(at(22.9, 19.));
            bar.cubic_bezier_to(at(21.1, 19.), at(22.9, 20.2), at(21.1, 20.2));
            bar.close();
            for path in [triangle, bar] {
                if let Ok(path) = path.build() {
                    window.paint_path(path, color);
                }
            }
        },
    )
    .size(side)
}
