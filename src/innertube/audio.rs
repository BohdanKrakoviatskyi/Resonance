//! Direct AAC streams of a video and their download: the port of `src/shared/youtube/innertube`.
//!
//! `player` is asked as [`VISIONOS`], then [`ANDROID_VR`]; neither needs authorization, a JS
//! player or a PoToken, so the WEB_REMIX and TV playback paths of the original are left out.

use std::{
    collections::HashMap,
    future::Future,
    sync::LazyLock,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use futures::{StreamExt, TryStreamExt};
use parking_lot::Mutex;
use reqwest::header;
use serde_json::{Value, json};
use url::Url;

use super::{
    Error, RequestOptions, Result, http,
    json::{list, text},
    post_as,
    profiles::{ANDROID_VR, Profile, VISIONOS},
    visitor_data,
};

/// What [`download_range`] answers.
pub type Bytes = Vec<u8>;

/// Start of the message when googlevideo refused the stream of every profile.
pub const STREAMS_REFUSED_MESSAGE: &str = "YouTube refused every audio stream from this network";

const PROFILES: [&Profile; 2] = [&VISIONOS, &ANDROID_VR];
const CHUNK_SIZE: u64 = 1024 * 1024;
const CONCURRENCY: usize = 4;
const CHUNK_ATTEMPTS: usize = 2;
const PROBE_TIMEOUT: Duration = Duration::from_secs(12);
const CHUNK_TIMEOUT: Duration = Duration::from_secs(30);
const WHOLE_TIMEOUT: Duration = Duration::from_secs(300);
/// A cached stream is dropped this long before its url expires.
const EXPIRY_MARGIN: Duration = Duration::from_secs(5 * 60);

/// A playable audio url.
#[derive(Clone, Debug, PartialEq)]
pub struct AudioStream {
    pub url: String,
    /// Without parameters, e.g. `audio/mp4`.
    pub mime_type: String,
    pub bitrate: u32,
    /// 0 when YouTube does not say.
    pub content_length: u64,
    pub itag: u32,
    /// The profile that answered, e.g. `VISIONOS`.
    pub client: &'static str,
    /// `None` when the url carries no `expire`; such a stream is not cached.
    pub expires_at: Option<SystemTime>,
}

#[derive(Default)]
struct State {
    last_working: Option<&'static Profile>,
    streams: HashMap<String, AudioStream>,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Mutex::default);

/// The video id of a track id (`yt:` prefix allowed), `None` for anything else.
pub fn to_video_id(track_id: &str) -> Option<&str> {
    let id = track_id.strip_prefix("yt:").unwrap_or(track_id);
    let valid = id.len() == 11
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    valid.then_some(id)
}

#[derive(Debug, PartialEq)]
struct Format {
    itag: u32,
    url: String,
    mime_type: String,
    bitrate: u32,
    content_length: u64,
    default_track: bool,
    drc: bool,
}

fn number(value: Option<&Value>) -> Option<u64> {
    let value = value?;
    value.as_u64().or_else(|| value.as_str()?.parse().ok())
}

fn formats(player: &Value) -> Vec<Format> {
    list(player, "/streamingData/adaptiveFormats")
        .iter()
        .filter_map(|raw| {
            let url = text(raw, "/url").filter(|url| !url.is_empty())?;
            let mime_type = text(raw, "/mimeType").filter(|mime| mime.starts_with("audio/"))?;
            let bitrate = number(raw.get("bitrate")).or_else(|| number(raw.get("averageBitrate")));
            let content_length = number(raw.get("contentLength"))
                .filter(|length| *length > 0)
                .or_else(|| {
                    let url = Url::parse(url).ok()?;
                    url.query_pairs()
                        .find(|(key, _)| key == "clen")?
                        .1
                        .parse()
                        .ok()
                });
            Some(Format {
                itag: u32::try_from(number(raw.get("itag"))?).ok()?,
                url: url.to_owned(),
                mime_type: mime_type.to_owned(),
                bitrate: bitrate.and_then(|b| u32::try_from(b).ok()).unwrap_or(0),
                content_length: content_length.unwrap_or(0),
                default_track: raw.pointer("/audioTrack/audioIsDefault")
                    != Some(&Value::Bool(false)),
                drc: raw.get("isDrc") == Some(&Value::Bool(true)),
            })
        })
        .collect()
}

/// AAC only (there is no Opus decoder): 140, then 139, then any other AAC in mp4.
fn select_format(formats: Vec<Format>) -> Option<Format> {
    formats
        .into_iter()
        .filter(|format| {
            format.mime_type.starts_with("audio/mp4") && format.mime_type.contains("mp4a")
        })
        .max_by_key(|format| {
            let rank = match format.itag {
                140 => 2,
                139 => 1,
                _ => 0,
            };
            (format.default_track, rank, !format.drc, format.bitrate)
        })
}

fn requires_bot_check(player: &Value) -> bool {
    text(player, "/playabilityStatus/status") == Some("LOGIN_REQUIRED")
}

fn playability_error(player: &Value) -> Option<String> {
    let status = text(player, "/playabilityStatus/status")?;
    if status == "OK" {
        return None;
    }
    let reason = text(player, "/playabilityStatus/reason").filter(|reason| !reason.is_empty());
    Some(reason.map_or_else(|| format!("Playability status {status}"), str::to_owned))
}

fn expiry_of(url: &str) -> Option<SystemTime> {
    let url = Url::parse(url).ok()?;
    let seconds: u64 = url
        .query_pairs()
        .find(|(key, _)| key == "expire")?
        .1
        .parse()
        .ok()?;
    if seconds == 0 {
        return None;
    }
    UNIX_EPOCH.checked_add(Duration::from_secs(seconds))
}

fn is_google_video(url: &str) -> bool {
    Url::parse(url).is_ok_and(|url| {
        url.host_str()
            .is_some_and(|host| host.ends_with(".googlevideo.com"))
    })
}

/// `url` with its `range` query parameter set.
fn with_range(url: &str, start: u64, end: u64) -> Result<String> {
    let mut parsed =
        Url::parse(url).map_err(|error| Error::Parse(format!("stream url: {error}")))?;
    let kept: Vec<(String, String)> = parsed
        .query_pairs()
        .filter(|(key, _)| key != "range")
        .map(|(key, value)| (key.into_owned(), value.into_owned()))
        .collect();
    parsed
        .query_pairs_mut()
        .clear()
        .extend_pairs(kept)
        .append_pair("range", &format!("{start}-{end}"));
    Ok(parsed.into())
}

/// Where the answers come from; tests replace it.
trait Backend {
    fn player(
        &self,
        profile: &'static Profile,
        video_id: &str,
    ) -> impl Future<Output = Result<Value>> + Send;
    fn reset_session(&self);
    /// Errors when `url` cannot be read at `offset`.
    fn probe(&self, url: &str, offset: u64) -> impl Future<Output = Result<()>> + Send;
}

struct YouTube;

impl Backend for YouTube {
    async fn player(&self, profile: &'static Profile, video_id: &str) -> Result<Value> {
        let body = json!({ "videoId": video_id, "contentCheckOk": true, "racyCheckOk": true });
        post_as(profile, "player", body, RequestOptions::default()).await
    }

    fn reset_session(&self) {
        visitor_data::reset();
    }

    async fn probe(&self, url: &str, offset: u64) -> Result<()> {
        let response = http()
            .get(with_range(url, offset, offset)?)
            .timeout(PROBE_TIMEOUT)
            .send()
            .await?;
        let status = response.status();
        if !status.is_success() {
            return Err(Error::Http {
                endpoint: "videoplayback".into(),
                status: status.as_u16(),
            });
        }
        Ok(())
    }
}

enum Failure {
    /// `player` itself failed.
    Player(Error),
    /// googlevideo would not serve the url.
    Refused(Error),
}

async fn resolve_with(
    backend: &impl Backend,
    profile: &'static Profile,
    video_id: &str,
) -> std::result::Result<AudioStream, Failure> {
    let ask = || backend.player(profile, video_id);
    let mut response = ask().await.map_err(Failure::Player)?;
    if requires_bot_check(&response) {
        backend.reset_session();
        response = ask().await.map_err(Failure::Player)?;
    }
    if let Some(reason) = playability_error(&response) {
        return Err(Failure::Player(Error::Unplayable(reason)));
    }
    let Some(best) = select_format(formats(&response)) else {
        return Err(Failure::Player(Error::Unplayable(
            "no direct AAC audio format".into(),
        )));
    };
    // the last byte: some urls serve the first megabyte and refuse the rest
    let offset = best.content_length.saturating_sub(1);
    backend
        .probe(&best.url, offset)
        .await
        .map_err(Failure::Refused)?;
    Ok(AudioStream {
        expires_at: expiry_of(&best.url),
        mime_type: best
            .mime_type
            .split(';')
            .next()
            .unwrap_or_default()
            .trim()
            .to_owned(),
        bitrate: if best.bitrate > 0 {
            best.bitrate
        } else {
            128_000
        },
        content_length: best.content_length,
        itag: best.itag,
        client: profile.name,
        url: best.url,
    })
}

async fn resolve_using(
    backend: &impl Backend,
    preferred: Option<&'static Profile>,
    video_id: &str,
) -> Result<(AudioStream, &'static Profile)> {
    let mut order = PROFILES.to_vec();
    order.sort_by_key(|profile| preferred.is_none_or(|preferred| preferred.name != profile.name));
    let mut failures = Vec::new();
    for profile in order {
        match resolve_with(backend, profile, video_id).await {
            Ok(stream) => return Ok((stream, profile)),
            Err(failure) => {
                let (Failure::Player(error) | Failure::Refused(error)) = &failure;
                log::warn!("{} gave no audio for {video_id}: {error}", profile.name);
                failures.push((profile.name, failure));
            }
        }
    }
    Err(summarize(failures))
}

fn summarize(failures: Vec<(&str, Failure)>) -> Error {
    let offline = failures.iter().find_map(|(_, failure)| match failure {
        Failure::Player(error @ Error::Network(_)) => Some(error.clone()),
        _ => None,
    });
    if let Some(error) = offline
        && failures
            .iter()
            .all(|(_, f)| matches!(f, Failure::Player(Error::Network(_))))
    {
        return error;
    }
    let refused = failures
        .iter()
        .all(|(_, f)| matches!(f, Failure::Refused(_)));
    let details = failures
        .iter()
        .map(|(client, failure)| match failure {
            Failure::Player(error) | Failure::Refused(error) => format!("{client}: {error}"),
        })
        .collect::<Vec<_>>()
        .join("; ");
    Error::Unplayable(if refused {
        format!("{STREAMS_REFUSED_MESSAGE} ({details}).")
    } else {
        format!("Direct audio resolution failed ({details}).")
    })
}

fn fresh(stream: &AudioStream, now: SystemTime) -> bool {
    stream
        .expires_at
        .is_some_and(|expires| now + EXPIRY_MARGIN < expires)
}

/// The stream of a video, from the cache while its url is good for 5 more minutes.
pub async fn resolve(video_id: impl AsRef<str>) -> Result<AudioStream> {
    let track_id = video_id.as_ref();
    let video_id = to_video_id(track_id)
        .ok_or_else(|| Error::Unplayable(format!("Track {track_id} is not a YouTube video.")))?;
    let preferred = {
        let state = STATE.lock();
        if let Some(stream) = state
            .streams
            .get(video_id)
            .filter(|s| fresh(s, SystemTime::now()))
        {
            return Ok(stream.clone());
        }
        state.last_working
    };
    let (stream, profile) = resolve_using(&YouTube, preferred, video_id).await?;
    let now = SystemTime::now();
    let mut state = STATE.lock();
    state.last_working = Some(profile);
    state.streams.retain(|_, cached| fresh(cached, now));
    if fresh(&stream, now) {
        state.streams.insert(video_id.to_owned(), stream.clone());
    }
    Ok(stream)
}

/// Drop the cached stream after its url stopped working.
pub fn forget(video_id: &str) {
    if let Some(video_id) = to_video_id(video_id) {
        STATE.lock().streams.remove(video_id);
    }
}

async fn fetch_range(url: &str, start: u64, end: u64) -> Result<Bytes> {
    let request = if is_google_video(url) {
        http().get(with_range(url, start, end)?)
    } else {
        http()
            .get(url)
            .header(header::RANGE, format!("bytes={start}-{end}"))
    };
    let response = request.timeout(CHUNK_TIMEOUT).send().await?;
    let status = response.status();
    if !status.is_success() {
        return Err(Error::Http {
            endpoint: "videoplayback".into(),
            status: status.as_u16(),
        });
    }
    let bytes = response.bytes().await?;
    let expected = end - start + 1;
    if bytes.len() as u64 != expected {
        return Err(Error::Network(format!(
            "chunk {start}-{end} returned {} of {expected} bytes",
            bytes.len()
        )));
    }
    Ok(bytes.into())
}

/// Bytes `start..=end` of a stream; both ends must be inside the file. Tried twice.
pub async fn download_range(url: impl AsRef<str>, start: u64, end: u64) -> Result<Bytes> {
    let url = url.as_ref();
    if end < start {
        return Err(Error::Parse(format!("bad range {start}-{end}")));
    }
    let mut result = fetch_range(url, start, end).await;
    for _ in 1..CHUNK_ATTEMPTS {
        if result.is_ok() {
            break;
        }
        result = fetch_range(url, start, end).await;
    }
    result
}

async fn download_whole(url: &str) -> Result<Bytes> {
    let response = http().get(url).timeout(WHOLE_TIMEOUT).send().await?;
    let status = response.status();
    if !status.is_success() {
        return Err(Error::Http {
            endpoint: "videoplayback".into(),
            status: status.as_u16(),
        });
    }
    let total = response
        .headers()
        .get(header::CONTENT_RANGE)
        .and_then(|value| {
            value
                .to_str()
                .ok()?
                .rsplit('/')
                .next()?
                .parse::<usize>()
                .ok()
        });
    let bytes = response.bytes().await?;
    if bytes.is_empty() || total.is_some_and(|total| bytes.len() < total) {
        return Err(Error::Network(format!(
            "incomplete download: {} bytes",
            bytes.len()
        )));
    }
    Ok(bytes.into())
}

async fn download_chunks(
    url: &str,
    total: u64,
    chunk_size: u64,
    mut on_progress: impl FnMut(u64, u64) + Send,
) -> Result<Bytes> {
    let size = usize::try_from(total).map_err(|_| Error::Parse("stream is too large".into()))?;
    let mut output = vec![0; size];
    let chunks: Vec<(String, u64, u64)> = (0..total.div_ceil(chunk_size))
        .map(|index| {
            let start = index * chunk_size;
            (url.to_owned(), start, (start + chunk_size).min(total) - 1)
        })
        .collect();
    let mut stream = futures::stream::iter(chunks)
        .map(|(url, start, end)| async move {
            download_range(url, start, end)
                .await
                .map(|bytes| (start as usize, bytes))
        })
        .buffer_unordered(CONCURRENCY);
    let mut done = 0;
    while let Some((start, bytes)) = stream.try_next().await? {
        output[start..start + bytes.len()].copy_from_slice(&bytes);
        done += bytes.len() as u64;
        on_progress(done, total);
    }
    Ok(output)
}

/// The whole stream: googlevideo urls of known size in 1 MiB chunks, 4 at a time, anything else
/// in one request. `on_progress` gets (bytes so far, total).
pub async fn download_all(
    url: impl AsRef<str>,
    content_length: u64,
    mut on_progress: impl FnMut(u64, u64) + Send,
) -> Result<Bytes> {
    let url = url.as_ref();
    if content_length > 0 && is_google_video(url) {
        return download_chunks(url, content_length, CHUNK_SIZE, on_progress).await;
    }
    let bytes = download_whole(url).await?;
    on_progress(bytes.len() as u64, bytes.len() as u64);
    Ok(bytes)
}

#[cfg(test)]
mod tests;
