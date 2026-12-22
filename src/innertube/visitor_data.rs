//! The anonymous session of this ip, read from `sw.js_data` and kept 5.5 h (`visitorData.ts`).

use std::{
    sync::LazyLock,
    time::{Duration, Instant},
};

use parking_lot::Mutex;
use regex::Regex;
use serde_json::{Value, json};

use super::{Error, Result, profiles::WEB_REMIX, send_v4};

const URL: &str = "https://www.youtube.com/sw.js_data";
const FALLBACK_URL: &str = "https://www.youtube.com/youtubei/v1/visitor_id?prettyPrint=false";
const FETCH_TIMEOUT: Duration = Duration::from_secs(8);
const FAILURE_COOLDOWN: Duration = Duration::from_secs(60);
// youtube ties visitor data to the ip; it stays good for about 6 hours
const LIFETIME: Duration = Duration::from_secs(5 * 3600 + 1800);

const RENEWAL_WINDOW: Duration = Duration::from_secs(6 * 3600);
const RENEWALS: usize = 2;

static PATTERN: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"Cg[s-v][A-Za-z0-9_-]{20,}(?:%3D|=){0,2}").ok());

struct State {
    cached: Option<(String, Instant)>,
    failed_at: Option<Instant>,
}

impl State {
    /// What can be answered without a fetch, `None` when one is due.
    fn ready(&self) -> Option<String> {
        if let Some((value, at)) = &self.cached
            && at.elapsed() < LIFETIME
        {
            return Some(value.clone());
        }
        self.failed_at
            .is_some_and(|at| at.elapsed() < FAILURE_COOLDOWN)
            .then(|| self.stale())
    }

    fn stale(&self) -> String {
        self.cached
            .as_ref()
            .map(|(value, _)| value.clone())
            .unwrap_or_default()
    }
}

static STATE: Mutex<State> = Mutex::new(State {
    cached: None,
    failed_at: None,
});
/// Held while fetching, so there is one fetch at a time.
static FETCH: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn structured(text: &str, pattern: &Regex) -> Option<String> {
    let body = if text.starts_with(")]}'") {
        &text[text.find('\n').map_or(0, |at| at + 1)..]
    } else {
        text
    };
    let parsed: Value = serde_json::from_str(body).ok()?;
    let value = parsed.pointer("/0/2/0/0/13")?.as_str()?;
    pattern.is_match(value).then(|| value.to_owned())
}

/// The visitor data in the text of `sw.js_data`, `None` when there is none.
pub fn parse(sw_js_data: &str) -> Option<String> {
    let pattern = PATTERN.as_ref()?;
    structured(sw_js_data, pattern).or_else(|| {
        pattern
            .find(sw_js_data)
            .map(|found| found.as_str().to_owned())
    })
}

async fn fetch() -> Result<String> {
    let page = send_v4(|http| http.get(URL).timeout(FETCH_TIMEOUT)).await?;
    let status = page.status();
    if status.is_success()
        && let Some(value) = parse(&page.text().await?)
    {
        return Ok(value);
    }
    log::warn!("no visitor data in sw.js_data (HTTP {status}), asking visitor_id");
    let body = json!({ "context": { "client": {
        "clientName": WEB_REMIX.name, "clientVersion": WEB_REMIX.version, "hl": "en", "gl": "US",
    } } });
    let answer = send_v4(|http| http.post(FALLBACK_URL).timeout(FETCH_TIMEOUT).json(&body)).await?;
    let status = answer.status();
    if !status.is_success() {
        return Err(Error::http("visitor_id", status.as_u16()));
    }
    let answer: Value = answer.json().await?;
    answer
        .pointer("/responseContext/visitorData")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| Error::Parse("no visitor data in visitor_id".into()))
}

/// The current visitor data, `""` when YouTube gives none (requests work without it).
pub async fn get() -> Result<String> {
    if let Some(value) = STATE.lock().ready() {
        return Ok(value);
    }
    let _fetching = FETCH.lock().await;
    if let Some(value) = STATE.lock().ready() {
        return Ok(value);
    }
    let fetched = fetch().await;
    let mut state = STATE.lock();
    match fetched {
        Ok(value) => {
            state.failed_at = None;
            state.cached = Some((value.clone(), Instant::now()));
            Ok(value)
        }
        Err(error) => {
            log::warn!("visitor data fetch failed: {error}");
            state.failed_at = Some(Instant::now());
            Ok(state.stale())
        }
    }
}

/// Forget the session after YouTube refused it; the next [`get`] fetches again.
pub fn reset() {
    let mut state = STATE.lock();
    state.cached = None;
    state.failed_at = None;
}

/// [`reset`] for a session whose streams were refused, twice in 6 hours at most: a network YouTube
/// distrusts gets no better from asking for one session after another.
pub fn renew() -> bool {
    static RENEWED: Mutex<Vec<Instant>> = Mutex::new(Vec::new());
    let allowed = take_renewal(&mut RENEWED.lock(), Instant::now());
    if allowed {
        reset();
    }
    allowed
}

fn take_renewal(renewed: &mut Vec<Instant>, now: Instant) -> bool {
    renewed.retain(|at| now.duration_since(*at) < RENEWAL_WINDOW);
    let allowed = renewed.len() < RENEWALS;
    if allowed {
        renewed.push(now);
    }
    allowed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn response(value: &str) -> String {
        let mut entry = vec![Value::Null; 13];
        entry.push(value.into());
        let body = serde_json::json!([["yt.sw.adr", null, [[entry]]]]);
        format!(")]}}'\n\n{body}")
    }

    #[test]
    fn reads_values_starting_with_cgs_and_cgt() {
        for value in [
            "Cgs4YllmYUlDV3JhRSihks_WBjIoCgJQTBIiEh4%3D%3D",
            "CgtyV01zZlV6Z3BUbyihks_WBjIoCgJQTBIiEh4%3D%3D",
        ] {
            assert_eq!(parse(&response(value)).as_deref(), Some(value));
        }
    }

    #[test]
    fn renews_twice_in_six_hours() {
        let (mut renewed, now) = (Vec::new(), Instant::now());
        assert!(take_renewal(&mut renewed, now) && take_renewal(&mut renewed, now));
        assert!(!take_renewal(&mut renewed, now + RENEWAL_WINDOW / 2));
        assert!(take_renewal(&mut renewed, now + RENEWAL_WINDOW));
    }

    #[test]
    fn falls_back_to_a_pattern_search() {
        assert_eq!(
            parse("garbage \"CgsAAAAAAAAAAAAAAAAAAAAAAAAA%3D%3D\" more").as_deref(),
            Some("CgsAAAAAAAAAAAAAAAAAAAAAAAAA%3D%3D")
        );
        assert_eq!(parse("no token here"), None);
    }
}
