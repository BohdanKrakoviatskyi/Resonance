//! Image bytes from the network, disk or assets, and blurred copies (the stand-in for CSS `blur`).

use std::{
    collections::{HashMap, VecDeque},
    future::Future,
    hash::Hash,
    sync::{Arc, LazyLock},
    time::Duration,
};

use anyhow::{Context as _, anyhow};
use gpui::RenderImage;
use image::{DynamicImage, RgbaImage, imageops};
use parking_lot::Mutex;

use crate::{assets::Assets, innertube, runtime};

/// Longest side of the thumbnail that gets blurred.
const BLUR_SIDE: u32 = 64;
const CACHE_SIZE: usize = 64;

/// A small least-recently-used map.
pub(crate) struct Lru<K, V> {
    capacity: usize,
    map: HashMap<K, V>,
    order: VecDeque<K>,
}

impl<K: Clone + Eq + Hash, V: Clone> Lru<K, V> {
    pub(crate) fn new(capacity: usize) -> Self {
        Self {
            capacity,
            map: HashMap::new(),
            order: VecDeque::new(),
        }
    }

    pub(crate) fn get(&mut self, key: &K) -> Option<V> {
        let value = self.map.get(key)?.clone();
        self.touch(key);
        Some(value)
    }

    pub(crate) fn insert(&mut self, key: K, value: V) {
        if self.map.insert(key.clone(), value).is_some() {
            self.touch(&key);
            return;
        }
        self.order.push_back(key);
        while self.order.len() > self.capacity {
            if let Some(oldest) = self.order.pop_front() {
                self.map.remove(&oldest);
            }
        }
    }

    fn touch(&mut self, key: &K) {
        if let Some(at) = self.order.iter().position(|k| k == key)
            && let Some(key) = self.order.remove(at)
        {
            self.order.push_back(key);
        }
    }
}

/// The server answered with an error status; 4xx is not worth another try.
#[derive(Debug, thiserror::Error)]
#[error("image request failed with status {0}")]
pub(crate) struct Status(pub(crate) u16);

/// Bytes of `url`: http(s), a local file (`file://` or a path) or an embedded `images/…` asset.
pub(crate) async fn load_bytes(url: String) -> anyhow::Result<Vec<u8>> {
    #[cfg(test)]
    let url = snapshot_cover(url);
    if url.starts_with("images/") || url.starts_with("icons/") {
        return Assets::get(&url)
            .map(|file| file.data.into_owned())
            .ok_or_else(|| anyhow!("no asset {url}"));
    }
    runtime::io(async move {
        if url.starts_with("http://") || url.starts_with("https://") {
            let response = innertube::http()
                .get(&url)
                .timeout(Duration::from_secs(20))
                .send()
                .await?;
            let status = response.status();
            if !status.is_success() {
                return Err(anyhow::Error::new(Status(status.as_u16())));
            }
            Ok(response.bytes().await?.to_vec())
        } else {
            let path = url.strip_prefix("file://").unwrap_or(&url);
            tokio::fs::read(path)
                .await
                .with_context(|| format!("reading {path}"))
        }
    })
    .await?
}

/// Pictures of the network are replaced by those in the folder `LINER_SNAPSHOT_COVERS`, so that
/// snapshots drawn without a connection still show covers.
#[cfg(test)]
fn snapshot_cover(url: String) -> String {
    use std::hash::{Hash as _, Hasher as _};
    let Some(folder) = std::env::var_os("LINER_SNAPSHOT_COVERS") else {
        return url;
    };
    if !url.starts_with("http") {
        return url;
    }
    let mut pictures: Vec<_> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(|file| Some(file.ok()?.path()))
        .collect();
    pictures.sort();
    if pictures.is_empty() {
        return url;
    }
    let mut hash = std::hash::DefaultHasher::new();
    // the same picture in another size has the same address up to its last part
    url.split(['=', '?']).next().hash(&mut hash);
    pictures[hash.finish() as usize % pictures.len()]
        .display()
        .to_string()
}

/// Runs cpu work on a blocking thread.
pub(crate) async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> anyhow::Result<T> {
    Ok(runtime::io(async move { tokio::task::spawn_blocking(work).await }).await??)
}

/// Downloads and decodes `url`.
pub(crate) async fn load_image(url: String) -> anyhow::Result<DynamicImage> {
    let bytes = load_bytes(url).await?;
    blocking(move || image::load_from_memory(&bytes))
        .await?
        .context("decoding the image")
}

/// Wraps decoded pixels for `img()`; GPUI wants BGRA.
pub(crate) fn render_image(mut pixels: RgbaImage) -> Arc<RenderImage> {
    for pixel in pixels.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    Arc::new(RenderImage::new(vec![image::Frame::new(pixels)]))
}

type BlurKey = (String, u32);

static CACHE: LazyLock<Mutex<Lru<BlurKey, Arc<RenderImage>>>> =
    LazyLock::new(|| Mutex::new(Lru::new(CACHE_SIZE)));

/// A blurred thumbnail of `url` (at most 64px a side), to be stretched over the surface.
/// `sigma` is measured in thumbnail pixels: a CSS `blur(32px)` over 800px is about 2.5.
pub fn blurred(url: String, sigma: f32) -> impl Future<Output = anyhow::Result<Arc<RenderImage>>> {
    async move {
        let key = (url.clone(), sigma.to_bits());
        if let Some(found) = CACHE.lock().get(&key) {
            return Ok(found);
        }
        let image = load_image(url).await?;
        let blurred = blocking(move || {
            let thumbnail = image.thumbnail(BLUR_SIDE, BLUR_SIDE).to_rgba8();
            imageops::fast_blur(&thumbnail, sigma)
        })
        .await?;
        let result = render_image(blurred);
        CACHE.lock().insert(key, result.clone());
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lru_drops_the_least_recently_used() {
        let mut lru = Lru::new(2);
        lru.insert(1, "a");
        lru.insert(2, "b");
        assert_eq!(lru.get(&1), Some("a"));
        lru.insert(3, "c");
        assert_eq!(lru.get(&2), None);
        assert_eq!(lru.get(&1), Some("a"));
        assert_eq!(lru.get(&3), Some("c"));
    }
}
