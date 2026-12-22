//! Signing in to YouTube as a TV does (OAuth device flow): the port of `src/shared/youtube/auth`.
//!
//! The session lives in `youtube_session.json` of the data directory, readable by its owner only.

use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{
        LazyLock,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use parking_lot::Mutex;
use rand::Rng;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{Error, Result, http, json::text, profiles::TV_ACCOUNT};
use crate::storage;

const TV_PAGE_URL: &str = "https://www.youtube.com/tv";
const DEVICE_CODE_URL: &str = "https://www.youtube.com/o/oauth2/device/code";
const TOKEN_URL: &str = "https://www.youtube.com/o/oauth2/token";
const REVOKE_URL: &str = "https://www.youtube.com/o/oauth2/revoke";
const TV_SCOPE: &str =
    "http://gdata.youtube.com https://www.googleapis.com/auth/youtube-paid-content";
const DEVICE_GRANT: &str = "http://oauth.net/grant_type/device/1.0";
const SLOW_DOWN_STEP: Duration = Duration::from_secs(5);
const REFRESH_MARGIN_MS: u64 = 60_000;
const TIMEOUT: Duration = Duration::from_secs(30);
const SESSION_FILE: &str = "youtube_session.json";
const PAGE_ID_KEY: &str = "liner_youtube_page_id";
const PREFERENCES_KEY: &str = "liner_youtube_preferences";

/// The message of [`Error::Unplayable`] when the device code ran out; ask for a new one.
pub const CODE_EXPIRED: &str = "expired_token";

/// What the user types at `verification_url` to approve the app.
#[derive(Clone, Debug, PartialEq)]
pub struct DeviceCode {
    pub user_code: String,
    pub verification_url: String,
    pub device_code: String,
    /// Seconds between polls.
    pub interval: u64,
    /// Seconds the code lives from `issued_at`.
    pub expires_in: u64,
    pub issued_at: Instant,
}

impl DeviceCode {
    /// The page with the code already filled in (for a button or QR code).
    pub fn activation_url(&self) -> String {
        let code: String =
            url::form_urlencoded::byte_serialize(self.user_code.as_bytes()).collect();
        format!("{}?user_code={code}", self.verification_url)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tokens {
    pub access_token: String,
    pub refresh_token: String,
    pub token_type: String,
    /// Unix time in milliseconds.
    pub expires_at: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
}

/// `youtubePreferences.ts`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Preferences {
    pub account_playback: bool,
    pub prompt_sign_in: bool,
    pub sync_library: bool,
    pub sign_out_with_liner: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            account_playback: true,
            prompt_sign_in: true,
            sync_library: true,
            sign_out_with_liner: false,
        }
    }
}

pub fn preferences() -> Preferences {
    storage::load(PREFERENCES_KEY).unwrap_or_default()
}

pub fn set_preferences(preferences: Preferences) {
    storage::save(PREFERENCES_KEY, &preferences);
}

static DECLINED: AtomicBool = AtomicBool::new(false);

/// The user closed the sign-in prompt: do not ask again this run.
pub fn decline_sign_in() {
    DECLINED.store(true, Ordering::Relaxed);
}

pub fn is_sign_in_declined() -> bool {
    DECLINED.load(Ordering::Relaxed)
}

/// Whether YouTube refused something until the user signs in.
pub fn is_bot_check_error(error: &Error) -> bool {
    if *error == Error::SignInRequired {
        return true;
    }
    let message = error.to_string().to_lowercase();
    [
        "confirm you\u{2019}re not a bot",
        "confirm you're not a bot",
        "login_required",
        "sign-in is required",
    ]
    .iter()
    .any(|pattern| message.contains(pattern))
}

#[derive(Default)]
struct Session {
    loaded: bool,
    tokens: Option<Tokens>,
    page_id: Option<String>,
    /// Bumped by sign-in and sign-out, so a refresh in flight cannot undo them.
    generation: u64,
}

