//! `ArtistAvatar.tsx` with `artistAvatar.ts`: the round pictures of up to two credited artists.

use std::collections::HashSet;

use gpui::{
    App, Asset, IntoElement, ParentElement as _, Pixels, RenderOnce, SharedString, Styled as _,
    Window, div, prelude::FluentBuilder as _, px,
};

use super::resolver::is_artist_id;
use crate::{
    innertube::catalog,
    models::TrackArtist,
    runtime,
    theme::ActiveTheme as _,
    ui::{CoverImage, pulse},
    util::cover,
};

/// The size pictures are asked for.
const PIXELS: u32 = 96;
const OVERLAP: f32 = 0.35;
const GAP: f32 = 1.5;

/// The picture of an artist page, asked for once per run.
enum AvatarAsset {}

impl Asset for AvatarAsset {
    type Source = String;
    type Output = Option<SharedString>;

    // the trait needs a `Send + 'static` future; an `async fn` would capture `&mut App`
    #[allow(clippy::manual_async_fn)]
    fn load(id: String, _: &mut App) -> impl Future<Output = Self::Output> + Send + 'static {
        async move {
            let answer = runtime::io(async move { catalog::artist_image(&id).await }).await;
            let url = answer.ok()?.ok()??;
            Some(cover::sized(&url, PIXELS).into())
        }
    }
}

#[derive(IntoElement)]
pub struct ArtistAvatar {
    artists: Vec<TrackArtist>,
    size: Pixels,
}

impl ArtistAvatar {
    pub fn new(artists: Vec<TrackArtist>, size: Pixels) -> Self {
        Self { artists, size }
    }
}

impl RenderOnce for ArtistAvatar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let mut seen = HashSet::new();
        let urls: Vec<Option<SharedString>> = self
            .artists
            .iter()
            .filter_map(|artist| artist.id.clone())
            .filter(|id| is_artist_id(id) && seen.insert(id.clone()))
            .take(2)
            .filter_map(|id| match window.use_asset::<AvatarAsset>(&id, cx) {
                // still loading: a pulsing disc; no picture: nothing
                None => Some(None),
                Some(url) => url.map(Some),
            })
            .collect();
        let size = self.size;
        let step = size * (1. - OVERLAP);
        let width = match urls.len() {
            0 => px(0.),
            count => size + step * (count - 1) as f32,
        };
        let colors = cx.colors();
        let (disc, page) = (colors.text_secondary.opacity(0.2), colors.bg_primary);
        let ringed = urls.len() > 1;

        let circle = |index: usize, url: Option<SharedString>| {
            let inner = match url {
                Some(url) => div().size(size).child(
                    CoverImage::new(url)
                        .size(size)
                        .radius(size / 2.)
                        .placeholder(disc),
                ),
                None => div().size(size).child(pulse(
                    ("avatar-pulse", index),
                    div().size(size).rounded_full().bg(disc),
                )),
            };
            // the first lies on top and cuts a gap into the second
            let gap = if ringed && index == 0 { GAP } else { 0. };
            div()
                .absolute()
                .top(px(-gap))
                .left(step * index as f32 - px(gap))
                .size(size + px(gap * 2.))
                .p(px(gap))
                .rounded_full()
                .when(gap > 0., |disc| disc.bg(page))
                .child(inner)
        };

        let mut stack = div().relative().flex_none().w(width).h(size);
        for (index, url) in urls.into_iter().enumerate().rev() {
            stack = stack.child(circle(index, url));
        }
        stack
    }
}
