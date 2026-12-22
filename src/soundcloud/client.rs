//! Requests to api-v2: as the signed-in account, else with the client id of the public web player.

use std::{sync::LazyLock, time::Duration};

use regex::Regex;
use reqwest::{Client, StatusCode};
use serde_json::Value;
use tokio::sync::Mutex;
use url::Url;

use super::session::{self, Credentials};
use crate::innertube::{Error, Result};

pub(super) const API: &str = "https://api-v2.soundcloud.com";
const HOME: &str = "https://soundcloud.com/";
const USER_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36";

const PAGE_LIMIT: usize = 4 << 20;
const SCRIPT_LIMIT: usize = 8 << 20;
const JSON_LIMIT: usize = 16 << 20;
/// The bundles at the end of the page usually hold the client id.
const SCRIPTS_READ: usize = 8;

static HTTP: LazyLock<Client> = LazyLock::new(|| {
    Client::builder()
        .user_agent(USER_AGENT)
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(30))
        .build()
        .unwrap_or_default()
});

/// Read from the web player once; kept until SoundCloud refuses it.
static CLIENT_ID: Mutex<Option<String>> = Mutex::const_new(None);

static HYDRATED_ID: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r#""hydratable"\s*:\s*"apiClient"\s*,\s*"data"\s*:\s*\{\s*"id"\s*:\s*"([a-zA-Z0-9]{24,64})""#).ok()
});
static SCRIPT_URL: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r#"https://a-v2\.sndcdn\.com/assets/[^"'\s]+\.js"#).ok());
static SCRIPT_ID: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r#"client_id\s*:\s*["']([a-zA-Z0-9]{24,64})["']"#).ok());

pub(super) fn http() -> &'static Client {
    &HTTP
}

/// A refusal in words of its own: the player explains `Http` errors as YouTube's.
pub(super) fn refused(status: StatusCode) -> Error {
    match status {
        StatusCode::NOT_FOUND => Error::NotFound,
        status => Error::Unplayable(format!("SoundCloud answered HTTP {}", status.as_u16())),
    }
}

