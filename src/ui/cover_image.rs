//! `features/covers/ui/{CoverImage,AppImage}.tsx` and `lib/coverArt.ts`: artwork with placeholder,
//! retries, the `hqdefault` fallback and the letterbox crop.

use std::{sync::Arc, time::Duration};

use gpui::{
    Animation, AnimationExt as _, AnyElement, App, AppContext as _, Asset, Corners, Div, Hsla,
    InteractiveElement as _, IntoElement, ObjectFit, ParentElement as _, Pixels, RenderImage,
    RenderOnce, SharedString, Styled, StyledImage as _, Window, div, img,
    prelude::FluentBuilder as _, px, svg,
};

use crate::{
    theme::{ActiveTheme as _, white},
    util::{blur, cover, image_cache},
};

const RETRY_DELAYS: [u64; 3] = [1, 5, 20];
const DEFAULT_DISPLAY: f32 = 140.;

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
struct CoverKey {
    url: SharedString,
    square: bool,
    max_side: u32,
}

enum CoverAsset {}

impl Asset for CoverAsset {
    type Source = CoverKey;
    type Output = Result<Arc<RenderImage>, Arc<anyhow::Error>>;

    // the trait needs a `Send + 'static` future; an `async fn` would capture `&mut App`
    #[allow(clippy::manual_async_fn)]
    fn load(key: CoverKey, _: &mut App) -> impl Future<Output = Self::Output> + Send + 'static {
        async move { load_cover(key).await.map_err(Arc::new) }
    }
}

fn hq_fallback(url: &str) -> Option<String> {
    ["/maxresdefault.jpg", "/sddefault.jpg"]
        .iter()
        .find(|name| url.contains(**name))
        .map(|name| url.replace(name, "/hqdefault.jpg"))
}

async fn fetch(mut url: String) -> anyhow::Result<bytes::Bytes> {
    let remote = url.starts_with("http");
    let mut attempt = 0;
    loop {
        let error = match blur::load_bytes(url.clone()).await {
            Ok(bytes) => return Ok(bytes),
            Err(error) => error,
        };
        let refused = error
            .downcast_ref::<blur::Status>()
            .is_some_and(|status| (400..500).contains(&status.0) && status.0 != 429);
        if refused && let Some(smaller) = hq_fallback(&url) {
            url = smaller;
            continue;
        }
        if refused || !remote || attempt >= RETRY_DELAYS.len() {
            return Err(error);
        }
        let delay = Duration::from_secs(RETRY_DELAYS[attempt]);
        crate::runtime::io(async move { tokio::time::sleep(delay).await }).await?;
        attempt += 1;
    }
}

async fn load_cover(key: CoverKey) -> anyhow::Result<Arc<RenderImage>> {
    let bytes = fetch(key.url.to_string()).await?;
    let mut image = blur::decode(bytes).await?;
    blur::blocking(move || {
        let (width, height) = (image.width(), image.height());
        // a 4:3 video thumbnail has black bars: take the centre square inside them (`scale(1.34)`)
        if key.square && width as f32 >= height as f32 * 1.2 {
            let side = ((height as f32 / 1.34) as u32).clamp(1, width);
            image = image.crop_imm((width - side) / 2, (height - side) / 2, side, side);
        }
        if image.width().min(image.height()) > key.max_side.saturating_mul(3) / 2 {
            let scale = key.max_side as f32 / image.width().min(image.height()) as f32;
            image = image.thumbnail(
                (image.width() as f32 * scale) as u32,
                (image.height() as f32 * scale) as u32,
            );
        }
        anyhow::Ok(blur::render_image(image.to_rgba8()))
    })
    .await?
}

type Fallback = Box<dyn FnOnce(&mut Window, &mut App) -> AnyElement>;

/// Artwork drawn with `object-fit: cover`. By default it fills its parent.
#[derive(IntoElement)]
pub struct CoverImage {
    url: SharedString,
    size: Option<Pixels>,
    display: f32,
    corners: Corners<Pixels>,
    grayscale: bool,
    opacity: f32,
    placeholder: Option<Hsla>,
    pulse: bool,
    square: bool,
    fallback: Option<Fallback>,
    fallback_icon: Option<SharedString>,
    hover_group: Option<SharedString>,
}

impl CoverImage {
    /// `url` may be remote, a local file or an `images/…` asset. Empty draws nothing.
    pub fn new(url: impl Into<SharedString>) -> Self {
        Self {
            url: url.into(),
            size: None,
            display: DEFAULT_DISPLAY,
            corners: Corners::default(),
            grayscale: false,
            opacity: 1.,
            placeholder: None,
            pulse: false,
            square: true,
            fallback: None,
            fallback_icon: None,
            hover_group: None,
        }
    }

    /// A fixed square of this side.
    pub fn size(mut self, side: Pixels) -> Self {
        self.size = Some(side);
        self.display = f32::from(side);
        self
    }

    /// The side it is shown at when it fills its parent; picks the downloaded size.
    pub fn display_size(mut self, side: Pixels) -> Self {
        self.display = f32::from(side);
        self
    }

    pub fn radius(mut self, radius: Pixels) -> Self {
        self.corners = Corners::all(radius);
        self
    }

    pub fn corners(mut self, corners: Corners<Pixels>) -> Self {
        self.corners = corners;
        self
    }

    pub fn grayscale(mut self, grayscale: bool) -> Self {
        self.grayscale = grayscale;
        self
    }

