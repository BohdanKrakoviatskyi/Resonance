//! An HLS stream downloaded segment by segment and read as one file.

use std::{
    future::Future,
    io::{self, Read, Seek, SeekFrom},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use parking_lot::{Condvar, Mutex};
use tokio::sync::Notify;

use super::buffer::{CacheSink, OnComplete, ProgressiveGuard};
use crate::{
    innertube, runtime,
    soundcloud::media::{Piece, Segments},
};

/// How many segments past the reader the download may run.
const READ_AHEAD: usize = 16;
/// How many already played segments stay in memory, so short seeks back do not refetch them.
const KEEP_BEHIND: usize = 2;
const RETRIES: u32 = 3;

struct Inner {
    init: Option<Arc<Vec<u8>>>,
    parts: Vec<Option<Arc<Vec<u8>>>>,
    /// The header and the segments before this one are in the progressive cache.
    init_written: bool,
    next_to_write: usize,
    write_offset: u64,
    cache_complete: bool,
    /// The segment being read.
    want: usize,
    received: u64,
    /// Whether every segment has to stay for `on_complete` to assemble the whole file.
    retain: bool,
    /// Segments before this one have been dropped.
    evicted: usize,
    error: Option<innertube::Error>,
}

impl Inner {
    /// The first missing segment from the reader on.
    fn next_missing(&self) -> Option<usize> {
        (self.want..self.parts.len()).find(|ix| self.parts[*ix].is_none())
    }

    /// The bytes the progressive cache has not seen yet, in file order.
    fn pending_progressive_writes(&mut self) -> Vec<(u64, Arc<Vec<u8>>)> {
        let mut writes = Vec::new();
        let Some(init) = &self.init else {
            return writes;
        };
        if !self.init_written {
            if !init.is_empty() {
                writes.push((0, init.clone()));
            }
            self.write_offset = init.len() as u64;
            self.init_written = true;
        }
        while let Some(Some(bytes)) = self.parts.get(self.next_to_write) {
            writes.push((self.write_offset, bytes.clone()));
            self.write_offset += bytes.len() as u64;
            self.next_to_write += 1;
        }
        if self.next_to_write == self.parts.len() {
            self.cache_complete = true;
        }
        writes
    }

    /// Drops the segments that the reader has already played, keeping a small window behind it.
    fn evict(&mut self, part: usize) {
        if self.retain {
            return;
        }
        let keep_from = part.saturating_sub(KEEP_BEHIND).min(self.parts.len());
        for index in self.evicted..keep_from {
            self.parts[index] = None;
        }
        self.evicted = self.evicted.max(keep_from);
    }
}

struct HlsBuffer {
    inner: Mutex<Inner>,
    arrived: Condvar,
    wanted: Notify,
    lazy: bool,
    started: AtomicBool,
}

/// A download in progress; dropping it stops the download.
pub struct HlsSource {
    segments: Segments,
    buffer: Arc<HlsBuffer>,
    _download: runtime::Io<()>,
}

impl HlsSource {
    /// `fetch` downloads one piece.
    pub fn start<F>(
        segments: Segments,
        on_complete: Option<OnComplete>,
        fetch: impl Fn(Piece) -> F + Send + Sync + 'static,
    ) -> Self
    where
        F: Future<Output = innertube::Result<Vec<u8>>> + Send + 'static,
    {
        Self::start_with_cache(segments, on_complete, None, fetch)
    }

    /// Like [`Self::start`], but writes the segments to a cache as they arrive.
    pub fn start_with_cache<F>(
        segments: Segments,
        on_complete: Option<OnComplete>,
        progressive: Option<Box<dyn CacheSink>>,
        fetch: impl Fn(Piece) -> F + Send + Sync + 'static,
    ) -> Self
    where
        F: Future<Output = innertube::Result<Vec<u8>>> + Send + 'static,
    {
        Self::run(segments, on_complete, progressive, fetch, false)
    }

    /// Like [`Self::start`], but the download only starts when the track is played.
    pub fn start_lazy<F>(
        segments: Segments,
        on_complete: Option<OnComplete>,
        fetch: impl Fn(Piece) -> F + Send + Sync + 'static,
    ) -> Self
    where
        F: Future<Output = innertube::Result<Vec<u8>>> + Send + 'static,
    {
        Self::start_lazy_with_cache(segments, on_complete, None, fetch)
    }

    /// Like [`Self::start_lazy`], but writes the segments to a cache as they arrive.
    pub fn start_lazy_with_cache<F>(
        segments: Segments,
        on_complete: Option<OnComplete>,
        progressive: Option<Box<dyn CacheSink>>,
        fetch: impl Fn(Piece) -> F + Send + Sync + 'static,
    ) -> Self
    where
        F: Future<Output = innertube::Result<Vec<u8>>> + Send + 'static,
    {
        Self::run(segments, on_complete, progressive, fetch, true)
    }

    fn run<F>(
        segments: Segments,
        on_complete: Option<OnComplete>,
        progressive: Option<Box<dyn CacheSink>>,
        fetch: impl Fn(Piece) -> F + Send + Sync + 'static,
        lazy: bool,
    ) -> Self
    where
        F: Future<Output = innertube::Result<Vec<u8>>> + Send + 'static,
    {
        let buffer = Arc::new(HlsBuffer {
            inner: Mutex::new(Inner {
                init: segments.init.is_none().then(Arc::default),
                parts: vec![None; segments.list.len()],
                init_written: false,
                next_to_write: 0,
                write_offset: 0,
                cache_complete: false,
                want: 0,
                received: 0,
                retain: on_complete.is_some() && progressive.is_none(),
                evicted: 0,
                error: None,
            }),
            arrived: Condvar::new(),
            wanted: Notify::new(),
            lazy,
            started: AtomicBool::new(!lazy),
        });
        let download = runtime::io(download(
            buffer.clone(),
            segments.clone(),
            on_complete,
            progressive,
            fetch,
        ));
        Self {
            segments,
            buffer,
            _download: download,
        }
    }

    /// A reader of the header and the segments from the first on; `cancel` unblocks it.
    pub fn cursor(&self, cancel: Arc<AtomicBool>) -> Cursor {
        self.buffer.started.store(true, Ordering::Release);
        self.buffer.wanted.notify_one();
        Cursor {
            buffer: self.buffer.clone(),
            cancel,
            part: None,
            next: 0,
            offset: 0,
        }
    }

    /// When every segment starts, in seconds.
    pub fn starts(&self) -> impl Iterator<Item = f64> + '_ {
        self.segments.list.iter().map(|segment| segment.start)
    }

    pub fn duration(&self) -> f64 {
        self.segments.duration()
    }

    pub fn bytes_received(&self) -> u64 {
        self.buffer.inner.lock().received
    }

    /// How much of the playing time is there without a gap from the reader on, 0..1.
    pub fn buffered_fraction(&self) -> f32 {
        let inner = self.buffer.inner.lock();
        let missing = (inner.want..inner.parts.len()).find(|ix| inner.parts[*ix].is_none());
        match missing.and_then(|ix| self.segments.list.get(ix)) {
            Some(segment) => (segment.start / self.duration().max(f64::EPSILON)) as f32,
            None => 1.0,
        }
    }

    /// Why the download gave up.
    pub fn error(&self) -> Option<innertube::Error> {
        self.buffer.inner.lock().error.clone()
    }
}

