//! The color of a page that has a cover: the whole panel takes a deep tint of it, as enamelled
//! metal would. A cover change crossfades.

use std::time::{Duration, Instant};

use gpui::{
    Context, IntoElement, Render, SharedString, Styled as _, Subscription, Task, Window, div,
    prelude::*,
};

use crate::{
    state::PageBackdrop,
    theme::{ActiveTheme as _, layout},
    util::color,
};

const FADE: Duration = Duration::from_millis(380);
/// How much of the cover's deep tone the panel takes.
const STRENGTH: f32 = 0.55;

struct Tint {
    color: [u8; 3],
    shown_at: Instant,
    /// Set once it is on its way out: when, and how visible it was then.
    leaving: Option<(Instant, f32)>,
}

fn progress(since: Instant) -> f32 {
    let t = (since.elapsed().as_secs_f32() / FADE.as_secs_f32()).min(1.);
    crate::util::ease::cubic_bezier(0., 0., 0.58, 1.)(t)
}

impl Tint {
    fn visibility(&self) -> f32 {
        match self.leaving {
            Some((since, from)) => from * (1. - progress(since)),
            None => progress(self.shown_at),
        }
    }

    fn animating(&self) -> bool {
        self.leaving
            .map_or(self.shown_at, |(since, _)| since)
            .elapsed()
            < FADE
    }
}

/// The layer between the panel and the page.
pub struct PageBackdropLayer {
    tints: Vec<Tint>,
    wanted: Option<SharedString>,
    load: Option<Task<()>>,
    _subscription: Subscription,
}

impl PageBackdropLayer {
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        let store = PageBackdrop::global(cx);
        let mut this = Self {
            tints: Vec::new(),
            wanted: None,
            load: None,
            _subscription: cx.observe(&store, |this, _, cx| this.sync(cx)),
        };
        this.sync(cx);
        this
    }

    fn sync(&mut self, cx: &mut Context<Self>) {
        let url = PageBackdrop::global(cx).read(cx).cover_url.clone();
        if url == self.wanted {
            return;
        }
        self.wanted = url.clone();
        self.load = None;
        cx.notify();
        let Some(url) = url else {
            self.hide();
            return;
        };
        // what is on screen stays until the next cover is read
        self.load = Some(cx.spawn(async move |this, cx| {
            let answer = color::dominant(url.to_string()).await;
            this.update(cx, |this, cx| {
                this.hide();
                match answer {
                    Ok(color) => this.tints.push(Tint {
                        color,
                        shown_at: Instant::now(),
                        leaving: None,
                    }),
                    Err(error) => log::warn!("page tint: {error}"),
                }
                cx.notify();
            })
            .ok();
        }));
    }

    fn hide(&mut self) {
        for tint in &mut self.tints {
            if tint.leaving.is_none() {
                tint.leaving = Some((Instant::now(), tint.visibility()));
            }
        }
    }
}

impl Render for PageBackdropLayer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.tints
            .retain(|tint| tint.leaving.is_none() || tint.animating());
        if self.tints.iter().any(Tint::animating) {
            window.request_animation_frame();
        }
        let dark = cx.theme().is_dark;
        div().size_full().when(dark, |layer| {
            layer.children(self.tints.iter().map(|tint| {
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .rounded(layout::PAGE_RADIUS)
                    .bg(color::rgb_alpha(tint.color, STRENGTH * tint.visibility()))
            }))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_leaving_tint_fades_from_where_it_was() {
        let tint = Tint {
            color: [40, 20, 20],
            shown_at: Instant::now(),
            leaving: Some((Instant::now() - FADE, 0.4)),
        };
        assert_eq!(tint.visibility(), 0.);
        assert!(!tint.animating());
    }
}
