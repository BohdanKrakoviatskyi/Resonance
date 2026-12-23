//! `CoverBanner.tsx`: the album and playlist hero over a gradient of the cover's colors,
//! and its skeleton. `useBannerColor` lives in the gradient.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, AnyElement, App, Context, Div, ElementId, FontWeight, Hsla,
    IntoElement, ParentElement as _, RenderOnce, Rgba, SharedString, Styled as _, Task, Window,
    div, linear_color_stop, linear_gradient, prelude::FluentBuilder as _, px, relative,
};

use crate::{
    theme::{ActiveTheme as _, font, radius, text},
    ui::{Skeleton, action_row, button_block, hero_subtitle_line},
    util::color::{self, BannerColors},
};

const CROSSFADE: Duration = Duration::from_millis(600);
/// The color is solid down to here, then fades into the page.
const SOLID: f32 = 0.55;

/// The 48px name of a banner page (`BANNER_TITLE_CLASS`).
pub fn banner_title(title: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .min_w_0()
        .font_family(font::DISPLAY)
        .font_weight(FontWeight::BOLD)
        .text_size(px(68.))
        .line_height(relative(1.))
        .text_color(cx.colors().text_primary)
        .truncate()
        .child(title.into())
}

#[derive(Default)]
struct GradientState {
    source: Option<SharedString>,
    layers: Vec<(usize, BannerColors)>,
    next: usize,
    task: Option<Task<()>>,
}

impl GradientState {
    fn push(&mut self, colors: BannerColors) {
        if self.layers.last().is_some_and(|layer| layer.1 == colors) {
            return;
        }
        self.next += 1;
        if self.layers.len() > 1 {
            self.layers.remove(0);
        }
        self.layers.push((self.next, colors));
    }

    fn load(&mut self, source: Option<SharedString>, cx: &mut Context<Self>) {
        self.source = source.clone();
        self.task = None;
        let Some(url) = source else {
            self.layers.clear();
            return;
        };
        let cached = color::cached_banner(&url);
        if let Some(colors) = cached {
            self.push(colors);
        }
        self.task = Some(cx.spawn(async move |this, cx| {
            if cached.is_none() {
                let colors = match color::banner(url.to_string()).await {
                    Ok(colors) => colors,
                    Err(error) => {
                        log::debug!("banner colors: {error}");
                        return;
                    }
                };
                this.update(cx, |state, cx| {
                    state.push(colors);
                    cx.notify();
                })
                .ok();
            }
            // the layer underneath goes once the new one is opaque
            cx.background_executor()
                .timer(CROSSFADE + Duration::from_millis(100))
                .await;
            this.update(cx, |state, cx| {
                let keep = state.layers.len().saturating_sub(1);
                state.layers.drain(..keep);
                cx.notify();
            })
            .ok();
        }));
    }
}

fn mix(from: [u8; 3], to: f32, amount: f32, alpha: f32) -> Hsla {
    let channel = |c: u8| {
        let c = f32::from(c) / 255.;
        c + (to - c) * amount
    };
    Rgba {
        r: channel(from[0]),
        g: channel(from[1]),
        b: channel(from[2]),
        a: alpha,
    }
    .into()
}

fn vertical(from: Hsla, to: Hsla) -> gpui::Background {
    linear_gradient(180., linear_color_stop(from, 0.), linear_color_stop(to, 1.))
}

/// `color` under a white or black wash growing to `shade`, fading out below [`SOLID`].
fn layer(rgb: [u8; 3], wash: f32, shade: f32) -> Div {
    let top = mix(rgb, wash, 0., 1.);
    let middle = mix(rgb, wash, shade * SOLID, 1.);
    let bottom = mix(rgb, wash, shade, 0.);
    div()
        .absolute()
        .inset_0()
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .w_full()
                .h(relative(SOLID))
                .bg(vertical(top, middle)),
        )
        .child(
            div()
                .absolute()
                .top(relative(SOLID))
                .left_0()
                .w_full()
                .h(relative(1. - SOLID))
                .bg(vertical(middle, bottom)),
        )
}

#[derive(IntoElement)]
struct BannerGradient {
    id: ElementId,
    source: Option<SharedString>,
    placeholder: bool,
}

