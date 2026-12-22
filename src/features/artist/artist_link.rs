//! Clickable artist names (`ArtistLink.tsx`). Text styles are inherited from the parent. A line that
//! does not fit scrolls to its end while hovered.

use std::{rc::Rc, time::Duration};

use gpui::{
    Animation, AnimationExt as _, App, Bounds, ElementId, EntityId, Hsla, InteractiveElement as _,
    IntoElement, MouseButton, ParentElement as _, Pixels, RenderOnce, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, canvas, div, linear_color_stop,
    linear_gradient, prelude::FluentBuilder as _, px,
};

use super::resolver::{cached_artist_id, is_artist_id, resolve_artist_id};
use crate::{
    models::TrackArtist,
    router::{self, Route},
    runtime,
    theme::ActiveTheme as _,
};

type OnNavigate = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct ArtistLink {
    id: ElementId,
    artists: Vec<TrackArtist>,
    separator: SharedString,
    on_navigate: Option<OnNavigate>,
    plain: bool,
    fade: Option<Hsla>,
}

impl ArtistLink {
    pub fn new(id: impl Into<ElementId>, artists: Vec<TrackArtist>) -> Self {
        Self {
            id: id.into(),
            artists,
            separator: ", ".into(),
            on_navigate: None,
            plain: false,
            fade: None,
        }
    }

    pub fn separator(mut self, separator: impl Into<SharedString>) -> Self {
        self.separator = separator.into();
        self
    }

    pub fn on_navigate(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_navigate = Some(Rc::new(f));
        self
    }

    /// The names as text only, without links.
    pub fn plain(mut self) -> Self {
        self.plain = true;
        self
    }

    /// The background the cut edge fades into; `bg_primary` when unset.
    pub fn fade_color(mut self, color: Hsla) -> Self {
        self.fade = Some(color);
        self
    }
}

#[derive(Default)]
struct Marquee {
    overflow: f32,
    hovered: bool,
    generation: usize,
}

fn open(
    id: Option<String>,
    name: String,
    on_navigate: Option<OnNavigate>,
    view: EntityId,
    window: &mut Window,
    cx: &mut App,
) {
    let go = |id: String, window: &mut Window, cx: &mut App| {
        if let Some(on_navigate) = &on_navigate {
            on_navigate(window, cx);
        }
        router::navigate(Route::Artist { id: id.into() }, cx);
    };
    if let Some(id) = id {
        go(id, window, cx);
        return;
    }
    let request = runtime::io(resolve_artist_id(name));
    window
        .spawn(cx, async move |cx| {
            let found = request.await.ok().flatten();
            cx.update(|window, cx| match found {
                Some(id) => {
                    if let Some(on_navigate) = &on_navigate {
                        on_navigate(window, cx);
                    }
                    router::navigate(Route::Artist { id: id.into() }, cx);
                }
                // redraws the name as plain text
                None => App::notify(cx, view),
            })
            .ok();
        })
        .detach();
}

impl RenderOnce for ArtistLink {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(self.id.clone(), cx, |_, _| Marquee::default());
        // known only while drawing: asking for it in the click handler panics
        let view = window.current_view();
        let (overflow, hovered, generation) = {
            let marquee = state.read(cx);
            (marquee.overflow, marquee.hovered, marquee.generation)
        };
        let hover_color = cx.colors().text_primary;
        let fade_color = self.fade.unwrap_or(cx.colors().bg_primary);

        let mut names = Vec::new();
        let count = self.artists.len();
        for (index, artist) in self.artists.into_iter().enumerate() {
            if index > 0 {
                names.push(div().child(self.separator.clone()).into_any_element());
            }
            let id = artist.id.filter(|id| is_artist_id(id));
            let name = SharedString::from(artist.name.clone());
            let unresolved = id.is_none()
                && (name.trim().is_empty() || cached_artist_id(&artist.name) == Some(None));
            if self.plain || unresolved {
                names.push(div().child(name).into_any_element());
                continue;
            }
            let (on_navigate, plain_name) = (self.on_navigate.clone(), artist.name);
            let warm = id.is_none().then(|| plain_name.clone());
            names.push(
                div()
                    .id(("artist-name", index))
                    .tab_index(0)
                    .cursor_pointer()
                    .hover(move |style| style.text_color(hover_color))
                    .child(name)
                    .when_some(warm, |link, name| {
                        link.on_hover(move |hovered, _, _| {
                            if *hovered {
                                let name = name.clone();
                                runtime::detach(async move {
                                    resolve_artist_id(name).await;
                                });
                            }
                        })
                    })
                    // a press on a name is not a press on its row
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        open(
                            id.clone(),
                            plain_name.clone(),
                            on_navigate.clone(),
                            view,
                            window,
                            cx,
                        );
                    })
                    .into_any_element(),
            );
        }
        if count == 0 {
            return div().into_any_element();
        }

        let line = div()
            .flex()
            .flex_none()
            .items_center()
            .whitespace_nowrap()
            .children(names);
        let shift = if hovered { overflow + 6. } else { 0. };
        let line = if generation == 0 || overflow <= 0. {
            line.into_any_element()
        } else {
            let (from, to) = if hovered {
                (0., -shift)
            } else {
                (-(overflow + 6.), 0.)
            };
            let duration = if hovered {
                (overflow * 14.).max(800.) as u64
            } else {
                300
            };
            line.relative()
                .with_animation(
                    ("artist-marquee", generation),
                    Animation::new(Duration::from_millis(duration)),
                    move |line, delta| line.left(px(from + (to - from) * delta)),
                )
                .into_any_element()
        };

        let measure = {
            let state = state.clone();
            move |bounds: Vec<Bounds<Pixels>>, window: &mut Window, cx: &mut App| {
                let (Some(outer), Some(inner)) = (bounds.first(), bounds.get(1)) else {
                    return;
                };
                let now = f32::from(inner.size.width - outer.size.width).max(0.);
                if (now - state.read(cx).overflow).abs() > 0.5 {
                    let state = state.clone();
                    window.on_next_frame(move |_, cx| {
                        state.update(cx, |state, cx| {
                            state.overflow = now;
                            cx.notify();
                        });
                    });
                }
            }
        };
        let edge = |angle: f32| {
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .w(px(14.))
                .bg(linear_gradient(
                    angle,
                    linear_color_stop(fade_color, 0.),
                    linear_color_stop(fade_color.opacity(0.), 1.),
                ))
        };

        div()
            .id(self.id)
            .relative()
            .flex()
            .items_center()
            .min_w_0()
            .max_w_full()
            .overflow_hidden()
            .on_hover(move |hovered, _, cx| {
                state.update(cx, |state, cx| {
                    state.hovered = *hovered;
                    state.generation += 1;
                    cx.notify();
                });
            })
            .child(
                div()
                    .flex()
                    .min_w_0()
                    .on_children_prepainted(measure)
                    // the first child spans the box, the second keeps the natural width
                    .relative()
                    .child(
                        canvas(|_, _, _| (), |_, (), _, _| {})
                            .absolute()
                            .size_full(),
                    )
                    .child(line),
            )
            .when(overflow > 0. && hovered, |link| {
                link.child(edge(90.).left_0())
            })
            .when(overflow > 0., |link| link.child(edge(270.).right_0()))
            .into_any_element()
    }
}
