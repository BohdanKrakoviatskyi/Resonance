//! A stream buffer that grows by 1 MiB range downloads and reads like a file.

use std::{
    collections::BTreeMap,
    io::{self, Read, Seek, SeekFrom},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use parking_lot::{Condvar, Mutex};
use tokio::sync::Notify;

use crate::{
    innertube::{self, audio::AudioStream},
    runtime,
};

const CHUNK: u64 = 1024 * 1024;
/// How far past the reader the download may run.
const READ_AHEAD: u64 = 64 * CHUNK;
const RETRIES: u32 = 3;
/// How many other urls are tried for one piece.
const SWAPS: u32 = 2;

/// Called once with the whole file when every byte has arrived.
pub type OnComplete = Box<dyn FnOnce(Vec<u8>) + Send>;

#[derive(Default)]
struct Inner {
    /// Non-overlapping downloaded pieces by their start offset.
    pieces: BTreeMap<u64, Vec<u8>>,
    len: Option<u64>,
    want: u64,
    received: u64,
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
        let mut start = self.covered_to(self.want);
        if self.len.is_some_and(|len| start >= len) {
            start = self.covered_to(0);
        }
        if self.len.is_some_and(|len| start >= len) {
            return None;
        }
        let next_piece = self.pieces.range(start + 1..).next().map(|(s, _)| *s);
        let end = [Some(start + CHUNK), next_piece, self.len]
            .into_iter()
            .flatten()
            .min()?;
        Some((start, end))
    }
}

/// The shared bytes of one stream.
pub struct StreamBuffer {
    inner: Mutex<Inner>,
    arrived: Condvar,
    wanted: Notify,
}

/// A download in progress; dropping it stops the download.
pub struct HttpSource {
    buffer: Arc<StreamBuffer>,
    _download: runtime::Io<()>,
}

impl HttpSource {
    pub fn start(url: String, content_length: u64, on_complete: Option<OnComplete>) -> Self {
        Self::run(url, content_length, None, on_complete)
    }

    /// A YouTube stream, which goes on with another url when this one is refused on the way.
    pub fn start_youtube(
        video_id: String,
        stream: AudioStream,
        on_complete: Option<OnComplete>,
    ) -> Self {
        let (url, length) = (stream.url.clone(), stream.content_length);
        let spare = Spare { video_id, stream };
        Self::run(url, length, Some(spare), on_complete)
    }

    fn run(
        url: String,
        content_length: u64,
        spare: Option<Spare>,
        on_complete: Option<OnComplete>,
    ) -> Self {
        let buffer = Arc::new(StreamBuffer {
            inner: Mutex::new(Inner {
                len: (content_length > 0).then_some(content_length),
                ..Inner::default()
            }),
            arrived: Condvar::new(),
            wanted: Notify::new(),
        });
        let download = runtime::io(download(buffer.clone(), url, spare, on_complete));
        Self {
            buffer,
            _download: download,
        }
    }

    /// A reader over the buffer; `cancel` unblocks it.
    pub fn cursor(&self, cancel: Arc<AtomicBool>) -> Cursor {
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
        Ok(self.stream.url.clone())
    }
}

fn same_file(a: &AudioStream, b: &AudioStream) -> bool {
    a.itag == b.itag && a.content_length > 0 && a.content_length == b.content_length
}

async fn download(
    buffer: Arc<StreamBuffer>,
    mut url: String,
    mut spare: Option<Spare>,
    on_complete: Option<OnComplete>,
) {
    let mut failures = 0;
    let mut swaps = 0;
    loop {
        let (gap, want) = {
            let inner = buffer.inner.lock();
            (inner.next_gap(), inner.want)
        };
        let Some((start, end)) = gap else { break };
        if start > want + READ_AHEAD {
            buffer.wanted.notified().await;
            continue;
        }
        match innertube::audio::download_range(&url, start, end - 1).await {
            Ok(bytes) => {
                (failures, swaps) = (0, 0);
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
                }
                drop(inner);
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
            let inner = buffer.inner.lock();
            inner.pieces.values().flatten().copied().collect()
        };
        tokio::task::spawn_blocking(move || on_complete(bytes));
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
            if let Some((start, piece)) = inner.pieces.range(..=self.pos).next_back() {
                let offset = (self.pos - start) as usize;
                if offset < piece.len() {
                    let count = out.len().min(piece.len() - offset);
                    out[..count].copy_from_slice(&piece[offset..offset + count]);
                    self.pos += count as u64;
                    return Ok(count);
                }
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
        let id = "swapstream0";
        innertube::audio::remember(id, stream(server(2, u64::MAX), 140));
        let source = HttpSource::start_youtube(id.into(), stream(server(1, CHUNK), 140), None);
        let bytes = read_all(&source).unwrap();
        assert_eq!(bytes.len(), LEN);
        assert_eq!((bytes[0], bytes[LEN - 1]), (1, 2));
        assert_eq!(source.error(), None);
    }

    #[test]
    fn another_file_is_not_spliced_in() {
        let id = "swapstream1";
        innertube::audio::remember(id, stream(server(2, u64::MAX), 139));
        let source = HttpSource::start_youtube(id.into(), stream(server(1, CHUNK), 140), None);
        let started = Instant::now();
        assert!(read_all(&source).is_err());
        assert!(source.error().is_some_and(|error| innertube::audio::is_refusal(&error)));
        assert!(started.elapsed() < Duration::from_secs(5));
    }
}
