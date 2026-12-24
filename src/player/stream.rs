//! Resolving a track into playable bytes, and what "stats for nerds" shows about them.

use std::{path::PathBuf, sync::Arc};

use super::{
    audio::{buffer::HttpSource, decode::Input, hls::HlsSource},
    hooks,
};
use crate::{
    innertube,
    models::Track,
    soundcloud::{self, media},
    sources::Audio,
};

/// SoundCloud's addresses do not say when they expire; a preloaded one is asked for again after
/// this long.
const SOUNDCLOUD_LIFETIME_MS: u64 = 10 * 60 * 1000;

/// Where the audio of the current track came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StreamSource {
    Youtube,
    SoundCloud,
    Cache,
    Local,
}

#[derive(Clone, Debug)]
pub(super) struct StreamMeta {
    pub track_id: String,
    pub source: StreamSource,
    pub client: Option<String>,
    pub mime_type: Option<String>,
    pub codec: Option<String>,
    pub bitrate: Option<u64>,
    pub itag: Option<u32>,
    pub content_length: Option<u64>,
    pub requested_at_ms: u64,
    pub expires_at_ms: Option<u64>,
}

/// An input ready for the engine.
#[derive(Clone)]
pub(super) struct Prepared {
    pub input: Input,
    pub meta: StreamMeta,
}

pub(super) fn now_ms() -> u64 {
    chrono::Utc::now().timestamp_millis().max(0) as u64
}

impl StreamMeta {
    fn file(track_id: &str, source: StreamSource, path: &std::path::Path) -> Self {
        let extension = path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_lowercase);
        Self {
            track_id: track_id.to_owned(),
            source,
            client: None,
            mime_type: None,
            codec: extension,
            bitrate: None,
            itag: None,
            content_length: std::fs::metadata(path).ok().map(|m| m.len()),
            requested_at_ms: now_ms(),
            expires_at_ms: None,
        }
    }
}

impl Prepared {
    fn file(track_id: &str, source: StreamSource, path: PathBuf) -> Self {
        let meta = StreamMeta::file(track_id, source, &path);
        Self {
            input: Input::File(path),
            meta,
        }
    }

    /// A file already on disk: a local track or a cached one.
    pub fn from_disk(track: &Track, bypass_cache: bool) -> Option<Self> {
        if track.is_local() {
            return hooks::local_file(&track.id)
                .map(|path| Self::file(&track.id, StreamSource::Local, path));
        }
        if bypass_cache {
            return None;
        }
        hooks::cached_file(&track.id).map(|path| Self::file(&track.id, StreamSource::Cache, path))
    }

    /// Starts downloading what `resolve` answered.
    pub fn from_stream(track: &Track, audio: impl Into<Audio>, requested_at_ms: u64) -> Self {
        Self::build(track, audio, requested_at_ms, false)
    }

    /// Like [`Self::from_stream`], but the bytes are only fetched once the track is played.
    pub fn preload_stream(track: &Track, audio: impl Into<Audio>, requested_at_ms: u64) -> Self {
        Self::build(track, audio, requested_at_ms, true)
    }

    fn build(track: &Track, audio: impl Into<Audio>, requested_at_ms: u64, lazy: bool) -> Self {
        match audio.into() {
            Audio::Youtube(stream) => Self::from_youtube(track, stream, requested_at_ms, lazy),
            Audio::SoundCloud(stream) => {
                Self::from_soundcloud(track, stream, requested_at_ms, lazy)
            }
        }
    }