impl Session {
    fn load(&mut self) -> &mut Self {
        if !self.loaded {
            self.loaded = true;
            self.tokens = read_tokens(&session_path());
            self.page_id = storage::load(PAGE_ID_KEY);
        }
        self
    }

    fn set_page_id(&mut self, page_id: Option<String>) {
        match &page_id {
            Some(page_id) => storage::save(PAGE_ID_KEY, page_id),
            None => storage::remove(PAGE_ID_KEY),
        }
        self.page_id = page_id;
    }

    fn set_tokens(&mut self, tokens: Option<Tokens>) {
        let path = session_path();
        let written = match &tokens {
            Some(tokens) => write_private(&path, tokens),
            None => match fs::remove_file(&path) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
                _ => Ok(()),
            },
        };
        if let Err(error) = written {
            log::error!("youtube session file: {error}");
        }
        self.tokens = tokens;
    }
}

static SESSION: LazyLock<Mutex<Session>> = LazyLock::new(Mutex::default);
static REFRESH: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn session_path() -> PathBuf {
    storage::data_dir().join(SESSION_FILE)
}

fn read_tokens(path: &Path) -> Option<Tokens> {
    let raw = fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw)
        .inspect_err(|error| log::warn!("stored youtube session is unreadable: {error}"))
        .ok()
}

/// Writes through a temporary file that only its owner can read (0600 on unix).
fn write_private(path: &Path, tokens: &Tokens) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let temporary = path.with_extension("tmp");
    match fs::remove_file(&temporary) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let raw = serde_json::to_vec(tokens)?;
    options.open(&temporary)?.write_all(&raw)?;
    fs::rename(&temporary, path)
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64)
}

pub fn tokens() -> Option<Tokens> {
    SESSION.lock().load().tokens.clone()
}

pub fn is_signed_in() -> bool {
    tokens().is_some()
}

/// The brand account to act as.
pub fn page_id() -> Option<String> {
    SESSION.lock().load().page_id.clone()
}

pub fn select_page_id(page_id: Option<String>) {
    let mut session = SESSION.lock();
    if session.load().page_id != page_id {
        session.set_page_id(page_id);
    }
}

#[derive(Clone, Debug, PartialEq)]
struct OauthClient {
    id: String,
    secret: String,
}

