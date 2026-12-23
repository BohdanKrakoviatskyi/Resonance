//! Audio streams of a video and their download, resolved the way Resonance does it
//! (`src-tauri/src/yt/{proxy,resolver}.rs`).
//!
//! The clients of `clients.json` are asked in turn: two at once, the rest, then the TV and the
//! embedded player, whose urls need the player script, then YouTube Music with the listener's
//! cookies. A client YouTube refuses rests for ten minutes.

use std::{
    collections::HashMap,
    fs,
    future::Future,
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
    path::{Path, PathBuf},
    sync::{
        Arc, LazyLock, Once,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use futures::{StreamExt, TryStreamExt, stream::FuturesUnordered};
use parking_lot::Mutex;
use reqwest::header;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use url::Url;

use super::{
    Error, Result,
    clients::{self, Client, Gates, Registry, TV_KEY},
    cookies, http,
    json::{list, text},
    player_js::PlayerJsSolver,
    send_v4, visitor_data,
};
use crate::storage;

/// What [`download_range`] answers.
pub type Bytes = Vec<u8>;

const PLAYER_URL: &str = "https://www.youtube.com/youtubei/v1/player?prettyPrint=false";
const PLAYER_TIMEOUT: Duration = Duration::from_secs(12);
/// The key of the client whose cookies are the account's; the only one that is served what its
/// subscription is entitled to.
const MUSIC_KEY: &str = "WEB_REMIX";
/// How many clients are asked at the same time for every track; the others only when these fail.
const RACED: usize = 2;
const CHUNK_SIZE: u64 = 1024 * 1024;
const CONCURRENCY: usize = 4;
const CHUNK_ATTEMPTS: usize = 2;
const PROBE_TIMEOUT: Duration = Duration::from_secs(12);
const CHUNK_TIMEOUT: Duration = Duration::from_secs(30);
const WHOLE_TIMEOUT: Duration = Duration::from_secs(300);
/// A cached stream is dropped this long before its url expires.
const EXPIRY_MARGIN: Duration = Duration::from_secs(5 * 60);
const DISK_EXPIRY_MARGIN: Duration = Duration::from_secs(15 * 60);
const NO_EXPIRE_TTL: Duration = Duration::from_secs(45 * 60);
const MAX_CACHED_STREAMS: usize = 256;
const DISK_CACHE_FILE: &str = "yt_stream_url_cache.json";
const CLIENT_TIMEOUT: Duration = Duration::from_millis(850);
const TV_TIMEOUT: Duration = Duration::from_millis(1200);
const TV_COLD_TIMEOUT: Duration = Duration::from_millis(5000);
const EMBEDDED_TIMEOUT: Duration = Duration::from_millis(1200);
/// The player script has to solve the url of the account's stream.
const MUSIC_TIMEOUT: Duration = Duration::from_millis(2500);
const MUSIC_COLD_TIMEOUT: Duration = Duration::from_millis(5000);
const STALL_TIMEOUT: Duration = Duration::from_secs(4);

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
    /// The key of the client that answered, e.g. `VISIONOS`.
    pub client: String,
    /// `None` when the url carries no `expire`; such a stream is not cached.
    pub expires_at: Option<SystemTime>,
}

#[derive(Default)]
struct State {
    streams: HashMap<String, AudioStream>,
    loaded: bool,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Mutex::default);
static INFLIGHT: LazyLock<Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>> =
    LazyLock::new(Mutex::default);

#[cfg(test)]
pub(crate) static TEST_LOCK: Mutex<()> = Mutex::new(());

#[cfg(test)]
pub(crate) fn clear_state() {
    let mut state = STATE.lock();
    state.streams.clear();
    state.loaded = true;
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PersistedStream {
    video_id: String,
    url: String,
    mime_type: String,
    bitrate: u32,
    content_length: u64,
    itag: u32,
    client: String,
    #[serde(default)]
    expires_at_unix: Option<u64>,
    #[serde(default)]
    saved_at_unix: u64,
}

fn unix_secs(time: SystemTime) -> Option<u64> {
    time.duration_since(UNIX_EPOCH)
        .ok()
        .map(|duration| duration.as_secs())
}

fn from_unix(secs: u64) -> Option<SystemTime> {
    UNIX_EPOCH.checked_add(Duration::from_secs(secs))
}

fn disk_fresh(stream: &AudioStream, now: SystemTime) -> bool {
    stream
        .expires_at
        .is_some_and(|expires| now + DISK_EXPIRY_MARGIN < expires)
}

impl PersistedStream {
    fn from_stream(video_id: &str, stream: &AudioStream, saved_at_unix: u64) -> Self {
        Self {
            video_id: video_id.to_owned(),
            url: stream.url.clone(),
            mime_type: stream.mime_type.clone(),
            bitrate: stream.bitrate,
            content_length: stream.content_length,
            itag: stream.itag,
            client: stream.client.clone(),
            expires_at_unix: stream.expires_at.and_then(unix_secs),
            saved_at_unix,
        }
    }

    fn into_stream(self) -> AudioStream {
        AudioStream {
            url: self.url,
            mime_type: self.mime_type,
            bitrate: self.bitrate,
            content_length: self.content_length,
            itag: self.itag,
            client: self.client,
            expires_at: self.expires_at_unix.and_then(from_unix),
        }
    }
}

fn disk_cache_path() -> PathBuf {
    storage::data_dir().join(DISK_CACHE_FILE)
}

fn write_atomic(path: &Path, data: &[u8]) {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = path.with_extension(format!("json.{}.{seq}.tmp", std::process::id()));
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if fs::write(&tmp, data).is_ok() && fs::rename(&tmp, path).is_err() {
        let _ = fs::remove_file(&tmp);
    }
}

fn cap_streams(streams: &mut HashMap<String, AudioStream>) {
    while streams.len() > MAX_CACHED_STREAMS {
        let Some(oldest) = streams
            .iter()
            .min_by_key(|(_, stream)| stream.expires_at)
            .map(|(video_id, _)| video_id.clone())
        else {
            break;
        };
        streams.remove(&oldest);
    }
}

fn load_disk_cache(path: &Path) -> HashMap<String, AudioStream> {
    let mut streams = HashMap::new();
    let Ok(raw) = fs::read_to_string(path) else {
        return streams;
    };
    let Ok(entries) = serde_json::from_str::<Vec<PersistedStream>>(&raw) else {
        return streams;
    };
    let now = SystemTime::now();
    for entry in entries {
        if entry.client.contains("WEB_REMIX") {
            continue;
        }
        let Some(video_id) = to_video_id(&entry.video_id).map(str::to_owned) else {
            continue;
        };
        let saved_at_unix = entry.saved_at_unix;
        let mut stream = entry.into_stream();
        if stream.expires_at.is_none() {
            stream.expires_at = from_unix(saved_at_unix.saturating_add(NO_EXPIRE_TTL.as_secs()));
        }
        if disk_fresh(&stream, now) {
            streams.insert(video_id, stream);
        }
    }
    cap_streams(&mut streams);
    streams
}

fn save_disk_cache(path: &Path, streams: &HashMap<String, AudioStream>) {
    let now = SystemTime::now();
    let saved_at_unix = unix_secs(now).unwrap_or(0);
    let mut entries: Vec<PersistedStream> = streams
        .iter()
        .filter(|(_, stream)| !stream.client.contains("WEB_REMIX"))
        .filter(|(_, stream)| stream.expires_at.is_none() || disk_fresh(stream, now))
        .map(|(video_id, stream)| {
            let mut stream = stream.clone();
            if stream.expires_at.is_none() {
                stream.expires_at =
                    from_unix(saved_at_unix.saturating_add(NO_EXPIRE_TTL.as_secs()));
            }
            PersistedStream::from_stream(video_id, &stream, saved_at_unix)
        })
        .collect();
    entries.sort_by_key(|entry| entry.expires_at_unix);
    if entries.len() > MAX_CACHED_STREAMS {
        entries.drain(..entries.len() - MAX_CACHED_STREAMS);
    }
    let Ok(raw) = serde_json::to_vec(&entries) else {
        return;
    };
    write_atomic(path, &raw);
}

fn ensure_loaded(state: &mut State) {
    if state.loaded {
        return;
    }
    state.loaded = true;
    let loaded = load_disk_cache(&disk_cache_path());
    for (video_id, stream) in loaded {
        state.streams.entry(video_id).or_insert(stream);
    }
    cap_streams(&mut state.streams);
}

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
    /// The ciphered signature and the parameter its solution goes into.
    cipher: Option<(String, String)>,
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

fn query_param(url: &str, name: &str) -> Option<String> {
    let url = Url::parse(url).ok()?;
    let (_, value) = url.query_pairs().find(|(key, _)| key == name)?;
    (!value.is_empty()).then(|| value.into_owned())
}

/// The url of a format and, when it is ciphered, the signature and the name of its parameter.
fn location(raw: &Value) -> Option<(String, Option<(String, String)>)> {
    if let Some(url) = text(raw, "/url").filter(|url| !url.is_empty()) {
        return Some((url.to_owned(), None));
    }
    let cipher = text(raw, "/signatureCipher")?;
    let fields: HashMap<String, String> = url::form_urlencoded::parse(cipher.as_bytes())
        .into_owned()
        .collect();
    let parameter = fields.get("sp").map_or("sig", String::as_str).to_owned();
    Some((
        fields.get("url")?.clone(),
        Some((fields.get("s")?.clone(), parameter)),
    ))
}

fn formats(player: &Value) -> Vec<Format> {
    list(player, "/streamingData/adaptiveFormats")
        .iter()
        .filter_map(|raw| {
            let (url, cipher) = location(raw)?;
            let mime_type = text(raw, "/mimeType").filter(|mime| mime.starts_with("audio/"))?;
            let bitrate = number(raw.get("bitrate")).or_else(|| number(raw.get("averageBitrate")));
            let content_length = number(raw.get("contentLength"))
                .filter(|length| *length > 0)
                .or_else(|| query_param(&url, "clen")?.parse().ok());
            Some(Format {
                itag: u32::try_from(number(raw.get("itag"))?).ok()?,
                url,
                cipher,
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

/// The formats the player can decode: AAC in mp4, and Opus in WebM through its own decoder.
fn playable(format: &Format) -> bool {
    let mime = &format.mime_type;
    (mime.starts_with("audio/mp4") && mime.contains("mp4a"))
        || (mime.starts_with("audio/webm") && mime.contains("opus"))
}

/// The best stream of an answer: the default audio track, one that is not DRC, Opus before AAC
/// (YouTube Music puts more of the music into 251/774 than into AAC), then the highest bitrate.
/// An entitled account gets 774, everyone 251; ranking by itag would stop at 140.
fn select_format(formats: Vec<Format>) -> Option<Format> {
    formats.into_iter().filter(playable).max_by_key(|format| {
        // a url that plays as it is does not depend on the player script
        let plain = format.cipher.is_none() && query_param(&format.url, "n").is_none();
        let opus = format.mime_type.contains("opus");
        (
            format.default_track,
            !format.drc,
            opus,
            format.bitrate,
            plain,
        )
    })
}

fn playability_error(player: &Value) -> Option<String> {
    let status = text(player, "/playabilityStatus/status").unwrap_or("UNKNOWN");
    if status == "OK" {
        return None;
    }
    let reason = text(player, "/playabilityStatus/reason").filter(|reason| !reason.is_empty());
    Some(reason.map_or_else(|| format!("Playability status {status}"), str::to_owned))
}

/// YouTube distrusts the session. "Sign in to confirm your age" is about the video instead.
fn is_bot_wall(reason: &str) -> bool {
    let reason = reason.to_lowercase();
    (reason.contains("sign in to confirm") || reason.contains("please sign in"))
        && !reason.contains("your age")
        || reason.contains("not a bot")
}

/// No client will play this video.
fn is_permanent(reason: &str) -> bool {
    let reason = reason.to_lowercase();
    [
        "video unavailable",
        "video is not available",
        "private video",
        "has been removed",
        "not available in your country",
        "blocked it in your country",
        "copyright",
        "account associated with this video has been terminated",
    ]
    .iter()
    .any(|needle| reason.contains(needle))
}

fn expiry_of(url: &str) -> Option<SystemTime> {
    let seconds: u64 = query_param(url, "expire")?.parse().ok()?;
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

/// `url` with the solved parameters in place of the ciphered ones.
fn with_params(url: &str, solved: &[(&str, String)]) -> Result<String> {
    let mut parsed =
        Url::parse(url).map_err(|error| Error::Parse(format!("stream url: {error}")))?;
    let kept: Vec<(String, String)> = parsed
        .query_pairs()
        .filter(|(key, _)| solved.iter().all(|(name, _)| key != name))
        .map(|(key, value)| (key.into_owned(), value.into_owned()))
        .collect();
    parsed
        .query_pairs_mut()
        .clear()
        .extend_pairs(kept)
        .extend_pairs(solved);
    Ok(parsed.into())
}

type Solved = (Option<String>, Option<String>);

/// Where the answers come from; tests replace it.
trait Backend {
    fn player(&self, client: &Client, video_id: &str) -> impl Future<Output = Result<Value>> + Send;
    /// The plain values of a ciphered signature and of the `n` parameter.
    fn solve(
        &self,
        signature: Option<&str>,
        n: Option<&str>,
    ) -> impl Future<Output = Result<Solved>> + Send;
    /// Starts a new anonymous session; `false` when it was done too often lately.
    fn renew_session(&self) -> bool;
    /// The solved parameters of a url were refused: the player script may be out of date.
    fn drop_player(&self);
    /// Errors when `url` cannot be read at `offset`.
    fn probe(&self, url: &str, offset: u64) -> impl Future<Output = Result<()>> + Send;
}

struct YouTube;

static SOLVER: LazyLock<Arc<PlayerJsSolver>> = LazyLock::new(|| Arc::new(PlayerJsSolver::new()));

impl Backend for YouTube {
    async fn player(&self, client: &Client, video_id: &str) -> Result<Value> {
        let timestamp = if client.needs_player {
            let (_, timestamp) = SOLVER.ensure_ready(http()).await.map_err(Error::Parse)?;
            Some(timestamp)
        } else if client.send_cookie || client.is_embedded {
            SOLVER.current_sts()
        } else {
            None
        };
        let visitor = if client.send_visitor_data {
            visitor_data::get().await.unwrap_or_default()
        } else {
            String::new()
        };
        let account = if client.send_cookie {
            cookies::for_playback()
        } else {
            None
        };
        let mut body = json!({
            "videoId": video_id,
            "context": client.context(video_id, &visitor),
            "contentCheckOk": true,
            "racyCheckOk": true,
        });
        if let Some(timestamp) = timestamp {
            body["playbackContext"] = json!({ "contentPlaybackContext": {
                "html5Preference": "HTML5_PREF_WANTS",
                "signatureTimestamp": timestamp,
            } });
        }
        let origin = client.origin();
        let answer = send_v4(|http| {
            let mut request = http
                .post(PLAYER_URL)
                .timeout(PLAYER_TIMEOUT)
                .header(header::USER_AGENT, &client.user_agent)
                .header("x-youtube-client-name", &client.client_id)
                .header("x-youtube-client-version", &client.client_version)
                .header(header::ORIGIN, origin)
                .header(header::REFERER, format!("{origin}/"))
                .json(&body);
            if !visitor.is_empty() {
                request = request.header("x-goog-visitor-id", &visitor);
            }
            if let Some(account) = &account {
                request = request
                    .header(header::AUTHORIZATION, account.authorization(origin))
                    .header(header::COOKIE, &account.cookie)
                    .header("x-goog-authuser", &account.auth_user)
                    .header("x-origin", origin);
            }
            request
        });
        let answer = answer.await?;
        let status = answer.status();
        if !status.is_success() {
            return Err(Error::http("player", status.as_u16()));
        }
        Ok(answer.json().await?)
    }

    async fn solve(&self, signature: Option<&str>, n: Option<&str>) -> Result<Solved> {
        SOLVER
            .solve_sig_and_n(http(), signature, n)
            .await
            .map_err(Error::Parse)
    }

    fn renew_session(&self) -> bool {
        visitor_data::renew()
    }

    fn drop_player(&self) {
        SOLVER.invalidate_player();
    }

    async fn probe(&self, url: &str, offset: u64) -> Result<()> {
        let response = range_request(url, offset, offset)
            .timeout(PROBE_TIMEOUT)
            .send()
            .await?;
        let status = response.status();
        if !status.is_success() {
            return Err(stream_error(status));
        }
        Ok(())
    }
}

fn stream_error(status: reqwest::StatusCode) -> Error {
    Error::Http {
        endpoint: "videoplayback".into(),
        status: status.as_u16(),
    }
}

enum Failure {
    /// The track, the network or the answer is at fault.
    Other(Error),
    /// `player` turned the session away.
    Blocked(Error),
    /// googlevideo answered 403 to the url.
    Refused(Error),
}

impl Failure {
    fn of_player(error: Error) -> Self {
        match error {
            Error::Http {
                status: 403 | 429, ..
            } => Self::Blocked(error),
            _ => Self::Other(error),
        }
    }

    fn of_probe(error: Error) -> Self {
        if is_refusal(&error) {
            Self::Refused(error)
        } else {
            Self::Other(error)
        }
    }

    fn error(&self) -> &Error {
        let (Self::Other(error) | Self::Blocked(error) | Self::Refused(error)) = self;
        error
    }

    fn is_distrust(&self) -> bool {
        matches!(self, Self::Blocked(_) | Self::Refused(_))
    }
}

/// googlevideo will not serve this url, now or later.
pub fn is_refusal(error: &Error) -> bool {
    matches!(
        error,
        Error::Http {
            status: 401 | 403,
            ..
        }
    )
}

fn client_timeout(client: &Client, solver_ready: bool) -> Duration {
    if client.key == TV_KEY {
        if solver_ready {
            TV_TIMEOUT
        } else {
            TV_COLD_TIMEOUT
        }
    } else if client.key == MUSIC_KEY {
        if solver_ready {
            MUSIC_TIMEOUT
        } else {
            MUSIC_COLD_TIMEOUT
        }
    } else if client.is_embedded {
        EMBEDDED_TIMEOUT
    } else {
        CLIENT_TIMEOUT
    }
}

async fn resolve_client(
    backend: &impl Backend,
    client: &Client,
    video_id: &str,
) -> std::result::Result<(Format, bool), Failure> {
    let response = backend
        .player(client, video_id)
        .await
        .map_err(Failure::of_player)?;
    if let Some(reason) = playability_error(&response) {
        let blocked = is_bot_wall(&reason);
        let error = Error::Unplayable(reason);
        return Err(if blocked {
            Failure::Blocked(error)
        } else {
            Failure::Other(error)
        });
    }
    let Some(mut best) = select_format(formats(&response)) else {
        return Err(Failure::Other(Error::Unplayable(
            "no AAC audio format".into(),
        )));
    };
    let n = query_param(&best.url, "n");
    let solved = best.cipher.is_some() || n.is_some();
    if solved {
        let signature = best.cipher.as_ref().map(|(signature, _)| signature.as_str());
        let (signature, n) = backend
            .solve(signature, n.as_deref())
            .await
            .map_err(Failure::Other)?;
        let mut params = Vec::new();
        if let (Some((_, parameter)), Some(signature)) = (&best.cipher, signature) {
            params.push((parameter.as_str(), signature));
        }
        if let Some(n) = n {
            params.push(("n", n));
        }
        best.url = with_params(&best.url, &params).map_err(Failure::Other)?;
    }
    Ok((best, solved))
}

async fn ask(
    backend: &impl Backend,
    client: &Client,
    video_id: &str,
) -> std::result::Result<AudioStream, Failure> {
    let timeout = client_timeout(client, SOLVER.current_sts().is_some());
    let (best, solved) =
        match tokio::time::timeout(timeout, resolve_client(backend, client, video_id)).await {
            Ok(result) => result?,
            Err(_) => {
                return Err(Failure::Other(Error::Network(format!(
                    "{} timed out",
                    client.key
                ))));
            }
        };
    let url = best.url;
    // the last byte: some urls serve the first megabyte and refuse the rest
    let offset = best.content_length.saturating_sub(1);
    if let Err(error) = backend.probe(&url, offset).await {
        let failure = Failure::of_probe(error);
        if solved && matches!(failure, Failure::Refused(_)) {
            backend.drop_player();
        }
        return Err(failure);
    }
    Ok(AudioStream {
        expires_at: expiry_of(&url),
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
        client: client.key.clone(),
        url,
    })
}

/// Asks `clients` at the same time; the first stream wins, a refused client goes behind its gate.
async fn race(
    backend: &impl Backend,
    gates: &Gates,
    clients: &[Client],
    video_id: &str,
    failures: &mut Vec<(Client, Failure)>,
) -> Option<AudioStream> {
    let mut asked: FuturesUnordered<_> = clients
        .iter()
        .map(|client| async move { (client, ask(backend, client, video_id).await) })
        .collect();
    while let Some((client, answer)) = asked.next().await {
        match answer {
            Ok(stream) => return Some(stream),
            Err(failure) => {
                let error = failure.error();
                log::warn!("{} gave no audio for {video_id}: {error}", client.key);
                if failure.is_distrust() {
                    gates.close(&client.key);
                }
                failures.push((client.clone(), failure));
            }
        }
    }
    None
}

async fn resolve_using(
    backend: &impl Backend,
    registry: &Registry,
    gates: &Gates,
    signed_in: bool,
    video_id: &str,
) -> Result<AudioStream> {
    let ladder = &registry.stream_ladder;
    let open = |clients: &[Client]| -> Vec<Client> {
        clients
            .iter()
            .filter(|client| gates.is_open(&client.key))
            .cloned()
            .collect()
    };
    let mut failures = Vec::new();
    // The account is the only caller that is served the streams its subscription allows, so it is
    // asked first; the anonymous ladder still plays what it cannot.
    if signed_in {
        let music = Client {
            needs_player: true,
            ..registry.web_remix.clone()
        };
        if gates.is_open(&music.key)
            && let Some(stream) = race(
                backend,
                gates,
                std::slice::from_ref(&music),
                video_id,
                &mut failures,
            )
            .await
        {
            return Ok(stream);
        }
    }
    let mut rest = open(ladder);
    let resting = rest.len() < ladder.len();
    let first: Vec<_> = rest.drain(..rest.len().min(RACED)).collect();
    if let Some(stream) = race(backend, gates, &first, video_id, &mut failures).await {
        return Ok(stream);
    }
    if failures.iter().any(|(_, failure)| failure.is_distrust()) && backend.renew_session() {
        log::warn!("{video_id}: refused, asking again in a new session");
        gates.open_all();
        failures.clear();
        rest = ladder.clone();
    }
    if let Some(stream) = race(backend, gates, &rest, video_id, &mut failures).await {
        return Ok(stream);
    }

    let embedded = ladder
        .iter()
        .find(|client| client.is_embedded)
        .map(|client| Client {
            send_visitor_data: false,
            needs_player: true,
            ..client.clone()
        });
    let mut last = vec![Client::tv()];
    last.retain(|client| gates.is_open(&client.key));
    last.extend(embedded);
    for client in last {
        let client = std::slice::from_ref(&client);
        if let Some(stream) = race(backend, gates, client, video_id, &mut failures).await {
            return Ok(stream);
        }
    }
    // nothing is left to prefer, so the next attempt starts from the top again
    gates.open_all();
    Err(summarize(&failures, resting))
}

/// `resting`: some clients were not asked, because YouTube had refused them for an earlier track.
fn summarize(failures: &[(Client, Failure)], resting: bool) -> Error {
    if let Some((_, first)) = failures.first()
        && failures
            .iter()
            .all(|(_, failure)| matches!(failure.error(), Error::Network(_)))
    {
        return first.error().clone();
    }
    // the embedded player also says so about videos that only may not be embedded
    let gone = failures.iter().any(|(client, failure)| {
        !client.is_embedded
            && matches!(failure.error(), Error::Unplayable(reason) if is_permanent(reason))
    });
    let details = failures
        .iter()
        .map(|(client, failure)| format!("{}: {}", client.key, failure.error()))
        .collect::<Vec<_>>()
        .join("; ");
    if !gone && (resting || failures.iter().any(|(_, failure)| failure.is_distrust())) {
        Error::Refused(details)
    } else {
        Error::Unplayable(format!("No client gave audio ({details})."))
    }
}

static GATES: LazyLock<Gates> = LazyLock::new(Gates::default);

/// Gets ready what a later track may need, without holding up this one.
fn warm_up() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        tokio::spawn(async {
            clients::sync().await;
            if let Err(error) = SOLVER.ensure_ready(http()).await {
                log::warn!("player script: {error}");
            }
        });
    });
}

fn fresh(stream: &AudioStream, now: SystemTime) -> bool {
    stream
        .expires_at
        .is_some_and(|expires| now + EXPIRY_MARGIN < expires)
}

fn remember_resolved(video_id: &str, stream: AudioStream) {
    let snapshot = {
        let now = SystemTime::now();
        let mut state = STATE.lock();
        ensure_loaded(&mut state);
        state.streams.retain(|_, cached| fresh(cached, now));
        let mut cached = stream;
        if cached.expires_at.is_none() {
            cached.expires_at = Some(now + NO_EXPIRE_TTL);
        }
        if fresh(&cached, now) {
            state.streams.insert(video_id.to_owned(), cached);
        }
        cap_streams(&mut state.streams);
        state.streams.clone()
    };
    save_disk_cache(&disk_cache_path(), &snapshot);
}

fn inflight_lock(video_id: &str) -> Arc<tokio::sync::Mutex<()>> {
    let mut inflight = INFLIGHT.lock();
    inflight
        .entry(video_id.to_owned())
        .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
        .clone()
}

fn cleanup_inflight(video_id: &str, lock: &Arc<tokio::sync::Mutex<()>>) {
    let mut inflight = INFLIGHT.lock();
    if let Some(existing) = inflight.get(video_id)
        && Arc::ptr_eq(existing, lock)
        && Arc::strong_count(existing) == 2
    {
        inflight.remove(video_id);
    }
}

async fn resolve_shared(
    backend: &impl Backend,
    registry: &Registry,
    gates: &Gates,
    signed_in: bool,
    video_id: &str,
) -> Result<AudioStream> {
    if let Some(stream) = cached(video_id) {
        return Ok(stream);
    }
    let lock = inflight_lock(video_id);
    let guard = lock.lock().await;
    if let Some(stream) = cached(video_id) {
        drop(guard);
        cleanup_inflight(video_id, &lock);
        return Ok(stream);
    }
    let result = resolve_using(backend, registry, gates, signed_in, video_id).await;
    if let Ok(stream) = &result {
        remember_resolved(video_id, stream.clone());
    }
    drop(guard);
    cleanup_inflight(video_id, &lock);
    result
}

/// The stream of a video, from the cache while its url is good for 5 more minutes.
pub async fn resolve(video_id: impl AsRef<str>) -> Result<AudioStream> {
    let track_id = video_id.as_ref();
    let video_id = to_video_id(track_id)
        .ok_or_else(|| Error::Unplayable(format!("Track {track_id} is not a YouTube video.")))?;
    if let Some(stream) = cached(video_id) {
        return Ok(stream);
    }
    warm_up();
    let signed_in = cookies::for_playback().is_some();
    let registry = clients::registry();
    resolve_shared(&YouTube, &registry, &GATES, signed_in, video_id).await
}

/// Makes `stream` the current one of the video.
#[cfg(test)]
pub fn remember(video_id: &str, stream: AudioStream) {
    let mut state = STATE.lock();
    ensure_loaded(&mut state);
    state.streams.insert(video_id.to_owned(), stream);
    cap_streams(&mut state.streams);
}

fn cached(video_id: &str) -> Option<AudioStream> {
    let mut state = STATE.lock();
    ensure_loaded(&mut state);
    let now = SystemTime::now();
    let stream = state.streams.get(video_id).cloned()?;
    if fresh(&stream, now) {
        Some(stream)
    } else {
        state.streams.remove(video_id);
        None
    }
}

/// Drop the cached stream after its url stopped working.
pub fn forget(video_id: &str) {
    if let Some(video_id) = to_video_id(video_id) {
        let path = disk_cache_path();
        let snapshot = {
            let mut state = STATE.lock();
            ensure_loaded(&mut state);
            let removed = state.streams.remove(video_id).is_some();
            if !removed && !path.is_file() {
                return;
            }
            state.streams.clone()
        };
        save_disk_cache(&path, &snapshot);
    }
}

/// Another stream of the video after googlevideo refused `refused`; its client rests from now on.
pub async fn replace(video_id: &str, refused: &AudioStream) -> Result<AudioStream> {
    let known = to_video_id(video_id).and_then(cached);
    // somebody else has replaced it already
    if let Some(stream) = known.filter(|stream| stream.url != refused.url) {
        return Ok(stream);
    }
    forget(video_id);
    GATES.close(&refused.client);
    if refused.client == TV_KEY {
        SOLVER.invalidate_player();
    }
    resolve(video_id).await
}

/// googlevideo ties a url to the address and the client that asked for it.
fn stream_http(url: &str) -> &'static reqwest::Client {
    fn bound(address: IpAddr) -> reqwest::Client {
        reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(8))
            .local_address(address)
            .build()
            .unwrap_or_default()
    }
    static V4: LazyLock<reqwest::Client> = LazyLock::new(|| bound(Ipv4Addr::UNSPECIFIED.into()));
    static V6: LazyLock<reqwest::Client> = LazyLock::new(|| bound(Ipv6Addr::UNSPECIFIED.into()));
    match query_param(url, "ip").and_then(|ip| ip.parse().ok()) {
        Some(IpAddr::V4(_)) => &V4,
        Some(IpAddr::V6(_)) => &V6,
        None => http(),
    }
}

fn range_request(url: &str, start: u64, end: u64) -> reqwest::RequestBuilder {
    let mut request = stream_http(url)
        .get(url)
        .header(header::RANGE, format!("bytes={start}-{end}"))
        .header(header::ACCEPT_ENCODING, "identity");
    if is_google_video(url)
        && let Some(agent) = query_param(url, "c").and_then(|name| clients::user_agent_of(&name))
    {
        request = request.header(header::USER_AGENT, agent);
    }
    request
}

async fn fetch_range_with_stall(
    url: &str,
    start: u64,
    end: u64,
    stall: Duration,
) -> Result<Bytes> {
    let response = range_request(url, start, end)
        .timeout(CHUNK_TIMEOUT)
        .send()
        .await?;
    let status = response.status();
    if !status.is_success() {
        return Err(stream_error(status));
    }
    let expected = end - start + 1;
    let mut bytes = Vec::with_capacity(expected.min(4 * 1024 * 1024) as usize);
    let mut stream = response.bytes_stream();
    while let Some(chunk) = tokio::time::timeout(stall, stream.next())
        .await
        .map_err(|_| Error::Network(format!("chunk {start}-{end} stalled")))?
    {
        bytes.extend_from_slice(&chunk?);
    }
    if bytes.len() as u64 != expected {
        return Err(Error::Network(format!(
            "chunk {start}-{end} returned {} of {expected} bytes",
            bytes.len()
        )));
    }
    Ok(bytes)
}

async fn fetch_range(url: &str, start: u64, end: u64) -> Result<Bytes> {
    fetch_range_with_stall(url, start, end, STALL_TIMEOUT).await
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

pub(crate) async fn download_range_once(url: &str, start: u64, end: u64) -> Result<Bytes> {
    if end < start {
        return Err(Error::Parse(format!("bad range {start}-{end}")));
    }
    fetch_range(url, start, end).await
}

async fn download_whole(url: &str) -> Result<Bytes> {
    let response = http().get(url).timeout(WHOLE_TIMEOUT).send().await?;
    let status = response.status();
    if !status.is_success() {
        return Err(stream_error(status));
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