    fn from_soundcloud(
        track: &Track,
        stream: soundcloud::Stream,
        requested_at_ms: u64,
        lazy: bool,
    ) -> Self {
        let soundcloud::Stream {
            body,
            mime_type,
            bitrate,
            preview,
        } = stream;
        let (body, content_length) = match body {
            media::Body::File { url, length } => {
                (media::Body::File { url, length }, Some(length))
            }
            media::Body::Hls(segments) => (media::Body::Hls(segments), None),
        };
        // a preview must not stand in for the track later
        let progressive = (!preview)
            .then(|| hooks::progressive_cache(track, content_length.unwrap_or(0), 0))
            .flatten();
        let writer = hooks::cache_writer(track).filter(|_| !preview && progressive.is_none());
        let input = match body {
            media::Body::File { url, length } => {
                let source = if lazy {
                    HttpSource::start_lazy_with_cache(url, length, writer, progressive)
                } else {
                    HttpSource::start_with_cache(url, length, writer, progressive)
                };
                Input::Http(Arc::new(source))
            }
            media::Body::Hls(segments) => {
                let source = if lazy {
                    HlsSource::start_lazy_with_cache(segments, writer, progressive, media::fetch)
                } else {
                    HlsSource::start_with_cache(segments, writer, progressive, media::fetch)
                };
                Input::Hls(Arc::new(source))
            }
        };
        let meta = StreamMeta {
            track_id: track.id.clone(),
            source: StreamSource::SoundCloud,
            client: None,
            codec: None,
            mime_type: Some(mime_type),
            bitrate: (bitrate > 0).then_some(bitrate),
            itag: None,
            content_length,
            requested_at_ms,
            expires_at_ms: Some(requested_at_ms + SOUNDCLOUD_LIFETIME_MS),
        };
        Self { input, meta }
    }

    fn from_youtube(
        track: &Track,
        stream: innertube::audio::AudioStream,
        requested_at_ms: u64,
        lazy: bool,
    ) -> Self {
        let expires_at_ms = url::Url::parse(&stream.url).ok().and_then(|parsed| {
            let (_, value) = parsed.query_pairs().find(|(key, _)| key == "expire")?;
            Some(value.parse::<u64>().ok()? * 1000)
        });
        let mime_type = stream.mime_type.to_string();
        let codec = mime_type
            .split_once("codecs=")
            .map(|(_, codec)| codec.trim_matches('"').to_owned());
        let content_length = stream.content_length;
        let meta = StreamMeta {
            track_id: track.id.clone(),
            source: StreamSource::Youtube,
            client: Some(stream.client.clone()),
            codec,
            mime_type: Some(mime_type),
            bitrate: Some(stream.bitrate as u64),
            itag: Some(stream.itag),
            content_length: (content_length > 0).then_some(content_length),
            requested_at_ms,
            expires_at_ms,
        };
        let progressive = hooks::progressive_cache(track, stream.content_length, stream.itag);
        let writer = if progressive.is_some() {
            None
        } else {
            hooks::cache_writer(track)
        };
        let source = if lazy {
            HttpSource::start_youtube_lazy(track.id.clone(), stream, writer, progressive)
        } else {
            HttpSource::start_youtube_with_cache(track.id.clone(), stream, writer, progressive)
        };
        Self {
            input: Input::Http(Arc::new(source)),
            meta,
        }
    }

    /// Why the download gave up.
    pub fn error(&self) -> Option<innertube::Error> {
        self.input.error()
    }

    /// The url is about to stop working and there is still something to fetch.
    pub fn expired(&self) -> bool {
        let soon = self
            .meta
            .expires_at_ms
            .is_some_and(|at| now_ms() + 15_000 >= at);
        self.input.error().is_some() || (soon && self.input.buffered_fraction() < 1.0)
    }
}

#[cfg(test)]
mod tests {
    use std::{
        io::{Read, Write},
        net::TcpListener,
        sync::{Arc, Mutex},
    };

    use super::*;
    use crate::{
        innertube::audio::{AudioStream, TEST_LOCK, clear_state},
        models::Track,
        player::{
            audio::buffer::{CacheSink, set_progressive_cache},
            hooks::clear_cache_hooks,
        },
    };

