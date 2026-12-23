//! The little artist pictures before the names (`ArtistAvatar.tsx`).

use gpui::{
    App, Asset, Hsla, IntoElement, ParentElement as _, Pixels, RenderOnce, Styled as _, Window,
    div, px,
};

use crate::{models::TrackArtist, theme::radius, ui::CoverImage, util::cover};

const PIXELS: u32 = 96;
const OVERLAP: f32 = 0.35;
const RING: f32 = 1.5;

/// The picture of an artist, asked for once per run.
enum ArtistPicture {}

impl Asset for ArtistPicture {
    type Source = String;
    type Output = Option<String>;

    // the trait needs a `Send + 'static` future; an `async fn` would capture `&mut App`
    #[allow(clippy::manual_async_fn)]
    fn load(id: String, _: &mut App) -> impl Future<Output = Self::Output> + Send + 'static {
        async move {
            let url =
                crate::runtime::io(
                    async move { crate::innertube::catalog::artist_image(&id).await },
                )
                .await;
            url.ok()?.ok()?
        }
    }
}

/// Up to two round pictures of a track's artists, the first on top.
#[derive(IntoElement)]
pub(super) struct ArtistAvatar {
    artists: Vec<String>,
    size: Pixels,
    ring: Hsla,
}

impl ArtistAvatar {
    /// `ring` is the background the overlap is cut out with.
    pub(super) fn new(artists: &[TrackArtist], size: Pixels, ring: Hsla) -> Self {
        let mut ids: Vec<String> = Vec::new();
        for id in artists.iter().filter_map(|a| a.id.clone()) {
            if id != "unknown" && !ids.contains(&id) && ids.len() < 2 {
                ids.push(id);
            }
        }
        Self {
            artists: ids,
            size,
            ring,
        }
    }
}

impl RenderOnce for ArtistAvatar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let size = self.size;
        let urls: Vec<String> = self
            .artists
            .iter()
            .filter_map(|id| window.use_asset::<ArtistPicture>(id, cx).flatten())
            .collect();
        let circle = |url: &str| {
            CoverImage::new(cover::sized(url, PIXELS))
                .size(size)
                .radius(radius::FULL)
                .placeholder(crate::theme::white(0.1))
        };
        let step = size * (1. - OVERLAP);
        let count = urls.len();
        div()
            .relative()
            .flex_none()
            .h(size)
            .w(match count {
                0 => px(0.),
                1 => size,
                _ => size + step,
            })
            .children(
                urls.get(1)
                    .map(|url| div().absolute().top_0().left(step).child(circle(url))),
            )
            .children(urls.first().map(|url| {
                let ring = if count > 1 { px(RING) } else { px(0.) };
                div()
                    .absolute()
                    .top(-ring)
                    .left(-ring)
                    .p(ring)
                    .rounded(radius::FULL)
                    .bg(if count > 1 {
                        self.ring
                    } else {
                        gpui::transparent_black()
                    })
                    .child(circle(url))
            }))
    }
}
