//! The helper process: one window with the sign-in page. Port of `auth_windows.rs`.

use std::{
    io::{Read as _, Write as _},
    time::Duration,
};

use serde::Deserialize;
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    window::WindowBuilder,
};
use url::Url;
use wry::{NewWindowResponse, WebContext, WebView, WebViewBuilder, cookie::Cookie};

use super::{Service, Session};

const SOUNDCLOUD_SIGN_IN: &str = "https://soundcloud.com/signin";
/// Its page calls the API as soon as it opens, which is all a hidden window waits for.
const SOUNDCLOUD_CATALOGUE: &str = "https://soundcloud.com/discover";
const SOUNDCLOUD_SCRIPT: &str = include_str!("soundcloud.js");
const YOUTUBE_LIBRARY: &str = "https://music.youtube.com/library";
const YOUTUBE_HOST: &str = "music.youtube.com";
/// The cookie requests are signed with; it exists only after a sign-in.
const YOUTUBE_COOKIE: &str = "__Secure-3PAPISID";
const COOKIE_CHECK: Duration = Duration::from_millis(750);

enum Signal {
    Captured(Session),
    /// Time to look at the cookies.
    Check,
    /// The app is gone.
    Orphaned,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SoundCloudMessage {
    client_id: String,
    token: String,
}

fn is_soundcloud_page(address: &str) -> bool {
    Url::parse(address).is_ok_and(|url| {
        url.scheme() == "https"
            && url
                .host_str()
                .is_some_and(|host| host == "soundcloud.com" || host.ends_with(".soundcloud.com"))
    })
}

/// A message of the script; only SoundCloud's own pages are listened to.
fn soundcloud_session(page: &str, message: &str) -> Option<Session> {
    if !is_soundcloud_page(page) {
        return None;
    }
    let message: SoundCloudMessage = serde_json::from_str(message).ok()?;
    let (client_id, token) = (message.client_id.trim(), message.token.trim());
    (!client_id.is_empty() && !token.is_empty()).then(|| Session::SoundCloud {
        client_id: client_id.to_owned(),
        token: token.to_owned(),
    })
}

fn domain_applies(domain: &str) -> bool {
    let domain = domain.trim_start_matches('.').to_ascii_lowercase();
    domain == YOUTUBE_HOST
        || (domain.contains('.') && YOUTUBE_HOST.ends_with(&format!(".{domain}")))
}

/// The `Cookie` header YouTube Music gets, once it belongs to an account.
fn youtube_session(cookies: &[Cookie<'_>]) -> Option<Session> {
    let sent: Vec<&Cookie<'_>> = cookies
        .iter()
        .filter(|cookie| cookie.domain().is_some_and(domain_applies))
        .filter(|cookie| matches!(cookie.path(), None | Some("" | "/")))
        .filter(|cookie| !cookie.name().is_empty() && !cookie.value().is_empty())
        .collect();
    sent.iter()
        .any(|cookie| cookie.name() == YOUTUBE_COOKIE)
        .then(|| Session::YoutubeMusic {
            cookies: sent
                .iter()
                .map(|cookie| format!("{}={}", cookie.name(), cookie.value()))
                .collect::<Vec<_>>()
                .join("; "),
        })
}

#[derive(Debug, PartialEq)]
enum YoutubePage {
    Library,
    /// Signing in ends on the home page; the library is where the session is complete.
    Music,
    Other,
}

fn youtube_page(address: &str) -> YoutubePage {
    match Url::parse(address) {
        Ok(url) if url.scheme() == "https" && url.host_str() == Some(YOUTUBE_HOST) => {
            if url.path() == "/library" || url.path().starts_with("/library/") {
                YoutubePage::Library
            } else {
                YoutubePage::Music
            }
        }
        _ => YoutubePage::Other,
    }
}

fn check_youtube(page: &WebView) -> Option<Session> {
    match youtube_page(&page.url().ok()?) {
        YoutubePage::Library => youtube_session(&page.cookies().ok()?),
        YoutubePage::Music => {
            if let Err(error) = page.load_url(YOUTUBE_LIBRARY) {
                log::warn!("sign-in window: {error}");
            }
            None
        }
        YoutubePage::Other => None,
    }
}

/// Google turns away the bare web view of macOS; there it is announced as Safari.
#[cfg(target_os = "macos")]
fn user_agent() -> Option<String> {
    let version = std::process::Command::new("sw_vers")
        .arg("-productVersion")
        .output()
        .ok()
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .map(|version| {
            version
                .trim()
                .split('.')
                .take(2)
                .collect::<Vec<_>>()
                .join(".")
        })
        .filter(|version| !version.is_empty())
        .unwrap_or_else(|| "17.0".to_owned());
    Some(format!(
        "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/{version} Safari/605.1.15"
    ))
}

#[cfg(not(target_os = "macos"))]
fn user_agent() -> Option<String> {
    None
}

/// Shows the page and does not return; hidden without a `title`. An error means no window.
pub(super) fn run(service: Service, title: Option<String>) -> anyhow::Result<()> {
    #[allow(unused_mut)]
    let mut event_loop = EventLoopBuilder::<Signal>::with_user_event().build();
    let hidden = title.is_none();
    #[cfg(target_os = "macos")]
    if hidden {
        use tao::platform::macos::{ActivationPolicy, EventLoopExtMacOS as _};
        event_loop.set_activation_policy(ActivationPolicy::Accessory);
    }
    let window = WindowBuilder::new()
        .with_title(title.unwrap_or_else(|| service.name().to_owned()))
        .with_inner_size(LogicalSize::new(1000., 780.))
        .with_visible(!hidden)
        .build(&event_loop)?;

    let proxy = event_loop.create_proxy();
    std::thread::spawn(move || {
        // nothing is ever written: this returns when the app is gone
        let _ = std::io::stdin().read(&mut [0]);
        let _ = proxy.send_event(Signal::Orphaned);
    });

    let mut context = WebContext::new(Some(service.browser_dir()));
    let mut builder = WebViewBuilder::new_with_web_context(&mut context)
        // "Continue with Google" opens a window of its own
        .with_new_window_req_handler(|_, _| NewWindowResponse::Allow);
    match service {
        Service::SoundCloud => {
            let proxy = event_loop.create_proxy();
            builder = builder
                .with_url(if hidden {
                    SOUNDCLOUD_CATALOGUE
                } else {
                    SOUNDCLOUD_SIGN_IN
                })
                .with_initialization_script(SOUNDCLOUD_SCRIPT)
                .with_ipc_handler(move |request| {
                    let page = request.uri().to_string();
                    if let Some(session) = soundcloud_session(&page, request.body()) {
                        let _ = proxy.send_event(Signal::Captured(session));
                    }
                });
        }
        Service::YoutubeMusic => {
            builder = builder.with_url(YOUTUBE_LIBRARY);
            if let Some(agent) = user_agent() {
                builder = builder.with_user_agent(agent);
            }
            let proxy = event_loop.create_proxy();
            std::thread::spawn(move || {
                loop {
                    std::thread::sleep(COOKIE_CHECK);
                    if proxy.send_event(Signal::Check).is_err() {
                        break;
                    }
                }
            });
        }
    }
    #[cfg(not(target_os = "linux"))]
    let page = builder.build(&window)?;
    #[cfg(target_os = "linux")]
    let page = {
        use tao::platform::unix::WindowExtUnix as _;
        use wry::WebViewBuilderExtUnix as _;
        let container = window
            .default_vbox()
            .ok_or_else(|| anyhow::anyhow!("the window has no place for the page"))?;
        builder.build_gtk(container)?
    };

    let mut page = Some(page);
    event_loop.run(move |event, _, flow| {
        let _keep = (&window, &context);
        *flow = ControlFlow::Wait;
        let session = match event {
            Event::UserEvent(Signal::Captured(session)) => Some(session),
            Event::UserEvent(Signal::Check) => page.as_ref().and_then(check_youtube),
            Event::UserEvent(Signal::Orphaned)
            | Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                page = None;
                *flow = ControlFlow::Exit;
                None
            }
            _ => None,
        };
        // the page is dropped first, which writes its cookies to disk
        if let Some(session) = session
            && page.take().is_some()
        {
            let answer = serde_json::to_vec(&session).unwrap_or_default();
            let mut output = std::io::stdout().lock();
            if let Err(error) = output.write_all(&answer).and_then(|()| output.flush()) {
                log::error!("sign-in window: {error}");
            }
            *flow = ControlFlow::Exit;
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_soundcloud_pages_are_listened_to() {
        let message = r#"{"clientId":" invented ","token":"invented-token"}"#;
        let expected = Session::SoundCloud {
            client_id: "invented".into(),
            token: "invented-token".into(),
        };
        assert!(soundcloud_session("https://soundcloud.com/discover", message) == Some(expected));
        for page in [
            "https://soundcloud.com.example.org/",
            "https://notsoundcloud.com/",
            "http://soundcloud.com/",
            "about:blank",
        ] {
            assert!(soundcloud_session(page, message).is_none(), "{page}");
        }
        let empty = r#"{"clientId":"invented","token":" "}"#;
        assert!(soundcloud_session("https://soundcloud.com/", empty).is_none());
    }

    #[test]
    fn youtube_cookies_need_an_account() {
        let cookie = |name: &'static str, domain: &'static str, path: &'static str| {
            Cookie::build((name, "invented"))
                .domain(domain)
                .path(path)
                .build()
        };
        let mut cookies = vec![
            cookie("VISITOR", ".youtube.com", "/"),
            cookie("GOOGLE", ".google.com", "/"),
            cookie("DEEP", ".youtube.com", "/embed"),
            cookie(YOUTUBE_COOKIE, ".google.com", "/"),
        ];
        assert!(youtube_session(&cookies).is_none());
        cookies.push(cookie(YOUTUBE_COOKIE, ".youtube.com", "/"));
        let expected = Session::YoutubeMusic {
            cookies: format!("VISITOR=invented; {YOUTUBE_COOKIE}=invented"),
        };
        assert!(youtube_session(&cookies) == Some(expected));
    }

    #[test]
    fn youtube_pages_are_told_apart() {
        assert_eq!(
            youtube_page("https://music.youtube.com/library/playlists"),
            YoutubePage::Library
        );
        assert_eq!(
            youtube_page("https://music.youtube.com/"),
            YoutubePage::Music
        );
        assert_eq!(
            youtube_page("https://accounts.google.com/library"),
            YoutubePage::Other
        );
        assert!(!domain_applies("com"));
        assert!(!domain_applies("tube.com"));
    }
}