    struct RecordingSink {
        bytes: Arc<Mutex<usize>>,
        finished: Arc<Mutex<Option<bool>>>,
    }

    impl CacheSink for RecordingSink {
        fn write(&self, _offset: u64, bytes: &[u8]) {
            *self.bytes.lock().unwrap() += bytes.len();
        }

        fn finish(self: Box<Self>, ok: bool) {
            *self.finished.lock().unwrap() = Some(ok);
        }
    }

    fn server() -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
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
                let range = request.split("range: bytes=").nth(1).unwrap_or("0-99");
                let (start, rest) = range.split_once('-').unwrap_or(("0", "99"));
                let end = rest.split_once("\r\n").map_or(rest, |(end, _)| end);
                let (start, end) = (
                    start.parse::<u64>().unwrap_or(0),
                    end.parse::<u64>().unwrap_or(99),
                );
                let body = vec![4u8; (end - start + 1) as usize];
                let head = format!(
                    "HTTP/1.1 206 Partial Content\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream
                    .write_all(head.as_bytes())
                    .and_then(|()| stream.write_all(&body));
            }
        });
        url
    }

    #[test]
    fn a_youtube_stream_uses_the_progressive_cache() {
        let _guard = TEST_LOCK.lock();
        clear_state();
        let written = Arc::new(Mutex::new(0usize));
        let finished = Arc::new(Mutex::new(None));
        let written_clone = written.clone();
        let finished_clone = finished.clone();
        set_progressive_cache(move |_track, _length, _itag| {
            Some(Box::new(RecordingSink {
                bytes: written_clone.clone(),
                finished: finished_clone.clone(),
            }) as Box<dyn CacheSink>)
        });
        let track = Track {
            id: "streamtest0".into(),
            duration_ms: 1000,
            ..Default::default()
        };
        let stream = AudioStream {
            url: server(),
            mime_type: "audio/mp4".into(),
            bitrate: 128_000,
            content_length: 100,
            itag: 140,
            client: "VISIONOS".into(),
            expires_at: None,
        };
        let prepared = Prepared::from_stream(&track, stream, 0);
        let Input::Http(source) = &prepared.input else {
            panic!("expected an http source");
        };
        let mut bytes = Vec::new();
        source.cursor(Arc::default()).read_to_end(&mut bytes).unwrap();
        assert_eq!(bytes, vec![4u8; 100]);
        assert_eq!(*written.lock().unwrap(), 100);
        assert_eq!(*finished.lock().unwrap(), Some(true));
        clear_cache_hooks();
        clear_state();
    }

    #[test]
    fn a_soundcloud_stream_uses_the_progressive_cache() {
        let written = Arc::new(Mutex::new(0usize));
        let finished = Arc::new(Mutex::new(None));
        let written_clone = written.clone();
        let finished_clone = finished.clone();
        set_progressive_cache(move |_track, _length, _itag| {
            Some(Box::new(RecordingSink {
                bytes: written_clone.clone(),
                finished: finished_clone.clone(),
            }) as Box<dyn CacheSink>)
        });
        let track = Track {
            id: "soundcloud-progressive".into(),
            duration_ms: 1000,
            ..Default::default()
        };
        let stream = crate::soundcloud::Stream {
            body: crate::soundcloud::media::Body::File {
                url: server(),
                length: 100,
            },
            mime_type: "audio/mpeg".into(),
            bitrate: 128_000,
            preview: false,
        };
        let prepared = Prepared::from_stream(&track, stream, 0);
        let Input::Http(source) = &prepared.input else {
            panic!("expected an http source");
        };
        let mut bytes = Vec::new();
        source.cursor(Arc::default()).read_to_end(&mut bytes).unwrap();
        assert_eq!(bytes, vec![4u8; 100]);
        assert_eq!(*written.lock().unwrap(), 100);
        assert_eq!(*finished.lock().unwrap(), Some(true));
        clear_cache_hooks();
    }
}