async fn download<F>(
    buffer: Arc<HlsBuffer>,
    segments: Segments,
    on_complete: Option<OnComplete>,
    progressive: Option<Box<dyn CacheSink>>,
    fetch: impl Fn(Piece) -> F + Send + Sync,
) where
    F: Future<Output = innertube::Result<Vec<u8>>> + Send,
{
    let mut progressive = ProgressiveGuard::new(progressive);
    let mut failures = 0;
    loop {
        if buffer.lazy && !buffer.started.load(Ordering::Acquire) {
            buffer.wanted.notified().await;
            continue;
        }
        let (header, missing, want) = {
            let inner = buffer.inner.lock();
            (inner.init.is_none(), inner.next_missing(), inner.want)
        };
        let piece = match (&segments.init, missing) {
            (Some(init), _) if header => init.clone(),
            (_, Some(ix)) if ix > want + READ_AHEAD => {
                buffer.wanted.notified().await;
                continue;
            }
            (_, Some(ix)) => segments.list[ix].piece.clone(),
            (_, None) => {
                if buffer.inner.lock().retain {
                    break;
                }
                // everything is here; a seek wakes us up again
                buffer.wanted.notified().await;
                continue;
            }
        };
        match fetch(piece).await {
            Ok(bytes) => {
                failures = 0;
                let (writes, complete) = {
                    let mut inner = buffer.inner.lock();
                    inner.received += bytes.len() as u64;
                    let bytes = Some(Arc::new(bytes));
                    match missing {
                        Some(ix) if !header => inner.parts[ix] = bytes,
                        _ => inner.init = bytes,
                    }
                    (
                        inner.pending_progressive_writes(),
                        inner.cache_complete,
                    )
                };
                for (offset, bytes) in writes {
                    progressive.write(offset, &bytes);
                }
                if complete {
                    progressive.finish(true);
                }
                buffer.arrived.notify_all();
            }
            Err(error) => {
                failures += 1;
                if failures > RETRIES {
                    log::warn!("audio download failed: {error}");
                    buffer.inner.lock().error = Some(error);
                    buffer.arrived.notify_all();
                    return;
                }
                tokio::time::sleep(Duration::from_millis(200 << failures)).await;
            }
        }
    }
    if let Some(on_complete) = on_complete {
        let bytes: Vec<u8> = {
            let mut inner = buffer.inner.lock();
            let total: usize = inner
                .init
                .iter()
                .chain(inner.parts.iter().flatten())
                .map(|part| part.len())
                .sum();
            let mut bytes = Vec::with_capacity(total);
            if let Some(init) = inner.init.take() {
                bytes.extend_from_slice(&init);
            }
            for part in std::mem::take(&mut inner.parts).into_iter().flatten() {
                bytes.extend_from_slice(&part);
            }
            bytes
        };
        tokio::task::spawn_blocking(move || on_complete(bytes));
    }
}

