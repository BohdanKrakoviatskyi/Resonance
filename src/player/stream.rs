//! Resolving a track into playable bytes, and what "stats for nerds" shows about them.

use std::{path::PathBuf, sync::Arc};

use super::{
    audio::{buffer::HttpSource, decode::Input},
    hooks,
};
use crate::{innertube, models::Track};

/// Where the audio of the current track came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StreamSource {
    Youtube,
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
    pub fn from_stream(
        track: &Track,
        stream: innertube::audio::AudioStream,
        requested_at_ms: u64,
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
            itag: Some(stream.itag as u32),
            content_length: (content_length > 0).then_some(content_length),
            requested_at_ms,
            expires_at_ms,
        };
        let source = HttpSource::start_youtube(track.id.clone(), stream, hooks::cache_writer(track));
        Self {
            input: Input::Http(Arc::new(source)),
            meta,
        }
    }

    /// Why the download gave up.
    pub fn error(&self) -> Option<innertube::Error> {
        match &self.input {
            Input::Http(source) => source.error(),
            Input::File(_) => None,
        }
    }

    /// The url is about to stop working and there is still something to fetch.
    pub fn expired(&self) -> bool {
        let soon = self
            .meta
            .expires_at_ms
            .is_some_and(|at| now_ms() + 15_000 >= at);
        match &self.input {
            Input::Http(source) => {
                source.error().is_some() || (soon && source.buffered_fraction() < 1.0)
            }
            Input::File(_) => false,
        }
    }
}