    pub fn opacity(mut self, opacity: f32) -> Self {
        self.opacity = opacity;
        self
    }

    /// Color shown while loading; `bg_panel` when unset.
    pub fn placeholder(mut self, color: Hsla) -> Self {
        self.placeholder = Some(color);
        self
    }

    /// Makes the placeholder pulse.
    pub fn pulse(mut self) -> Self {
        self.pulse = true;
        self
    }

    /// For a box that is not square: keeps the whole picture, no letterbox crop.
    pub fn wide(mut self) -> Self {
        self.square = false;
        self
    }

    /// Drawn when the image cannot be loaded or the url is empty.
    pub fn fallback(
        mut self,
        build: impl FnOnce(&mut Window, &mut App) -> AnyElement + 'static,
    ) -> Self {
        self.fallback = Some(Box::new(build));
        self
    }

    /// A centred monochrome icon as the fallback.
    pub fn fallback_icon(mut self, path: impl Into<SharedString>) -> Self {
        self.fallback_icon = Some(path.into());
        self
    }

    /// Brightens while the named group is hovered (`group-hover:brightness-[1.15]`).
    pub fn hover_group(mut self, group: impl Into<SharedString>) -> Self {
        self.hover_group = Some(group.into());
        self
    }
}

fn rounded<E: Styled>(mut element: E, corners: Corners<Pixels>) -> E {
    element = element
        .rounded_tl(corners.top_left)
        .rounded_tr(corners.top_right);
    element
        .rounded_bl(corners.bottom_left)
        .rounded_br(corners.bottom_right)
}

fn fill_box(size: Option<Pixels>) -> Div {
    match size {
        Some(side) => div().flex_none().size(side),
        None => div().size_full(),
    }
}

impl RenderOnce for CoverImage {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.colors().clone();
        let corners = self.corners;
        let base = fill_box(self.size).relative().opacity(self.opacity);
        let failed = |fallback: Option<Fallback>,
                      icon: Option<SharedString>,
                      window: &mut Window,
                      cx: &mut App| {
            if let Some(build) = fallback {
                return Some(build(window, cx));
            }
            icon.map(|path| {
                rounded(div(), corners)
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        svg()
                            .path(path)
                            .size(px(20.))
                            .text_color(colors.text_tertiary),
                    )
                    .into_any_element()
            })
        };
        if self.url.is_empty() {
            return base.children(failed(self.fallback, self.fallback_icon, window, cx));
        }

        let overlay = self.hover_group.map(|group| {
            rounded(div(), corners)
                .absolute()
                .inset_0()
                .group_hover(group, |style| style.bg(white(0.08)))
        });

        // vector assets go to GPUI's own renderer
        if self.url.ends_with(".svg") {
            let picture = rounded(img(self.url.clone()), corners)
                .size_full()
                .object_fit(ObjectFit::Cover)
                .grayscale(self.grayscale);
            return base.child(picture).children(overlay);
        }

        let max_side = ((self.display * 2.).ceil().max(1.) as u32).div_ceil(64) * 64;
        let key = CoverKey {
            url: cover::sized(&self.url, max_side).into(),
            square: self.square,
            max_side,
        };
        let id = SharedString::from(format!("cover-{}-{}", key.url, max_side));
        let waited = window.use_keyed_state(id.clone(), cx, |_, _| false);
        match window.use_asset::<CoverAsset>(&key, cx) {
            None => {
                waited.update(cx, |waited, _| *waited = true);
                let color = self.placeholder.unwrap_or(colors.bg_panel);
                let block = rounded(div(), corners).size_full().bg(color);
                base.child(if self.pulse {
                    crate::ui::pulse(id, block).into_any_element()
                } else {
                    block.into_any_element()
                })
            }
            Some(Err(_)) => base.children(failed(self.fallback, self.fallback_icon, window, cx)),
            Some(Ok(data)) => {
                let asset_id = image_cache::asset_id::<CoverAsset>(&key);
                let bytes = image_cache::image_bytes(&data);
                let evict_key = key.clone();
                image_cache::track(
                    asset_id,
                    bytes,
                    move || {
                        Box::new(move |cx| {
                            if let Some(Ok(image)) = cx.fetch_asset::<CoverAsset>(&evict_key) {
                                cx.drop_image(image, None);
                            }
                            cx.remove_asset::<CoverAsset>(&evict_key);
                        })
                    },
                    cx,
                );
                let picture = rounded(img(data), corners)
                    .size_full()
                    .object_fit(ObjectFit::Cover)
                    .grayscale(self.grayscale);
                let picture = picture.into_any_element();
                let fade = *waited.read(cx);
                base.map(|base| {
                    if fade {
                        base.child(div().size_full().child(picture).with_animation(
                            id,
                            Animation::new(Duration::from_millis(220)),
                            |layer, delta| layer.opacity(delta),
                        ))
                    } else {
                        base.child(picture)
                    }
                })
                .children(overlay)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_large_thumbnails_fall_back_to_hq() {
        assert_eq!(
            hq_fallback("https://i.ytimg.com/vi/x/maxresdefault.jpg").as_deref(),
            Some("https://i.ytimg.com/vi/x/hqdefault.jpg")
        );
        assert_eq!(hq_fallback("https://i.ytimg.com/vi/x/hqdefault.jpg"), None);
    }
}