/// `Read` over an [`HlsSource`], blocking on missing segments. Its offsets are segment numbers:
/// seeking to `n` continues with the header and then segment `n`.
pub struct Cursor {
    buffer: Arc<HlsBuffer>,
    cancel: Arc<AtomicBool>,
    /// The segment being read, `None` for the header.
    part: Option<usize>,
    next: usize,
    offset: usize,
}

impl Read for Cursor {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let mut inner = self.buffer.inner.lock();
        loop {
            if self.cancel.load(Ordering::Relaxed) {
                return Err(io::Error::other("load cancelled"));
            }
            if self.part.is_some_and(|part| part >= inner.parts.len()) {
                return Ok(0);
            }
            let want = self.part.unwrap_or(self.next);
            if inner.want != want {
                inner.want = want;
                self.buffer.wanted.notify_one();
            }
            let bytes = match self.part {
                None => &inner.init,
                Some(part) => &inner.parts[part],
            };
            if let Some(bytes) = bytes {
                let left = &bytes[self.offset..];
                if left.is_empty() {
                    let part = self.next;
                    self.part = Some(part);
                    self.next += 1;
                    self.offset = 0;
                    inner.evict(part);
                    continue;
                }
                let count = out.len().min(left.len());
                out[..count].copy_from_slice(&left[..count]);
                self.offset += count;
                return Ok(count);
            }
            if let Some(error) = &inner.error {
                return Err(io::Error::other(error.to_string()));
            }
            self.buffer
                .arrived
                .wait_for(&mut inner, Duration::from_millis(50));
        }
    }
}