fn parse_base_script_url(page: &str) -> Option<String> {
    let pattern = Regex::new(r#"/s/_/kabuki/_/js/[^'"\\]+?m=base"#).ok()?;
    Some(format!(
        "https://www.youtube.com{}",
        pattern.find(page)?.as_str()
    ))
}

fn parse_oauth_client(script: &str) -> Option<OauthClient> {
    let pattern = Regex::new(r#"clientId:"([^"]+)",[^"]*?:"([^"]+)""#).ok()?;
    let found = pattern.captures(script)?;
    Some(OauthClient {
        id: found[1].to_owned(),
        secret: found[2].to_owned(),
    })
}

/// HTTP/1.1 only: the shared client resets the TV page's HTTP/2 stream with `PROTOCOL_ERROR`.
static TV_PAGES: LazyLock<reqwest::Client> = LazyLock::new(|| {
    reqwest::Client::builder()
        .http1_only()
        .build()
        .unwrap_or_default()
});

async fn fetch_tv_text(url: &str) -> Result<String> {
    let mut request = TV_PAGES.get(url).timeout(TIMEOUT);
    if let Some(agent) = TV_ACCOUNT.user_agent {
        request = request.header(reqwest::header::USER_AGENT, agent);
    }
    let response = request.send().await?;
    let status = response.status();
    if !status.is_success() {
        return Err(Error::http("tv", status.as_u16()));
    }
    Ok(response.text().await?)
}

/// The OAuth client of YouTube's own TV app, read from its script.
async fn oauth_client() -> Result<&'static OauthClient> {
    static CLIENT: tokio::sync::OnceCell<OauthClient> = tokio::sync::OnceCell::const_new();
    CLIENT
        .get_or_try_init(|| async {
            let script_url = parse_base_script_url(&fetch_tv_text(TV_PAGE_URL).await?)
                .ok_or_else(|| Error::Parse("YouTube TV base script was not found".into()))?;
            parse_oauth_client(&fetch_tv_text(&script_url).await?)
                .ok_or_else(|| Error::Parse("YouTube TV OAuth client was not found".into()))
        })
        .await
}

async fn post_json(url: &str, body: &Value) -> Result<(u16, Value)> {
    let response = http().post(url).timeout(TIMEOUT).json(body).send().await?;
    let status = response.status().as_u16();
    Ok((status, response.json().await.unwrap_or(Value::Null)))
}

fn parse_device_code(status: u16, body: &Value) -> Result<DeviceCode> {
    let field = |name: &str| {
        text(body, name)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
    };
    match (
        field("/device_code"),
        field("/user_code"),
        field("/verification_url"),
    ) {
        (Some(device_code), Some(user_code), Some(verification_url)) if status < 300 => {
            Ok(DeviceCode {
                user_code,
                verification_url,
                device_code,
                interval: body["interval"].as_u64().unwrap_or(5),
                expires_in: body["expires_in"].as_u64().unwrap_or(1800),
                issued_at: Instant::now(),
            })
        }
        _ => Err(Error::Parse(format!(
            "device code: {}",
            field("/error").unwrap_or_else(|| format!("HTTP {status}"))
        ))),
    }
}

/// Step one of signing in: the code to show the user.
pub async fn start() -> Result<DeviceCode> {
    let client = oauth_client().await?;
    let random: [u8; 16] = rand::rng().random();
    let device_id: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
    let (status, body) = post_json(
        DEVICE_CODE_URL,
        &json!({
            "client_id": client.id,
            "scope": TV_SCOPE,
            "device_id": device_id,
            "device_model": "ytlr::",
        }),
    )
    .await?;
    parse_device_code(status, &body)
}

/// A token answer: tokens, or the OAuth error code.
type TokenAnswer = std::result::Result<Tokens, String>;

fn parse_token_answer(status: u16, body: &Value, previous_refresh: Option<&str>) -> TokenAnswer {
    let field = |name: &str| text(body, name).filter(|value| !value.is_empty());
    if let Some(error) = field("/error") {
        return Err(error.to_owned());
    }
    let (Some(access_token), Some(refresh_token)) = (
        field("/access_token"),
        field("/refresh_token").or(previous_refresh),
    ) else {
        return Err("invalid_response".into());
    };
    if status >= 300 {
        return Err(format!("http_{status}"));
    }
    Ok(Tokens {
        access_token: access_token.to_owned(),
        refresh_token: refresh_token.to_owned(),
        token_type: field("/token_type").unwrap_or("Bearer").to_owned(),
        expires_at: now_ms() + body["expires_in"].as_u64().unwrap_or(3600) * 1000,
        scope: field("/scope").map(str::to_owned),
    })
}

/// Waits `interval` between requests until the user decides or `deadline` passes.
async fn poll_until<F>(
    deadline: Instant,
    mut interval: Duration,
    slow_down_step: Duration,
    mut request: impl FnMut() -> F,
) -> Result<Tokens>
where
    F: Future<Output = Result<TokenAnswer>>,
{
    while Instant::now() < deadline {
        tokio::time::sleep(interval).await;
        match request().await? {
            Ok(tokens) => return Ok(tokens),
            Err(code) => match code.as_str() {
                "authorization_pending" => {}
                "slow_down" => interval += slow_down_step,
                _ => return Err(Error::Unplayable(code)),
            },
        }
    }
    Err(Error::Unplayable(CODE_EXPIRED.into()))
}

/// Step two: waits for the user to approve `code`, then keeps the session. Drop to cancel.
/// Refusal is `Unplayable("access_denied")`, a timed-out code `Unplayable(CODE_EXPIRED)`.
pub async fn poll(code: &DeviceCode) -> Result<Tokens> {
    let client = oauth_client().await?;
    let body = json!({
        "client_id": client.id,
        "client_secret": client.secret,
        "code": code.device_code,
        "grant_type": DEVICE_GRANT,
    });
    let tokens = poll_until(
        code.issued_at + Duration::from_secs(code.expires_in),
        Duration::from_secs(code.interval.max(1)),
        SLOW_DOWN_STEP,
        || async {
            let (status, answer) = post_json(TOKEN_URL, &body).await?;
            Ok(parse_token_answer(status, &answer, None))
        },
    )
    .await?;
    let mut session = SESSION.lock();
    session.load().generation += 1;
    session.set_page_id(None);
    session.set_tokens(Some(tokens.clone()));
    Ok(tokens)
}

fn is_terminal(code: &str) -> bool {
    matches!(code, "invalid_grant" | "unauthorized_client")
}

fn near_expiry(tokens: &Tokens, now: u64) -> bool {
    tokens.expires_at <= now + REFRESH_MARGIN_MS
}

/// Stores the outcome of a refresh unless the user signed in or out meanwhile.
fn apply_refresh(session: &mut Session, generation: u64, answer: TokenAnswer) -> Result<Tokens> {
    if session.generation != generation {
        return session.tokens.clone().ok_or(Error::SignInRequired);
    }
    match answer {
        Ok(tokens) => {
            session.set_tokens(Some(tokens.clone()));
            Ok(tokens)
        }
        Err(code) if is_terminal(&code) => {
            session.generation += 1;
            session.set_page_id(None);
            session.set_tokens(None);
            Err(Error::SignInRequired)
        }
        Err(code) => Err(Error::Parse(format!("token refresh: {code}"))),
    }
}

async fn refresh_locked(force: bool) -> Result<Tokens> {
    let _one_at_a_time = REFRESH.lock().await;
    let (current, generation) = {
        let mut session = SESSION.lock();
        let session = session.load();
        (
            session.tokens.clone().ok_or(Error::SignInRequired)?,
            session.generation,
        )
    };
    if !force && !near_expiry(&current, now_ms()) {
        return Ok(current);
    }
    let client = oauth_client().await?;
    let (status, body) = post_json(
        TOKEN_URL,
        &json!({
            "client_id": client.id,
            "client_secret": client.secret,
            "refresh_token": current.refresh_token,
            "grant_type": "refresh_token",
        }),
    )
    .await?;
    let answer = parse_token_answer(status, &body, Some(&current.refresh_token));
    apply_refresh(SESSION.lock().load(), generation, answer)
}

/// Runs on a task of its own, so a cancelled caller cannot cut a shared refresh short.
async fn refresh_shared(force: bool) -> Result<Tokens> {
    tokio::spawn(refresh_locked(force))
        .await
        .map_err(|error| Error::Network(error.to_string()))?
}

/// Trades the refresh token for a new access token. A rejected one signs out.
pub async fn refresh() -> Result<Tokens> {
    refresh_shared(true).await
}

/// The bearer token for [`TV_ACCOUNT`], refreshed when it is about to expire.
pub async fn access_token() -> Result<String> {
    let current = tokens().ok_or(Error::SignInRequired)?;
    if !near_expiry(&current, now_ms()) {
        return Ok(current.access_token);
    }
    Ok(refresh_shared(false).await?.access_token)
}

/// Forgets the session at once, then asks Google to revoke it (best effort).
pub async fn sign_out() -> Result<()> {
    let previous = {
        let mut session = SESSION.lock();
        session.load().generation += 1;
        let previous = session.tokens.clone();
        session.set_page_id(None);
        session.set_tokens(None);
        previous
    };
    if let Some(tokens) = previous {
        let revoked = http()
            .post(REVOKE_URL)
            .query(&[("token", tokens.refresh_token.as_str())])
            .header(reqwest::header::CONTENT_LENGTH, 0)
            .timeout(TIMEOUT)
            .send()
            .await;
        if let Err(error) = revoked {
            log::warn!("youtube token revoke: {}", error.without_url());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
