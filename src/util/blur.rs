//! Image bytes from the network, disk or assets, and blurred copies (the stand-in for CSS `blur`).

use std::{
    collections::{HashMap, VecDeque},
    hash::Hash,
    sync::{Arc, LazyLock},
    time::Duration,
};

use anyhow::{Context as _, anyhow};
use bytes::Bytes;
use gpui::RenderImage;
use image::{DynamicImage, RgbaImage, imageops};
use parking_lot::Mutex;

use crate::{
    assets::Assets,
    innertube,
    runtime,
    util::cover,
};

/// Longest side of the thumbnail that gets blurred.
const BLUR_SIDE: u32 = 64;
const CACHE_SIZE: usize = 64;
/// How many decoded source pictures are kept, in bytes.
const DECODED_BYTES: usize = 32 * 1024 * 1024;
/// How many pictures are decoded at the same time.
const DECODERS: usize = 4;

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
pub(crate) async fn load_bytes(url: String) -> anyhow::Result<Bytes> {
    if url.starts_with("images/") || url.starts_with("icons/") {
        return Assets::get(&url)
            .map(|file| Bytes::copy_from_slice(&file.data))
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
            Ok(response.bytes().await?)
        } else {
            let path = url.strip_prefix("file://").unwrap_or(&url);
            tokio::fs::read(path)
                .await
                .with_context(|| format!("reading {path}"))
                .map(Bytes::from)
        }
    })
    .await?
}

/// Runs cpu work on a blocking thread.
pub(crate) async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> anyhow::Result<T> {
    Ok(runtime::io(async move { tokio::task::spawn_blocking(work).await }).await??)
}

/// Decodes picture bytes, limiting how many decodes run at once so that a burst of covers cannot
/// spike the resident memory and CPU.
pub(crate) async fn decode(bytes: Bytes) -> anyhow::Result<DynamicImage> {
    static SLOTS: LazyLock<tokio::sync::Semaphore> =
        LazyLock::new(|| tokio::sync::Semaphore::new(DECODERS));
    let _slot = SLOTS.acquire().await?;
    blocking(move || image::load_from_memory(&bytes))
        .await?
        .context("decoding the image")
}

/// Decoded source pictures, so the same url is not fetched and decoded again for its blur, crop,
/// colours and brightness. Bounded by the pixels it holds.
struct Decoded {
    entries: HashMap<String, (Arc<DynamicImage>, usize)>,
    order: VecDeque<String>,
    bytes: usize,
}

impl Decoded {
    fn new() -> Self {
        Self {
            entries: HashMap::new(),
            order: VecDeque::new(),
            bytes: 0,
        }
    }

    fn get(&mut self, key: &str) -> Option<Arc<DynamicImage>> {
        let image = self.entries.get(key)?.0.clone();
        if let Some(at) = self.order.iter().position(|k| k == key)
            && let Some(key) = self.order.remove(at)
        {
            self.order.push_back(key);
        }
        Some(image)
    }

    fn insert(&mut self, key: String, image: Arc<DynamicImage>) {
        let size = image_bytes(&image);
        if let Some((_old, old_size)) = self.entries.insert(key.clone(), (image, size)) {
            self.bytes -= old_size;
            if let Some(at) = self.order.iter().position(|k| k == &key)
                && let Some(key) = self.order.remove(at)
            {
                self.order.push_back(key);
            }
        } else {
            self.order.push_back(key);
        }
        self.bytes += size;
        while self.bytes > DECODED_BYTES {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            if let Some((_, size)) = self.entries.remove(&oldest) {
                self.bytes -= size;
            }
        }
    }
}

fn image_bytes(image: &DynamicImage) -> usize {
    image.width() as usize * image.height() as usize * image.color().bytes_per_pixel() as usize
}

static DECODED: LazyLock<Mutex<Decoded>> = LazyLock::new(|| Mutex::new(Decoded::new()));

/// Downloads and decodes `url`, reusing a decoded copy when there is one.
pub(crate) async fn load_image(url: String) -> anyhow::Result<Arc<DynamicImage>> {
    if let Some(found) = DECODED.lock().get(&url) {
        return Ok(found);
    }
    let bytes = load_bytes(url.clone()).await?;
    let image = Arc::new(decode(bytes).await?);
    DECODED.lock().insert(url, image.clone());
    Ok(image)
}

/// Wraps decoded pixels for `img()`; GPUI wants BGRA.
pub(crate) fn render_image(mut pixels: RgbaImage) -> Arc<RenderImage> {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    Arc::new(RenderImage::new(vec![image::Frame::new(pixels)]))
}

type BlurKey = (String, u32);

static CACHE: LazyLock<Mutex<Lru<BlurKey, Arc<RenderImage>>>> =
    LazyLock::new(|| Mutex::new(Lru::new(CACHE_SIZE)));

/// The 64px blurred copy of an already decoded picture.
pub(crate) fn blurred_pixels(image: &DynamicImage, sigma: f32) -> RgbaImage {
    let thumbnail = image.thumbnail(BLUR_SIDE, BLUR_SIDE).to_rgba8();
    imageops::fast_blur(&thumbnail, sigma)
}

/// A blurred thumbnail of `url` (at most 64px a side), to be stretched over the surface.
/// `sigma` is measured in thumbnail pixels: a CSS `blur(32px)` over 800px is about 2.5.
pub async fn blurred(url: String, sigma: f32) -> anyhow::Result<Arc<RenderImage>> {
    let url = cover::sized(&url, BLUR_SIDE);
    let key = (url.clone(), sigma.to_bits());
    if let Some(found) = CACHE.lock().get(&key) {
        return Ok(found);
    }
    let image = load_image(url).await?;
    let blurred = blocking(move || blurred_pixels(&image, sigma)).await?;
    let result = render_image(blurred);
    CACHE.lock().insert(key, result.clone());
    Ok(result)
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

    #[test]
    fn decoded_pictures_fit_the_byte_budget() {
        let mut decoded = Decoded::new();
        let picture = || Arc::new(DynamicImage::ImageRgba8(RgbaImage::new(1024, 1024)));
        for index in 0..(DECODED_BYTES / (1024 * 1024 * 4)) + 2 {
            decoded.insert(format!("picture-{index}"), picture());
        }
        assert!(decoded.bytes <= DECODED_BYTES);
        assert!(decoded.entries.len() < DECODED_BYTES / (1024 * 1024 * 4) + 2);
        // the newest picture is still there, the oldest are gone
        assert!(decoded.get("picture-0").is_none());
    }
}
