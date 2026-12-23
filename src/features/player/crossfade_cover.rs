//! `CrossfadeCover.tsx`: the track's cover, the new one fading in over the old once it is loaded.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, App, ElementId, IntoElement, Pixels, RenderOnce, SharedString,
    Window, div, prelude::*,
};

use crate::{theme::ActiveTheme, ui::CoverImage, util::ease};

#[derive(Default)]
struct Layers {
    top: SharedString,
    under: SharedString,
    generation: usize,
}

/// A square cover that fills its `side`; an empty url shows the empty tile.
#[derive(IntoElement)]
pub struct CrossfadeCover {
    id: ElementId,
    url: SharedString,
    side: Pixels,
    radius: Pixels,
}

impl CrossfadeCover {
    pub fn new(
        id: impl Into<ElementId>,
        url: impl Into<SharedString>,
        side: Pixels,
        radius: Pixels,
    ) -> Self {
        Self {
            id: id.into(),
            url: url.into(),
            side,
            radius,
        }
    }
}

impl RenderOnce for CrossfadeCover {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let layers = window.use_keyed_state(self.id, cx, |_, _| Layers {
            top: self.url.clone(),
            ..Layers::default()
        });
        if layers.read(cx).top != self.url {
            let url = self.url.clone();
            layers.update(cx, |layers, _| {
                layers.under = std::mem::replace(&mut layers.top, url);
                layers.generation += 1;
            });
        }
        let layers = layers.read(cx);
        let (top, under, generation) =
            (layers.top.clone(), layers.under.clone(), layers.generation);
        let colors = cx.colors();
        let (side, radius) = (self.side, self.radius);
        let tile = div().size(side).rounded(radius).bg(colors.bg_elevated);
        if top.is_empty() {
            return tile.into_any_element();
        }
        let cover = |url: SharedString| CoverImage::new(url).display_size(side).radius(radius);
        let stacked = div().absolute().top_0().left_0().size(side);
        let holder = div().relative().size(side);
        let first = under.is_empty();
        let holder = if first {
            holder
        } else {
            holder.child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .child(tile)
                    .child(stacked.child(cover(under).placeholder(gpui::transparent_black()))),
            )
        };
        // nothing to hold on screen: the pulsing tile until the picture is there. It must go
        // once the picture is, or it redraws the window from under it for as long as the track
        let top = if first {
            let empty = colors.bg_elevated;
            cover(top).placeholder(empty).pulse().fallback(move |_, _| {
                div()
                    .size(side)
                    .rounded(radius)
                    .bg(empty)
                    .into_any_element()
            })
        } else {
            cover(top).placeholder(gpui::transparent_black())
        };
        let layer = div().absolute().top_0().left_0().size(side).child(top);
        if generation == 0 {
            holder.child(layer).into_any_element()
        } else {
            holder
                .child(layer.with_animation(
                    ("cover-fade", generation),
                    Animation::new(Duration::from_millis(250)).with_easing(ease::out_quint_ui()),
                    |layer, t| layer.opacity(t),
                ))
                .into_any_element()
        }
    }
}
