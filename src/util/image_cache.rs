//! Keeps GPUI's process-wide asset cache bounded: pictures that have not been on screen lately
//! are dropped from the CPU cache and from the sprite atlas after the frame that stopped using them.
//!
//! The cache is thread-local and must only be used from the UI thread, where GPUI renders.

use std::{
    any::TypeId,
    cell::RefCell,
    collections::{HashMap, VecDeque},
    hash::{DefaultHasher, Hash, Hasher},
};

use gpui::{App, Asset, RenderImage};

/// How many bytes of decoded pictures the asset cache may hold.
const BUDGET: usize = 192 * 1024 * 1024;

struct Cache {
    sizes: HashMap<u64, usize>,
    order: VecDeque<u64>,
    evict: HashMap<u64, Box<dyn FnOnce(&mut App)>>,
    bytes: usize,
}

thread_local! {
    static CACHE: RefCell<Cache> = RefCell::new(Cache {
        sizes: HashMap::new(),
        order: VecDeque::new(),
        evict: HashMap::new(),
        bytes: 0,
    });
}

/// An id of an asset key, unique across the asset types.
pub fn asset_id<A: Asset>(key: &A::Source) -> u64 {
    let mut hasher = DefaultHasher::new();
    TypeId::of::<A>().hash(&mut hasher);
    key.hash(&mut hasher);
    hasher.finish()
}

/// Pixel bytes an image occupies in memory.
pub fn image_bytes(image: &RenderImage) -> usize {
    image.as_bytes(0).map_or(0, |bytes| bytes.len())
}

/// Records a picture that is about to be drawn. If the cache outgrows its budget, the least
/// recently used pictures are evicted after this frame through the closure `make_evict` returns.
pub fn track(
    id: u64,
    bytes: usize,
    make_evict: impl FnOnce() -> Box<dyn FnOnce(&mut App) + 'static>,
    cx: &mut App,
) {
    let expired = CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some(old) = cache.sizes.insert(id, bytes) {
            cache.bytes -= old;
            if let Some(at) = cache.order.iter().position(|key| *key == id) {
                cache.order.remove(at);
            }
        }
        cache.order.push_back(id);
        if !cache.evict.contains_key(&id) {
            cache.evict.insert(id, make_evict());
        }
        cache.bytes += bytes;

        let mut expired: Vec<Box<dyn FnOnce(&mut App)>> = Vec::new();
        while cache.bytes > BUDGET && cache.order.len() > 1 {
            let Some(oldest) = cache.order.pop_front() else {
                break;
            };
            if oldest == id {
                // the picture on screen right now is always the last to go
                cache.order.push_back(oldest);
                break;
            }
            if let Some(size) = cache.sizes.remove(&oldest) {
                cache.bytes -= size;
            }
            if let Some(evict) = cache.evict.remove(&oldest) {
                expired.push(evict);
            }
        }
        expired
    });
    if !expired.is_empty() {
        cx.defer(move |cx| {
            for evict in expired {
                evict(cx);
            }
        });
    }
}
