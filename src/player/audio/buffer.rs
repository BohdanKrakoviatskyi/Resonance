//! A stream buffer that grows by 1 MiB range downloads and reads like a file.

use std::{
    collections::BTreeMap,
    io::{self, Read, Seek, SeekFrom},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use parking_lot::{Condvar, Mutex};
use tokio::sync::Notify;

use crate::{
    innertube::{self, audio::AudioStream},
    models::Track,
    player::hooks,
    runtime,
};

const CHUNK: u64 = 1024 * 1024;
/// How far past the reader the download may run.
const READ_AHEAD: u64 = 16 * CHUNK;
/// How much already played audio stays in memory, so short seeks back do not refetch it.
const KEEP_BEHIND: u64 = 2 * CHUNK;
const HEAD_BYTES: usize = 256 * 1024;
const RETRIES: u32 = 3;
/// How many other urls are tried for one piece.
const SWAPS: u32 = 2;
const TV_ACTIVATION_DELAYS_MS: [u64; 3] = [200, 300, 400];
const TV_ACTIVATION_WINDOW: Duration = Duration::from_secs(2);

/// Called once with the whole file when every byte has arrived.
pub type OnComplete = Box<dyn FnOnce(Vec<u8>) + Send>;

pub trait CacheSink: Send {
    fn write(&self, offset: u64, bytes: &[u8]);
    fn finish(self: Box<Self>, ok: bool);
}

pub fn set_progressive_cache(
    starter: impl Fn(&Track, u64, u32) -> Option<Box<dyn CacheSink>> + Send + Sync + 'static,
) {
    crate::player::hooks::set_progressive_cache(starter);
}

pub fn set_head_cache(
    reader: impl Fn(&str, u32) -> Option<(Vec<u8>, u64)> + Send + Sync + 'static,
    writer: impl Fn(&str, u32, &[u8], u64) + Send + Sync + 'static,
) {
    crate::player::hooks::set_head_cache(reader, writer);
}

#[derive(Default)]
struct Inner {
    /// Non-overlapping downloaded pieces by their start offset.
    pieces: BTreeMap<u64, Vec<u8>>,
    len: Option<u64>,
    want: u64,
    received: u64,
    /// Whether every piece has to stay for `on_complete` to assemble the whole file.
    retain: bool,
    /// End of the unbroken run of bytes handed to the progressive cache from offset 0.
    progressive_to: u64,
    error: Option<innertube::Error>,
}

impl Inner {
    /// The end of the unbroken run of bytes starting at `pos`.
    fn covered_to(&self, mut pos: u64) -> u64 {
        while let Some((start, piece)) = self.pieces.range(..=pos).next_back() {
            let end = start + piece.len() as u64;
            if end <= pos {
                break;
            }
            pos = end;
        }
        pos
    }

    /// The next range to fetch: at the reader first, then whatever is left before it.
    fn next_gap(&self) -> Option<(u64, u64)> {
        let start = self.covered_to(self.want);
        if self.len.is_some_and(|len| start >= len) {
            // the reader is at the end; a seek wakes the downloader again
            return None;
        }
        let next_piece = self.pieces.range(start + 1..).next().map(|(s, _)| *s);
        let end = [Some(start + CHUNK), next_piece, self.len]
            .into_iter()
            .flatten()
            .min()?;
        Some((start, end))
    }

    /// Drops what the reader has already played, keeping a small window behind it.
    fn evict(&mut self, pos: u64) {
        if self.retain {
            return;
        }
        let keep_from = pos.saturating_sub(KEEP_BEHIND);
        while let Some((&start, piece)) = self.pieces.first_key_value() {
            if start + piece.len() as u64 > keep_from {
                break;
            }
            self.pieces.pop_first();
        }
    }
}

/// The shared bytes of one stream.
pub struct StreamBuffer {
    inner: Mutex<Inner>,
    arrived: Condvar,
    wanted: Notify,
    lazy: bool,
    started: AtomicBool,
}

/// A download in progress; dropping it stops the download.
pub struct HttpSource {
    buffer: Arc<StreamBuffer>,
    _download: runtime::Io<()>,
}

impl HttpSource {
    pub fn start(url: String, content_length: u64, on_complete: Option<OnComplete>) -> Self {
        Self::start_with_cache(url, content_length, on_complete, None)
    }

    /// Like [`Self::start`], but writes the bytes to a cache as they arrive.
    pub fn start_with_cache(
        url: String,
        content_length: u64,
        on_complete: Option<OnComplete>,
        progressive: Option<Box<dyn CacheSink>>,
    ) -> Self {
        Self::run(url, content_length, None, on_complete, progressive, false)
    }

    /// Like [`Self::start`], but the download only starts when the track is played.
    pub fn start_lazy(url: String, content_length: u64, on_complete: Option<OnComplete>) -> Self {
        Self::start_lazy_with_cache(url, content_length, on_complete, None)
    }

    /// Like [`Self::start_lazy`], but writes the bytes to a cache as they arrive.
    pub fn start_lazy_with_cache(
        url: String,
        content_length: u64,
        on_complete: Option<OnComplete>,
        progressive: Option<Box<dyn CacheSink>>,
    ) -> Self {
        Self::run(url, content_length, None, on_complete, progressive, true)
    }

    /// A YouTube stream, which goes on with another url when this one is refused on the way.
    pub fn start_youtube(
        video_id: String,
        stream: AudioStream,
        on_complete: Option<OnComplete>,
    ) -> Self {
        Self::start_youtube_with_cache(video_id, stream, on_complete, None)
    }

    /// Like [`Self::start_youtube`], but the download only starts when the track is played.
    pub fn start_youtube_lazy(
        video_id: String,
        stream: AudioStream,
        on_complete: Option<OnComplete>,
        progressive: Option<Box<dyn CacheSink>>,
    ) -> Self {
        let (url, length) = (stream.url.clone(), stream.content_length);
        let spare = Spare {
            video_id,
            stream,
            issued_at: Instant::now(),
        };
        Self::run(url, length, Some(spare), on_complete, progressive, true)
    }

    pub fn start_youtube_with_cache(
        video_id: String,
        stream: AudioStream,
        on_complete: Option<OnComplete>,
        progressive: Option<Box<dyn CacheSink>>,
    ) -> Self {
        let (url, length) = (stream.url.clone(), stream.content_length);
        let spare = Spare {
            video_id,
            stream,
            issued_at: Instant::now(),
        };
        Self::run(url, length, Some(spare), on_complete, progressive, false)
    }

    fn run(
        url: String,
        content_length: u64,
        spare: Option<Spare>,
        on_complete: Option<OnComplete>,
        progressive: Option<Box<dyn CacheSink>>,
        lazy: bool,
    ) -> Self {
        let head = spare
            .as_ref()
            .and_then(|spare| hooks::head_bytes(&spare.video_id, spare.stream.itag));
        let mut inner = Inner {
            len: (content_length > 0).then_some(content_length),
            retain: on_complete.is_some() && progressive.is_none(),
            ..Inner::default()
        };
        if let Some((bytes, total)) = head
            && !bytes.is_empty()
            && total > 0
            && bytes.len() as u64 <= total
            && (content_length == 0 || total == content_length)
        {
            inner.received = bytes.len() as u64;
            inner.pieces.insert(0, bytes.clone());
            if inner.len.is_none() {
                inner.len = Some(total);
            }
            if let Some(sink) = &progressive {
                sink.write(0, &bytes);
            }
            inner.progressive_to = bytes.len() as u64;
        }
        let buffer = Arc::new(StreamBuffer {
            inner: Mutex::new(inner),
            arrived: Condvar::new(),
            wanted: Notify::new(),
            lazy,
            started: AtomicBool::new(false),
        });
        let download = runtime::io(download(
            buffer.clone(),
            url,
            spare,
            on_complete,
            progressive,
        ));
        Self {
            buffer,
            _download: download,
        }
    }

    /// A reader over the buffer; `cancel` unblocks it. The first reader starts a lazy download.
    pub fn cursor(&self, cancel: Arc<AtomicBool>) -> Cursor {
        self.buffer.started.store(true, Ordering::Release);
        self.buffer.wanted.notify_one();
        Cursor {
            buffer: self.buffer.clone(),
            cancel,
            pos: 0,
        }
    }

    pub fn bytes_received(&self) -> u64 {
        self.buffer.inner.lock().received
    }

    pub fn len(&self) -> Option<u64> {
        self.buffer.inner.lock().len
    }

    /// How much of the file is there without a gap from the reader on, 0..1.
    pub fn buffered_fraction(&self) -> f32 {
        let inner = self.buffer.inner.lock();
        match inner.len {
            Some(len) if len > 0 => {
                (inner.covered_to(inner.want.min(len)) as f64 / len as f64) as f32
            }
            _ => 0.0,
        }
    }

    /// Why the download gave up.
    pub fn error(&self) -> Option<innertube::Error> {
        self.buffer.inner.lock().error.clone()
    }
}

/// What it takes to find another url of the same bytes.
struct Spare {
    video_id: String,
    stream: AudioStream,
    issued_at: Instant,
}

impl Spare {
    /// The same file from another client. An error means the listener has to be told, or that the
    /// other client has a different file, which only a reload can play.
    async fn next_url(&mut self, refusal: innertube::Error) -> innertube::Result<String> {
        let next = innertube::audio::replace(&self.video_id, &self.stream).await?;
        if !same_file(&self.stream, &next) {
            return Err(refusal);
        }
        self.stream = next;
        self.issued_at = Instant::now();
        Ok(self.stream.url.clone())
    }
}

fn is_tv_stream(stream: &AudioStream) -> bool {
    stream.client == innertube::clients::TV_KEY || stream.client.eq_ignore_ascii_case("TVHTML5")
}

async fn retry_tv_activation(url: &str, start: u64, end: u64) -> innertube::Result<Vec<u8>> {
    let mut last = None;
    for delay in TV_ACTIVATION_DELAYS_MS {
        tokio::time::sleep(Duration::from_millis(delay)).await;
        match innertube::audio::download_range_once(url, start, end).await {
            Ok(bytes) => return Ok(bytes),
            Err(error) if innertube::audio::is_refusal(&error) => last = Some(error),
            Err(error) => return Err(error),
        }
    }
    Err(last.unwrap_or_else(|| innertube::Error::Network("TV stream not active".into())))
}

fn same_file(a: &AudioStream, b: &AudioStream) -> bool {
    a.itag == b.itag && a.content_length > 0 && a.content_length == b.content_length
}

pub(super) struct ProgressiveGuard(Option<Box<dyn CacheSink>>);

impl ProgressiveGuard {
    pub(super) fn new(sink: Option<Box<dyn CacheSink>>) -> Self {
        Self(sink)
    }

    pub(super) fn write(&self, offset: u64, bytes: &[u8]) {
        if let Some(sink) = &self.0 {
            sink.write(offset, bytes);
        }
    }

    pub(super) fn finish(&mut self, ok: bool) {
        if let Some(sink) = self.0.take() {
            sink.finish(ok);
        }
    }
}

impl Drop for ProgressiveGuard {
    fn drop(&mut self) {
        if let Some(sink) = self.0.take() {
            sink.finish(false);
        }
    }
}

async fn download(
    buffer: Arc<StreamBuffer>,
    mut url: String,
    mut spare: Option<Spare>,
    on_complete: Option<OnComplete>,
    progressive: Option<Box<dyn CacheSink>>,
) {
    let progressive = ProgressiveGuard(progressive);
    let head_key = spare
        .as_ref()
        .map(|spare| (spare.video_id.clone(), spare.stream.itag));
    let mut failures = 0;
    let mut swaps = 0;
    let mut progressive = progressive;
    loop {
        if buffer.lazy && !buffer.started.load(Ordering::Acquire) {
            buffer.wanted.notified().await;
            continue;
        }
        let (gap, want) = {
            let inner = buffer.inner.lock();
            (inner.next_gap(), inner.want)
        };
        let Some((start, end)) = gap else {
            if buffer.inner.lock().retain {
                break;
            }
            // the reader is at the end; a seek wakes us up again
            buffer.wanted.notified().await;
            continue;
        };
        if start > want + READ_AHEAD {
            buffer.wanted.notified().await;
            continue;
        }
        let mut result = innertube::audio::download_range(&url, start, end - 1).await;
        if let Err(error) = &result
            && innertube::audio::is_refusal(error)
            && let Some(spare) = &spare
            && is_tv_stream(&spare.stream)
            && spare.issued_at.elapsed() < TV_ACTIVATION_WINDOW
        {
            result = retry_tv_activation(&url, start, end - 1).await;
        }
        match result {
            Ok(bytes) => {
                (failures, swaps) = (0, 0);
                let (take, total, covered) = {
                    let mut inner = buffer.inner.lock();
                    let take = bytes.len().min((end - start) as usize);
                    if take == 0 {
                        inner.len = Some(start);
                    } else {
                        // without a known length a short answer marks the end
                        if inner.len.is_none() && (take as u64) + 1 < end - start {
                            inner.len = Some(start + take as u64);
                        }
                        inner.received += take as u64;
                        inner.pieces.insert(start, bytes[..take].to_vec());
                        let mut covered = inner.progressive_to;
                        if start <= covered {
                            covered = covered.max(start + take as u64);
                        }
                        inner.progressive_to = inner.covered_to(covered);
                    }
                    (take, inner.len.unwrap_or(0), inner.progressive_to)
                };
                if take > 0 {
                    progressive.write(start, &bytes[..take]);
                    if start == 0
                        && let Some((video_id, itag)) = &head_key
                    {
                        let cap = take.min(HEAD_BYTES);
                        hooks::store_head_bytes(video_id, *itag, &bytes[..cap], total);
                    }
                }
                if total > 0 && covered >= total {
                    progressive.finish(true);
                }
                buffer.arrived.notify_all();
            }
            Err(mut error) => {
                if innertube::audio::is_refusal(&error)
                    && swaps < SWAPS
                    && let Some(spare) = &mut spare
                {
                    swaps += 1;
                    match spare.next_url(error).await {
                        Ok(next) => {
                            url = next;
                            continue;
                        }
                        Err(reason) => error = reason,
                    }
                }
                failures += 1;
                if failures > RETRIES || !error.is_retryable() {
                    log::warn!("audio download failed: {error}");
                    buffer.inner.lock().error = Some(error);
                    buffer.arrived.notify_all();
                    return;
                }
                tokio::time::sleep(Duration::from_millis(400 << failures)).await;
            }
        }
    }
    if let Some(on_complete) = on_complete {
        let bytes: Vec<u8> = {
            let mut inner = buffer.inner.lock();
            let total: usize = inner.pieces.values().map(Vec::len).sum();
            let pieces = std::mem::take(&mut inner.pieces);
            let mut bytes = Vec::with_capacity(total);
            for piece in pieces.into_values() {
                bytes.extend_from_slice(&piece);
            }
            bytes
        };
        progressive.finish(true);
        tokio::task::spawn_blocking(move || on_complete(bytes));
    } else {
        progressive.finish(true);
    }
}

/// `Read + Seek` over a [`StreamBuffer`], blocking on missing bytes.
pub struct Cursor {
    buffer: Arc<StreamBuffer>,
    cancel: Arc<AtomicBool>,
    pos: u64,
}

impl Read for Cursor {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let mut inner = self.buffer.inner.lock();
        loop {
            if self.cancel.load(Ordering::Relaxed) {
                return Err(io::Error::other("load cancelled"));
            }
            if inner.len.is_some_and(|len| self.pos >= len) {
                return Ok(0);
            }
            if inner.want != self.pos {
                inner.want = self.pos;
                self.buffer.wanted.notify_one();
            }
            if let Some(count) = inner
                .pieces
                .range(..=self.pos)
                .next_back()
                .and_then(|(start, piece)| {
                    let offset = (self.pos - start) as usize;
                    (offset < piece.len()).then(|| {
                        let count = out.len().min(piece.len() - offset);
                        out[..count].copy_from_slice(&piece[offset..offset + count]);
                        count
                    })
                })
            {
                self.pos += count as u64;
                inner.evict(self.pos);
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
        let len = self.buffer.inner.lock().len;
        let pos = match to {
            SeekFrom::Start(pos) => Some(pos),
            SeekFrom::Current(delta) => self.pos.checked_add_signed(delta),
            SeekFrom::End(delta) => len.and_then(|len| len.checked_add_signed(delta)),
        };
        self.pos = pos.ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
        Ok(self.pos)
    }
}

#[cfg(test)]
mod tests {
    use std::{
        io::Write,
        net::TcpListener,
        time::{Instant, SystemTime},
    };

    use super::*;

    const LEN: usize = 3 * CHUNK as usize / 2;

    /// A server of `LEN` equal bytes that refuses everything from `limit` on.
    fn server(byte: u8, limit: u64) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut request = Vec::new();
                let mut part = [0; 1024];
                while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                    let count = stream.read(&mut part).unwrap();
                    request.extend_from_slice(&part[..count]);
                }
                let request = String::from_utf8(request).unwrap().to_lowercase();
                let range = request.split("range: bytes=").nth(1).unwrap();
                let (start, rest) = range.split_once('-').unwrap();
                let end = rest.split_once("\r\n").unwrap().0;
                let (start, end): (u64, u64) = (start.parse().unwrap(), end.parse().unwrap());
                let (status, body) = if start >= limit {
                    ("403 Forbidden", Vec::new())
                } else {
                    ("206 Partial Content", vec![byte; (end - start + 1) as usize])
                };
                let head = format!(
                    "HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream
                    .write_all(head.as_bytes())
                    .and_then(|()| stream.write_all(&body));
            }
        });
        url
    }

    fn stream(url: String, itag: u32) -> AudioStream {
        AudioStream {
            url,
            mime_type: "audio/mp4".into(),
            bitrate: 1,
            content_length: LEN as u64,
            itag,
            client: "TEST".into(),
            expires_at: Some(SystemTime::now() + Duration::from_secs(3600)),
        }
    }

    fn read_all(source: &HttpSource) -> io::Result<Vec<u8>> {
        let mut bytes = Vec::new();
        source.cursor(Arc::default()).read_to_end(&mut bytes)?;
        Ok(bytes)
    }

    #[test]
    fn a_stream_refused_on_the_way_goes_on_with_another_url() {
        let _guard = innertube::audio::TEST_LOCK.lock();
        innertube::audio::clear_state();
        let id = "swapstream0";
        innertube::audio::remember(id, stream(server(2, u64::MAX), 140));
        let source = HttpSource::start_youtube(id.into(), stream(server(1, CHUNK), 140), None);
        let bytes = read_all(&source).unwrap();
        assert_eq!(bytes.len(), LEN);
        assert_eq!((bytes[0], bytes[LEN - 1]), (1, 2));
        assert_eq!(source.error(), None);
        innertube::audio::clear_state();
    }

    #[test]
    fn another_file_is_not_spliced_in() {
        let _guard = innertube::audio::TEST_LOCK.lock();
        innertube::audio::clear_state();
        let id = "swapstream1";
        innertube::audio::remember(id, stream(server(2, u64::MAX), 139));
        let source = HttpSource::start_youtube(id.into(), stream(server(1, CHUNK), 140), None);
        let started = Instant::now();
        assert!(read_all(&source).is_err());
        assert!(source.error().is_some_and(|error| innertube::audio::is_refusal(&error)));
        assert!(started.elapsed() < Duration::from_secs(5));
        innertube::audio::clear_state();
    }

    fn flaky_server(byte: u8, refusals: usize) -> (String, Arc<Mutex<usize>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(0usize));
        let seen = requests.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                let mut request = Vec::new();
                let mut part = [0; 1024];
                while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                    let Ok(count) = stream.read(&mut part) else { break };
                    if count == 0 {
                        break;
                    }
                    request.extend_from_slice(&part[..count]);
                }
                let request = String::from_utf8_lossy(&request).to_lowercase();
                let range = request.split("range: bytes=").nth(1).unwrap_or("0-0");
                let (start, rest) = range.split_once('-').unwrap_or(("0", "0"));
                let end = rest.split_once("\r\n").map_or(rest, |(end, _)| end);
                let (start, end) = (
                    start.parse::<u64>().unwrap_or(0),
                    end.parse::<u64>().unwrap_or(0),
                );
                let mut count = seen.lock();
                *count += 1;
                let refuse = *count <= refusals;
                drop(count);
                let (status, body) = if refuse {
                    ("403 Forbidden", Vec::new())
                } else {
                    ("206 Partial Content", vec![byte; (end - start + 1) as usize])
                };
                let head = format!(
                    "HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream
                    .write_all(head.as_bytes())
                    .and_then(|()| stream.write_all(&body));
            }
        });
        (url, requests)
    }

    #[test]
    fn a_fresh_tv_url_refused_at_first_is_retried() {
        let _guard = innertube::audio::TEST_LOCK.lock();
        innertube::audio::clear_state();
        let (url, requests) = flaky_server(7, 2);
        let mut tv = stream(url, 140);
        tv.content_length = 100;
        tv.client = "TVHTML5_SAMSUNG".into();
        let source = HttpSource::start_youtube("test".into(), tv, None);
        let started = Instant::now();
        let bytes = read_all(&source).unwrap();
        let elapsed = started.elapsed();
        assert_eq!(bytes, vec![7; 100]);
        assert_eq!(*requests.lock(), 3);
        assert!(
            elapsed < Duration::from_millis(1500),
            "TV activation retry took {elapsed:?}"
        );
        innertube::audio::clear_state();
    }

    /// `(offset, bytes)` of every write.
    type Writes = Arc<Mutex<Vec<(u64, Vec<u8>)>>>;

    struct RecordingSink {
        writes: Writes,
        finished: Arc<Mutex<Option<bool>>>,
    }

    impl CacheSink for RecordingSink {
        fn write(&self, offset: u64, bytes: &[u8]) {
            self.writes.lock().push((offset, bytes.to_vec()));
        }

        fn finish(self: Box<Self>, ok: bool) {
            *self.finished.lock() = Some(ok);
        }
    }

    #[test]
    fn a_seeded_head_starts_the_download_after_it() {
        let _guard = innertube::audio::TEST_LOCK.lock();
        innertube::audio::clear_state();
        let head = vec![9u8; 100];
        set_head_cache(
            move |video_id, itag| {
                (video_id == "headtest" && itag == 140).then(|| (head.clone(), 200))
            },
            |_, _, _, _| {},
        );
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let seen_clone = seen.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                let mut request = Vec::new();
                let mut part = [0; 1024];
                while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                    let Ok(count) = stream.read(&mut part) else { break };
                    if count == 0 {
                        break;
                    }
                    request.extend_from_slice(&part[..count]);
                }
                let request = String::from_utf8_lossy(&request).to_lowercase();
                let range = request.split("range: bytes=").nth(1).unwrap_or("0-0");
                let (start, rest) = range.split_once('-').unwrap_or(("0", "0"));
                let end = rest.split_once("\r\n").map_or(rest, |(end, _)| end);
                let (start, end) = (
                    start.parse::<u64>().unwrap_or(0),
                    end.parse::<u64>().unwrap_or(0),
                );
                seen_clone.lock().push((start, end));
                let (status, body) = if start < 100 {
                    ("403 Forbidden", Vec::new())
                } else {
                    ("206 Partial Content", vec![3u8; (end - start + 1) as usize])
                };
                let head = format!(
                    "HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream
                    .write_all(head.as_bytes())
                    .and_then(|()| stream.write_all(&body));
            }
        });
        let mut stream = stream(url, 140);
        stream.content_length = 200;
        let source = HttpSource::start_youtube("headtest".into(), stream, None);
        let bytes = read_all(&source).unwrap();
        assert_eq!(bytes[..100], [9u8; 100]);
        assert_eq!(bytes[100..], [3u8; 100]);
        assert_eq!(*seen.lock(), vec![(100, 199)]);
        crate::player::hooks::clear_cache_hooks();
        innertube::audio::clear_state();
    }

    #[test]
    fn a_progressive_sink_receives_chunks_and_finishes() {
        let _guard = innertube::audio::TEST_LOCK.lock();
        innertube::audio::clear_state();
        let writes = Arc::new(Mutex::new(Vec::new()));
        let finished = Arc::new(Mutex::new(None));
        let writes_clone = writes.clone();
        let finished_clone = finished.clone();
        set_progressive_cache(move |_track, _length, _itag| {
            Some(Box::new(RecordingSink {
                writes: writes_clone.clone(),
                finished: finished_clone.clone(),
            }) as Box<dyn CacheSink>)
        });
        let (url, _) = flaky_server(5, 0);
        let mut stream = stream(url, 140);
        stream.content_length = 2500;
        let sink = crate::player::hooks::progressive_cache(
            &crate::models::Track::default(),
            2500,
            140,
        );
        let source = HttpSource::start_youtube_with_cache("test".into(), stream, None, sink);
        let bytes = read_all(&source).unwrap();
        assert_eq!(bytes, vec![5u8; 2500]);
        let total: usize = writes.lock().iter().map(|(_, bytes)| bytes.len()).sum();
        assert_eq!(total, 2500);
        assert_eq!(*finished.lock(), Some(true));
        crate::player::hooks::clear_cache_hooks();
        innertube::audio::clear_state();
    }

    #[test]
    fn played_pieces_are_released_and_can_be_fetched_again() {
        let _guard = innertube::audio::TEST_LOCK.lock();
        innertube::audio::clear_state();
        let len = 4 * CHUNK;
        let mut audio = stream(server(6, u64::MAX), 140);
        audio.content_length = len;
        let source = HttpSource::start_youtube("evicttest".into(), audio, None);
        let mut cursor = source.cursor(Arc::default());
        let mut first = Vec::new();
        cursor.read_to_end(&mut first).unwrap();
        assert_eq!(first, vec![6u8; len as usize]);
        let held: usize = source
            .buffer
            .inner
            .lock()
            .pieces
            .values()
            .map(Vec::len)
            .sum();
        assert!(
            held < len as usize,
            "played pieces stay in memory: {held} bytes"
        );
        cursor.seek(SeekFrom::Start(0)).unwrap();
        let mut again = vec![0u8; 128 * 1024];
        cursor.read_exact(&mut again).unwrap();
        assert!(again.iter().all(|byte| *byte == 6));
        innertube::audio::clear_state();
    }

    #[test]
    fn a_lazy_stream_waits_for_a_reader() {
        let _guard = innertube::audio::TEST_LOCK.lock();
        innertube::audio::clear_state();
        let mut audio = stream(server(7, u64::MAX), 140);
        audio.content_length = 2500;
        let source = HttpSource::start_youtube_lazy("lazytest".into(), audio, None, None);
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(source.bytes_received(), 0);
        let bytes = read_all(&source).unwrap();
        assert_eq!(bytes, vec![7u8; 2500]);
        innertube::audio::clear_state();
    }
}
