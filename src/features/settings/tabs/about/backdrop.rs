//! The faint scale engraved along the lower edge of the card.

use gpui::{Hsla, IntoElement, Styled as _, canvas, px};

use crate::ui::paint_resonance;

/// Fills its parent.
pub fn about_backdrop(ink: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |mut bounds, (), window, _| {
            // below the version in the corner
            let top = bounds.size.height * 0.3;
            bounds.origin.y += top;
            bounds.size.height -= top;
            paint_resonance(bounds, 0.84, px(14.), ink.opacity(0.16), window)
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}
