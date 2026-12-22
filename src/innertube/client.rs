//! The transport: one POST to `<origin>/youtubei/v1/<endpoint>` as a given profile (`client.ts`).

use std::{
    net::{IpAddr, Ipv4Addr},
    sync::LazyLock,
    time::Duration,
};

use reqwest::{Client, RequestBuilder, Response, StatusCode, header};
use serde_json::{Map, Value, json};

use super::{
    Error, Result, auth,
    json::list,
    profiles::{Profile, WEB_REMIX},
    visitor_data, web_session,
};

const TIMEOUT: Duration = Duration::from_secs(12);

/// The browser requests with cookies come from; the profile itself names none.
const BROWSER: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36";

static HTTP: LazyLock<Client> = LazyLock::new(|| {
    Client::builder()
        .connect_timeout(Duration::from_secs(8))
        .build()
        .unwrap_or_default()
});

static HTTP_V4: LazyLock<Client> = LazyLock::new(|| {
    Client::builder()
        .connect_timeout(Duration::from_secs(8))
        .local_address(IpAddr::V4(Ipv4Addr::UNSPECIFIED))
        .build()
        .unwrap_or_default()
});

/// Sends over IPv4, or over whatever there is on a network without it. YouTube ties a session and
/// its audio urls to the address that asked, so all of them must leave from the same one.
pub async fn send_v4(build: impl Fn(&Client) -> RequestBuilder) -> reqwest::Result<Response> {
    match build(&HTTP_V4).send().await {
        Err(error) if error.is_connect() => build(http()).send().await,
        answer => answer,
    }
}

/// The shared http client (connection pool) of everything that talks to YouTube.
pub fn http() -> &'static Client {
    &HTTP
}

#[derive(Clone, Copy, Default)]
pub struct RequestOptions<'a> {
    /// Appended to the url, e.g. `&continuation=…`.
    pub query: &'a str,
}

fn client_context(profile: &Profile, visitor: &str) -> Value {
    let mut client = Map::new();
    let mut put = |key: &str, value: Value| {
        client.insert(key.to_owned(), value);
    };
    put("clientName", profile.name.into());
    put("clientVersion", profile.version.into());
    // the mappers read English texts ("1.6B plays"), so the language is fixed
    put("hl", "en".into());
    put("gl", "US".into());
    if !visitor.is_empty() {
        put("visitorData", visitor.into());
    }
    if let Some(agent) = profile.user_agent {
        put("userAgent", agent.into());
    }
    for (key, value) in profile.context {
        put(key, (*value).into());
    }
    if let Some(sdk) = profile.android_sdk {
        put("androidSdkVersion", sdk.into());
    }
    client.into()
}

async fn send(
    profile: &Profile,
    endpoint: &str,
    body: &Map<String, Value>,
    options: RequestOptions<'_>,
    bearer: Option<&str>,
) -> Result<Response> {
    let visitor = visitor_data::get().await.unwrap_or_default();
    let mut payload = body.clone();
    let mut user = json!({ "lockedSafetyMode": false });
    if let Some(page_id) = bearer.and_then(|_| auth::page_id()) {
        user["onBehalfOfUser"] = page_id.into();
    }
    payload.insert(
        "context".into(),
        json!({
            "client": client_context(profile, &visitor),
            "user": user,
        }),
    );
    let answer = send_v4(|http| {
        let mut request = http
            .post(format!(
                "{}/youtubei/v1/{endpoint}?prettyPrint=false{}",
                profile.origin, options.query
            ))
            .timeout(TIMEOUT)
            .header(header::ACCEPT, "application/json")
            .header("x-youtube-client-name", profile.id)
            .header("x-youtube-client-version", profile.version)
            .header("x-origin", profile.origin)
            .json(&payload);
        if !visitor.is_empty() {
            request = request.header("x-goog-visitor-id", &visitor);
        }
        if let Some(agent) = profile.user_agent {
            request = request.header(header::USER_AGENT, agent);
        }
        if let Some(token) = bearer {
            request = request.bearer_auth(token);
        }
        request
    });
    Ok(answer.await?)
}

/// One request as `profile`. A 401/403 forgets the visitor data and is sent once more.
pub async fn post_as(
    profile: &Profile,
    endpoint: &str,
    body: Value,
    options: RequestOptions<'_>,
) -> Result<Value> {
    let Value::Object(body) = body else {
        return Err(Error::Parse(format!(
            "{endpoint}: the body must be an object"
        )));
    };
    let bearer = if profile.accepts_oauth {
        Some(auth::access_token().await?)
    } else {
        None
    };
    let mut response = send(profile, endpoint, &body, options, bearer.as_deref()).await?;
    if matches!(
        response.status(),
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN
    ) {
        visitor_data::reset();
        response = send(profile, endpoint, &body, options, bearer.as_deref()).await?;
    }
    let status = response.status();
    if !status.is_success() {
        return Err(
            if profile.accepts_oauth && status == StatusCode::UNAUTHORIZED {
                Error::SignInRequired
            } else {
                Error::http(endpoint, status.as_u16())
            },
        );
    }
    Ok(response.json().await?)
}

/// Whether an answer was given to nobody: refused cookies get public pages, not an error.
fn is_signed_out(body: &Value) -> bool {
    list(body, "/responseContext/serviceTrackingParams")
        .iter()
        .flat_map(|service| list(service, "/params"))
        .any(|param| param["key"] == "logged_in" && param["value"] == "0")
}

/// One request as the account of a web page's `cookies`; [`Error::SignInRequired`] when they
/// are refused. The anonymous visitor data stays out of it: the cookies name their own visitor.
pub(super) async fn post_with_cookies(
    profile: &Profile,
    endpoint: &str,
    body: &Value,
    query: &str,
    cookies: &str,
) -> Result<Value> {
    let authorization = web_session::authorization(cookies).ok_or(Error::SignInRequired)?;
    let mut payload = body.clone();
    payload["context"] = json!({
        "client": client_context(profile, ""),
        "user": { "lockedSafetyMode": false },
    });
    let response = http()
        .post(format!(
            "{}/youtubei/v1/{endpoint}?prettyPrint=false{query}",
            profile.origin
        ))
        .timeout(TIMEOUT)
        .header(header::ACCEPT, "application/json")
        .header(header::ORIGIN, profile.origin)
        .header(header::REFERER, format!("{}/", profile.origin))
        .header(header::USER_AGENT, profile.user_agent.unwrap_or(BROWSER))
        .header(header::AUTHORIZATION, authorization)
        .header(header::COOKIE, cookies)
        .header("x-goog-authuser", "0")
        .header("x-origin", profile.origin)
        .header("x-youtube-client-name", profile.id)
        .header("x-youtube-client-version", profile.version)
        .json(&payload)
        .send()
        .await?;
    match response.status() {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => return Err(Error::SignInRequired),
        status if !status.is_success() => return Err(Error::http(endpoint, status.as_u16())),
        _ => {}
    }
    let answer = response.json().await?;
    if is_signed_out(&answer) {
        return Err(Error::SignInRequired);
    }
    Ok(answer)
}

/// One request to YouTube Music as [`WEB_REMIX`].
pub async fn post(endpoint: &str, body: Value) -> Result<Value> {
    post_as(&WEB_REMIX, endpoint, body, RequestOptions::default()).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn context_carries_profile_fields() {
        let context = client_context(&super::super::profiles::TV_ACCOUNT, "v");
        assert_eq!(context["clientName"], "TVHTML5");
        assert_eq!(context["visitorData"], "v");
        assert_eq!(context["hl"], "en");
    }
}