impl Seek for Cursor {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let SeekFrom::Start(segment) = to else {
            return Err(io::ErrorKind::Unsupported.into());
        };
        self.part = None;
        self.next = segment as usize;
        self.offset = 0;
        Ok(segment)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        player::audio::decode::{Decoder, Input},
        soundcloud::media::Segment,
    };

    const RATE: f64 = 44_100.0;

    /// Three segments of two seconds: 440, 880 and 1760 Hz.
    fn segments(kind: &str, extension: &str, init: bool) -> Segments {
        let piece = |name: String| Piece {
            url: name,
            range: None,
        };
        Segments {
            init: init.then(|| piece("init.mp4".into())),
            list: (0..3)
                .map(|ix| Segment {
                    piece: piece(format!("{kind}{ix}.{extension}")),
                    start: f64::from(ix) * 2.0,
                    duration: 2.0,
                })
                .collect(),
        }
    }

    async fn fixture(piece: Piece) -> innertube::Result<Vec<u8>> {
        let path = format!(
            "{}/tests/fixtures/hls/{}",
            env!("CARGO_MANIFEST_DIR"),
            piece.url
        );
        std::fs::read(path).map_err(|error| innertube::Error::Network(error.to_string()))
    }

    fn decoder(segments: Segments) -> Decoder {
        let source = HlsSource::start(segments, None, fixture);
        Decoder::open(Input::Hls(Arc::new(source)), Arc::default()).unwrap()
    }

    /// Upward zero crossings per second.
    fn pitch(samples: &[[f32; 2]]) -> f64 {
        let crossings = samples
            .windows(2)
            .filter(|pair| pair[0][0] <= 0.0 && pair[1][0] > 0.0)
            .count();
        crossings as f64 * RATE / samples.len() as f64
    }

    fn assert_pitch(samples: &[[f32; 2]], expected: f64) {
        let found = pitch(samples);
        assert!(
            (found - expected).abs() < expected * 0.03,
            "{found} instead of {expected}"
        );
    }

    fn read(decoder: &mut Decoder, frames: usize) -> Vec<[f32; 2]> {
        let mut out = Vec::new();
        while out.len() < frames && decoder.next(&mut out).unwrap() {}
        out
    }

    fn plays_and_seeks(segments: impl Fn() -> Segments) {
        let mut whole = decoder(segments());
        let samples = read(&mut whole, usize::MAX);
        let seconds = samples.len() as f64 / RATE;
        assert!((5.9..6.2).contains(&seconds), "{seconds} s");
        let at = |seconds: f64| (seconds * RATE) as usize;
        assert_pitch(&samples[at(0.5)..at(1.5)], 440.0);
        assert_pitch(&samples[at(2.5)..at(3.5)], 880.0);
        assert_pitch(&samples[at(4.5)..at(5.5)], 1760.0);

        let mut seeking = decoder(segments());
        read(&mut seeking, 1000);
        for (second, expected) in [(4.5, 1760.0), (0.5, 440.0), (2.5, 880.0)] {
            seeking.seek(second).unwrap();
            let samples = read(&mut seeking, at(1.0));
            assert_pitch(&samples[..at(1.0)], expected);
        }
    }

    #[test]
    fn aac_segments_play_and_seek() {
        plays_and_seeks(|| segments("aac", "m4s", true));
    }

    #[test]
    fn mp3_segments_play_and_seek() {
        plays_and_seeks(|| segments("mp3", "mp3", false));
    }

    /// The cache keeps the segments joined; each of them carries an index of itself only.
    #[test]
    fn a_saved_stream_keeps_its_length_and_seeks() {
        let segments = segments("aac", "m4s", true);
        let pieces = segments.list.into_iter().map(|segment| segment.piece);
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/hls");
        let bytes: Vec<u8> = segments
            .init
            .into_iter()
            .chain(pieces)
            .flat_map(|piece| std::fs::read(format!("{folder}/{}", piece.url)).unwrap())
            .collect();
        let path = std::env::temp_dir().join(format!("resonance-hls-{}.m4a", std::process::id()));
        std::fs::write(&path, bytes).unwrap();

        let mut decoder = Decoder::open(Input::File(path.clone()), Arc::default()).unwrap();
        assert!((5.9..6.3).contains(&decoder.duration), "{} s", decoder.duration);
        for (second, expected) in [(4.5, 1760.0), (0.5, 440.0), (2.5, 880.0)] {
            decoder.seek(second).unwrap();
            let samples = read(&mut decoder, RATE as usize);
            assert_pitch(&samples[..RATE as usize], expected);
        }
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn a_finished_download_is_one_file() {
        let (sender, receiver) = std::sync::mpsc::channel();
        let done: OnComplete = Box::new(move |bytes| {
            let _ = sender.send(bytes.len());
        });
        let source = HlsSource::start(segments("aac", "m4s", true), Some(done), fixture);
        let length = receiver.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_eq!(length as u64, source.bytes_received());
        assert_eq!(source.buffered_fraction(), 1.0);
    }

    struct CollectingSink {
        writes: Arc<Mutex<Vec<(u64, Vec<u8>)>>>,
        finished: Arc<Mutex<Option<bool>>>,
    }

    impl CacheSink for CollectingSink {
        fn write(&self, offset: u64, bytes: &[u8]) {
            self.writes.lock().push((offset, bytes.to_vec()));
        }

        fn finish(self: Box<Self>, ok: bool) {
            *self.finished.lock() = Some(ok);
        }
    }

    #[test]
    fn a_cached_stream_writes_through_and_releases_played_segments() {
        let writes = Arc::new(Mutex::new(Vec::new()));
        let finished = Arc::new(Mutex::new(None));
        let sink = CollectingSink {
            writes: writes.clone(),
            finished: finished.clone(),
        };
        let source = Arc::new(HlsSource::start_with_cache(
            segments("aac", "m4s", true),
            None,
            Some(Box::new(sink)),
            fixture,
        ));
        let mut decoder = Decoder::open(Input::Hls(source.clone()), Arc::default()).unwrap();
        let samples = read(&mut decoder, usize::MAX);
        assert!(samples.len() > 100_000);
        assert_eq!(*finished.lock(), Some(true));
        assert!(!source.buffer.inner.lock().retain);
        assert!(source.buffer.inner.lock().parts[0].is_none());

        let mut assembled = Vec::new();
        for (offset, bytes) in writes.lock().iter() {
            assert_eq!(*offset as usize, assembled.len());
            assembled.extend_from_slice(bytes);
        }
        let mut expected = std::fs::read(format!(
            "{}/tests/fixtures/hls/init.mp4",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap();
        for index in 0..3 {
            expected.extend_from_slice(
                &std::fs::read(format!(
                    "{}/tests/fixtures/hls/aac{index}.m4s",
                    env!("CARGO_MANIFEST_DIR")
                ))
                .unwrap(),
            );
        }
        assert_eq!(assembled, expected);
    }

    #[test]
    fn a_failed_download_ends_the_reading() {
        let failing = |_| async { Err(innertube::Error::NotFound) };
        let source = HlsSource::start(segments("aac", "m4s", true), None, failing);
        let mut cursor = source.cursor(Arc::default());
        assert!(cursor.read(&mut [0; 16]).is_err());
        assert_eq!(source.error(), Some(innertube::Error::NotFound));
    }

    /// Needs the network: `cargo test live_soundcloud -- --ignored --nocapture`.
    #[test]
    #[ignore = "talks to SoundCloud"]
    fn live_soundcloud_plays_and_seeks() {
        use crate::soundcloud::{self, media};
        futures::executor::block_on(async {
            let found = runtime::io(soundcloud::search("lofi"))
                .await
                .unwrap()
                .unwrap();
            let id = soundcloud::native_id(&found[0].id).unwrap();
            let stream = runtime::io(soundcloud::resolve_stream(id))
                .await
                .unwrap()
                .unwrap();
            let media::Body::Hls(segments) = stream.body.clone() else {
                panic!("expected HLS")
            };
            let (seconds, count) = (segments.duration(), segments.list.len());
            let saved = media::download(soundcloud::Stream {
                body: media::Body::Hls(segments.clone()),
                ..stream.clone()
            });
            let saved = runtime::io(saved).await.unwrap().unwrap();
            let path = std::env::temp_dir().join(format!("resonance-live-{}.m4a", std::process::id()));
            std::fs::write(&path, saved).unwrap();
            let mut file = Decoder::open(Input::File(path.clone()), Arc::default()).unwrap();
            println!("saved: {:.1} s of {seconds:.1} s", file.duration);
            assert!((file.duration - seconds).abs() < 1.0);
            file.seek(seconds * 0.7).unwrap();
            assert!(read(&mut file, 1000).len() >= 1000);
            std::fs::remove_file(path).unwrap();
            let source = HlsSource::start(segments, None, media::fetch);
            let mut decoder = Decoder::open(Input::Hls(Arc::new(source)), Arc::default()).unwrap();
            for at in [0.0, seconds * 0.7, seconds * 0.2] {
                decoder.seek(at).unwrap();
                let loudest = read(&mut decoder, 220_500)
                    .iter()
                    .fold(0.0_f32, |loudest, frame| loudest.max(frame[0].abs()));
                println!("{count} segments, {seconds:.0} s, at {at:.0} s: peak {loudest:.2}");
                assert!(loudest > 0.001);
            }
        });
    }
}