impl RenderOnce for BannerGradient {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(self.id, cx, |_, _| GradientState::default());
        if state.read(cx).source != self.source {
            let source = self.source.clone();
            state.update(cx, |state, cx| state.load(source, cx));
        }
        let dark = cx.theme().is_dark;
        let page = cx.colors().bg_primary;
        let layers = state.read(cx).layers.clone();
        let placeholder = (layers.is_empty() && self.placeholder).then(|| {
            div()
                .absolute()
                .inset_0()
                .child(Skeleton::new().absolute().inset_0())
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .bottom_0()
                        .w_full()
                        .h(relative(1. - SOLID))
                        .bg(vertical(page.opacity(0.), page)),
                )
        });
        div()
            .absolute()
            .inset_0()
            .overflow_hidden()
            .children(placeholder)
            .children(layers.into_iter().map(move |(id, colors)| {
                let fill = if dark {
                    layer(colors.dark, 0., 0.4)
                } else {
                    layer(colors.light, 1., 0.3)
                };
                fill.with_animation(
                    ("banner-layer", id),
                    Animation::new(CROSSFADE).with_easing(gpui::ease_out_quint()),
                    |fill, delta| fill.opacity(delta),
                )
            }))
    }
}

fn artwork_box(artwork: AnyElement, cx: &App) -> Div {
    div()
        .relative()
        .flex_none()
        .size(px(140.))
        .overflow_hidden()
        .rounded(crate::theme::radius::CONTROL)
        .bg(cx.colors().border_alpha_14)
        .child(artwork)
}

/// The cover, the name and the actions of an album or playlist page.
#[derive(IntoElement)]
pub struct CoverBanner {
    id: ElementId,
    artwork: Option<AnyElement>,
    color_source: Option<SharedString>,
    title: Option<AnyElement>,
    byline: Option<AnyElement>,
    subtitle: Option<AnyElement>,
    meta: Option<AnyElement>,
    actions: Vec<AnyElement>,
    trailing: Vec<AnyElement>,
}

impl CoverBanner {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            artwork: None,
            color_source: None,
            title: None,
            byline: None,
            subtitle: None,
            meta: None,
            actions: Vec::new(),
            trailing: Vec::new(),
        }
    }

    /// The 140px cover; round images with radius 6 yourself.
    pub fn artwork(mut self, artwork: impl IntoElement) -> Self {
        self.artwork = Some(artwork.into_any_element());
        self
    }

    /// The image whose colors make the gradient.
    pub fn color_source(mut self, url: Option<impl Into<SharedString>>) -> Self {
        self.color_source = url.map(Into::into).filter(|url| !url.is_empty());
        self
    }

    /// Usually [`banner_title`].
    pub fn title(mut self, title: impl IntoElement) -> Self {
        self.title = Some(title.into_any_element());
        self
    }

    pub fn byline(mut self, byline: impl IntoElement) -> Self {
        self.byline = Some(byline.into_any_element());
        self
    }

    pub fn subtitle(mut self, subtitle: impl IntoElement) -> Self {
        self.subtitle = Some(subtitle.into_any_element());
        self
    }

    pub fn meta(mut self, meta: impl IntoElement) -> Self {
        self.meta = Some(meta.into_any_element());
        self
    }

    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }

    pub fn trailing(mut self, action: impl IntoElement) -> Self {
        self.trailing.push(action.into_any_element());
        self
    }
}

fn banner_frame(gradient: BannerGradient, content: Div) -> Div {
    div()
        .relative()
        .flex()
        .flex_col()
        .w_full()
        .min_w_0()
        .overflow_hidden()
        .child(gradient)
        .child(content)
}

fn banner_content() -> Div {
    div()
        .relative()
        .flex()
        .flex_col()
        .min_w_0()
        .p(px(24.))
        .pb(px(20.))
}

