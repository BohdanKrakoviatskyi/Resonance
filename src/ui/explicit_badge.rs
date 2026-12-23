//! `ExplicitBadge.tsx`: the grey "E" tile.

use gpui::{
    App, Bounds, IntoElement, ParentElement as _, RenderOnce, Styled as _, Window, canvas, div,
    fill, point, px, size,
};

use crate::theme::ActiveTheme as _;

/// The E in a 10×10 box: left, top, width, height.
const GLYPH: [(f32, f32, f32, f32); 4] = [
    (2.2, 1., 1.6, 8.),
    (3.8, 1., 4., 1.4),
    (3.8, 4.3, 3.4, 1.4),
    (3.8, 7.6, 4., 1.4),
];

#[derive(IntoElement, Default)]
pub struct ExplicitBadge {
    medium: bool,
}

impl ExplicitBadge {
    pub fn new() -> Self {
        Self::default()
    }

    /// The 15px variant.
    pub fn md(mut self) -> Self {
        self.medium = true;
        self
    }
}

impl RenderOnce for ExplicitBadge {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let (side, glyph) = if self.medium { (15., 9.) } else { (13., 8.) };
        let color = cx.colors().text_secondary;
        div()
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .size(px(side))
            .rounded(crate::theme::radius::XS)
            .bg(cx.colors().fill_strong)
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, (), window, _| {
                        let unit = glyph / 10.;
                        for (x, y, w, h) in GLYPH {
                            window.paint_quad(fill(
                                Bounds::new(
                                    bounds.origin + point(px(x * unit), px(y * unit)),
                                    size(px(w * unit), px(h * unit)),
                                ),
                                color,
                            ));
                        }
                    },
                )
                .size(px(glyph)),
            )
    }
}
