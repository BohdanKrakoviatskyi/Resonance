//! The enamel behind the fullscreen player: one deep, flat tint of the cover. A new cover
//! crossfades from the old one.

use std::time::{Duration, Instant};

use gpui::{Context, Hsla, Task, Window, rgb};

use crate::{theme::Colors, util::color};

const SWITCH: Duration = Duration::from_millis(600);

fn mix(from: [u8; 3], to: [u8; 3], t: f32) -> [u8; 3] {
    std::array::from_fn(|i| {
        let (from, to) = (f32::from(from[i]), f32::from(to[i]));
        (from + (to - from) * t.clamp(0., 1.)).round() as u8
    })
}

/// The bare black front, while there is no cover.
fn bare() -> [u8; 3] {
    let color = gpui::Rgba::from(Colors::dark().bg_primary);
    [color.r, color.g, color.b].map(|c| (c * 255.).round() as u8)
}

/// The tint of the current cover.
pub(super) struct Backdrop {
    url: Option<String>,
    from: [u8; 3],
    to: [u8; 3],
    switched: Instant,
    load: Option<Task<()>>,
}

impl Backdrop {
    pub(super) fn new() -> Self {
        Self {
            url: None,
            from: bare(),
            to: bare(),
            switched: Instant::now(),
            load: None,
        }
    }

    fn now(&self) -> [u8; 3] {
        let t = self.switched.elapsed().as_secs_f32() / SWITCH.as_secs_f32();
        mix(self.from, self.to, t)
    }

    fn turn_to(&mut self, color: [u8; 3]) {
        self.from = self.now();
        self.to = color;
        self.switched = Instant::now();
    }

    /// The color to fill with; asks for the next frame of `V` while it changes.
    pub(super) fn color<V: 'static>(
        &mut self,
        url: &str,
        get: fn(&mut V) -> &mut Self,
        window: &mut Window,
        cx: &mut Context<V>,
    ) -> Hsla {
        if self.url.as_deref() != Some(url) {
            self.url = Some(url.to_owned());
            self.load = None;
            if url.is_empty() {
                self.turn_to(bare());
            } else {
                let request = color::dominant(url.to_owned());
                self.load = Some(cx.spawn(async move |this, cx| {
                    let answer = request.await;
                    this.update(cx, |this, cx| {
                        get(this).turn_to(answer.unwrap_or_else(|error| {
                            log::debug!("fullscreen tint: {error}");
                            bare()
                        }));
                        cx.notify();
                    })
                    .ok();
                }));
            }
        }
        if self.switched.elapsed() < SWITCH {
            window.request_animation_frame();
        }
        let [r, g, b] = self.now().map(u32::from);
        rgb(r << 16 | g << 8 | b).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_tint_starts_from_the_one_on_screen() {
        let mut backdrop = Backdrop::new();
        backdrop.to = [90, 30, 30];
        backdrop.switched = Instant::now() - SWITCH;
        backdrop.turn_to([10, 40, 80]);
        assert_eq!(backdrop.from, [90, 30, 30]);
        assert_eq!(mix(backdrop.from, backdrop.to, 1.), [10, 40, 80]);
    }
}