impl RenderOnce for CoverBanner {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let has_actions = !self.actions.is_empty() || !self.trailing.is_empty();
        let both = self.subtitle.is_some() && self.meta.is_some();
        let facts = (self.subtitle.is_some() || self.meta.is_some()).then(|| {
            div()
                .mt(px(8.))
                .flex()
                .min_w_0()
                .items_center()
                .gap_x(px(6.))
                .children(
                    self.subtitle
                        .map(|s| div().min_w_0().flex_shrink(1.).child(s)),
                )
                .when(both, |row| {
                    row.child(
                        div()
                            .flex_none()
                            .text_size(text::LABEL)
                            .text_color(cx.colors().text_secondary)
                            .child("·"),
                    )
                })
                .children(self.meta.map(|m| div().flex_none().child(m)))
        });
        let header = div()
            .flex()
            .min_w_0()
            .items_end()
            .gap(px(20.))
            .children(self.artwork.map(|artwork| artwork_box(artwork, cx)))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(div().min_w_0().children(self.title))
                    .children(self.byline.map(|b| div().mt(px(6.)).min_w_0().child(b)))
                    .children(facts),
            );
        let content = banner_content().child(header).when(has_actions, |content| {
            content.child(action_row(self.actions, self.trailing).mt(px(16.)))
        });
        let gradient = BannerGradient {
            id: self.id,
            source: self.color_source,
            placeholder: false,
        };
        banner_frame(gradient, content)
    }
}

/// [`CoverBanner`] while the page loads; a preview fills in what is known.
#[derive(IntoElement)]
pub struct CoverBannerSkeleton {
    id: ElementId,
    artwork: Option<AnyElement>,
    color_source: Option<SharedString>,
    title: Option<SharedString>,
    subtitle: Option<SharedString>,
}

impl CoverBannerSkeleton {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            artwork: None,
            color_source: None,
            title: None,
            subtitle: None,
        }
    }

    pub fn artwork(mut self, artwork: impl IntoElement) -> Self {
        self.artwork = Some(artwork.into_any_element());
        self
    }

    pub fn color_source(mut self, url: Option<impl Into<SharedString>>) -> Self {
        self.color_source = url.map(Into::into).filter(|url| !url.is_empty());
        self
    }

    pub fn title(mut self, title: Option<SharedString>) -> Self {
        self.title = title;
        self
    }

    pub fn subtitle(mut self, subtitle: Option<SharedString>) -> Self {
        self.subtitle = subtitle;
        self
    }
}

impl RenderOnce for CoverBannerSkeleton {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let artwork = self.artwork.unwrap_or_else(|| {
            Skeleton::new()
                .size_full()
                .rounded(crate::theme::radius::CONTROL)
                .into_any_element()
        });
        let subtitle = self.title.as_ref().and(self.subtitle);
        let title = match self.title {
            Some(title) => banner_title(title, cx).into_any_element(),
            None => Skeleton::new()
                .h(px(44.))
                .w(relative(0.4))
                .rounded(radius::CONTROL)
                .into_any_element(),
        };
        let subtitle = match subtitle {
            Some(subtitle) => hero_subtitle_line(subtitle, cx)
                .flex_shrink(1.)
                .into_any_element(),
            None => Skeleton::new()
                .flex_none()
                .h(px(18.))
                .w(px(120.))
                .rounded(crate::theme::radius::CONTROL)
                .into_any_element(),
        };
        let buttons = |name: &'static str, widths: &[f32]| {
            div().flex().items_center().gap(px(8.)).children(
                widths
                    .iter()
                    .enumerate()
                    .map(|(index, width)| div().child(button_block(*width).id((name, index)))),
            )
        };
        let content = banner_content()
            .child(
                div()
                    .flex()
                    .min_w_0()
                    .items_end()
                    .gap(px(20.))
                    .child(artwork_box(artwork, cx))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(title)
                            .child(
                                div()
                                    .mt(px(8.))
                                    .flex()
                                    .min_w_0()
                                    .items_center()
                                    .gap_x(px(10.))
                                    .child(subtitle)
                                    .child(
                                        Skeleton::new()
                                            .flex_none()
                                            .h(px(14.))
                                            .w(px(160.))
                                            .rounded(crate::theme::radius::CONTROL),
                                    ),
                            ),
                    ),
            )
            .child(
                div()
                    .mt(px(16.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
                    .child(buttons("banner-action", &[120., 52.]))
                    .child(buttons("banner-trailing", &[205., 140., 52.])),
            );
        let gradient = BannerGradient {
            id: self.id,
            source: self.color_source,
            placeholder: true,
        };
        banner_frame(gradient, content)
    }
}
