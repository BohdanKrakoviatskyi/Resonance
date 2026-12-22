//! `AboutBackdrop.tsx`: the faint zigzag behind the card.

use std::sync::{Arc, LazyLock};

use gpui::{Image, ImageFormat, IntoElement, ObjectFit, Pixels, img, prelude::*};

const PATH: &str = "M-57.5167 290.49L-76 85.3588L105.852 329.114L83.195 -65.2714L333.614 351L310.361 -76L534.546 334.263L547.663 -54.9719L621 123.982";

/// Drawn at twice its box, for sharpness.
fn drawing(color: &str) -> Arc<Image> {
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="1076" height="656" viewBox="0 0 538 328"><path d="{PATH}" fill="none" stroke="{color}" stroke-opacity="0.02" stroke-width="56"/></svg>"#
    );
    Arc::new(Image::from_bytes(ImageFormat::Svg, svg.into_bytes()))
}

static LIGHT_STROKE: LazyLock<Arc<Image>> = LazyLock::new(|| drawing("#ffffff"));
static DARK_STROKE: LazyLock<Arc<Image>> = LazyLock::new(|| drawing("#18181b"));

/// Fills its parent, cropping what does not fit (`xMidYMid slice`).
pub fn about_backdrop(dark_theme: bool, corner: Pixels) -> impl IntoElement {
    let image = if dark_theme {
        LIGHT_STROKE.clone()
    } else {
        DARK_STROKE.clone()
    };
    img(image)
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .rounded(corner)
        .object_fit(ObjectFit::Cover)
}