/// The body, refused when longer than `limit`.
pub(crate) async fn read_limited(mut response: reqwest::Response, limit: usize) -> Result<Vec<u8>> {
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        if body.len() + chunk.len() > limit {
            return Err(Error::Parse("the answer is too long".into()));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

fn capture(pattern: &Option<Regex>, text: &str) -> Option<String> {
    Some(pattern.as_ref()?.captures(text)?[1].to_owned())
}

pub(super) fn id_in_page(html: &str) -> Option<String> {
    capture(&HYDRATED_ID, html)
}

pub(super) fn id_in_script(script: &str) -> Option<String> {
    capture(&SCRIPT_ID, script)
}

pub(super) fn script_urls(html: &str) -> Vec<&str> {
    let Some(pattern) = SCRIPT_URL.as_ref() else {
        return Vec::new();
    };
    pattern
        .find_iter(html)
        .map(|found| found.as_str())
        .collect()
}

async fn text(url: &str, limit: usize) -> Result<String> {
    let response = HTTP.get(url).send().await?;
    if !response.status().is_success() {
        return Err(refused(response.status()));
    }
    let body = read_limited(response, limit).await?;
    Ok(String::from_utf8_lossy(&body).into_owned())
}

async fn read_client_id() -> Result<String> {
    let html = text(HOME, PAGE_LIMIT).await?;
    if let Some(id) = id_in_page(&html) {
        return Ok(id);
    }
    for script in script_urls(&html).into_iter().rev().take(SCRIPTS_READ) {
        if let Some(id) = text(script, SCRIPT_LIMIT)
            .await
            .ok()
            .and_then(|script| id_in_script(&script))
        {
            return Ok(id);
        }
    }
    Err(Error::Parse("SoundCloud's page has no client id".into()))
}

/// The known client id, read anew when it is `stale`. Concurrent callers share one reading.
async fn client_id(stale: Option<&str>) -> Result<String> {
    let mut known = CLIENT_ID.lock().await;
    if let Some(id) = known.as_ref().filter(|id| Some(id.as_str()) != stale) {
        return Ok(id.clone());
    }
    let id = read_client_id().await?;
    *known = Some(id.clone());
    Ok(id)
}

/// Whether `url` belongs to api-v2, the only host that is sent the client id.
pub(super) fn is_api(url: &Url) -> bool {
    url.scheme() == "https" && url.host_str() == Some("api-v2.soundcloud.com")
}

pub(super) fn with_query(url: &Url, key: &str, value: &str) -> Url {
    let kept: Vec<(String, String)> = url
        .query_pairs()
        .filter(|(name, _)| name != key)
        .map(|(name, value)| (name.into_owned(), value.into_owned()))
        .collect();
    let mut url = url.clone();
    url.query_pairs_mut()
        .clear()
        .extend_pairs(kept)
        .append_pair(key, value);
    url
}

fn asked(url: Url) -> reqwest::RequestBuilder {
    HTTP.get(url)
        .header("Accept", "application/json")
        .header("Origin", "https://soundcloud.com")
        .header("Referer", HOME)
}

fn is_refusal(status: StatusCode) -> bool {
    matches!(status, StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN)
}

async fn signed(url: &Url, credentials: &Credentials) -> Result<reqwest::Response> {
    let url = with_query(url, "client_id", &credentials.client_id);
    let token = format!("OAuth {}", credentials.token);
    Ok(asked(url).header("Authorization", token).send().await?)
}

/// GET of an api-v2 path as the account behind `credentials`, whatever the answer is.
pub(super) async fn request(path: &str, credentials: &Credentials) -> Result<reqwest::Response> {
    signed(&address(path, &[])?, credentials).await
}

/// The JSON of an answer.
pub(super) async fn body(response: reqwest::Response) -> Result<Value> {
    Ok(serde_json::from_slice(
        &read_limited(response, JSON_LIMIT).await?,
    )?)
}

/// The answer the signed-in account gets; [`Error::SoundCloudSignInRequired`] without a session
/// or when it is refused and cannot be renewed.
async fn as_account(url: &Url) -> Result<Value> {
    let mut renewed = false;
    loop {
        let credentials = session::credentials().ok_or(Error::SoundCloudSignInRequired)?;
        let response = signed(url, &credentials).await?;
        let status = response.status();
        if !is_refusal(status) {
            return if status.is_success() {
                body(response).await
            } else {
                Err(refused(status))
            };
        }
        if session::is_accepted(&credentials).await {
            return Err(refused(status));
        }
        if renewed || !session::renew(&credentials.token).await {
            return Err(Error::SoundCloudSignInRequired);
        }
        renewed = true;
    }
}

/// The answer anyone gets; a refused client id is replaced once.
async fn as_anyone(url: &Url) -> Result<Value> {
    let mut id = client_id(None).await?;
    let mut renewed = false;
    loop {
        let response = asked(with_query(url, "client_id", &id)).send().await?;
        let status = response.status();
        if is_refusal(status) && !renewed {
            renewed = true;
            let fresh = client_id(Some(&id)).await?;
            if fresh != id {
                id = fresh;
                continue;
            }
        }
        if !status.is_success() {
            return Err(refused(status));
        }
        return body(response).await;
    }
}

/// GET of an api-v2 address, as the signed-in account when there is one. What the account is
/// refused is asked for without it, unless only an `account` can have the answer.
pub(super) async fn get_url(url: &Url, account: bool) -> Result<Value> {
    if !is_api(url) {
        return Err(Error::Parse("not an address of the SoundCloud API".into()));
    }
    if account || session::credentials().is_some() {
        match as_account(url).await {
            Err(Error::SoundCloudSignInRequired | Error::Unplayable(_)) if !account => {}
            answer => return answer,
        }
    }
    as_anyone(url).await
}

pub(super) fn address(path: &str, query: &[(&str, &str)]) -> Result<Url> {
    let address = format!("{API}{path}");
    let url = if query.is_empty() {
        Url::parse(&address)
    } else {
        Url::parse_with_params(&address, query)
    };
    url.map_err(|error| Error::Parse(error.to_string()))
}

pub(super) async fn get(path: &str, query: &[(&str, &str)]) -> Result<Value> {
    get_url(&address(path, query)?, false).await
}
