//! Public playlists of Spotify, Apple Music and Deezer as lists of titles to look up.
//! Port of `playlist_import.rs` of the Tauri app; runs inside [`crate::runtime::io`].

use std::{collections::HashSet, sync::LazyLock, time::Duration};

use reqwest::{Client, header, redirect::Policy};
use serde_json::Value;
use url::Url;

use crate::{
    innertube::{Error, Result, json},
    soundcloud::read_limited,
};

const USER_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const PAGE_LIMIT: usize = 8 << 20;
const DEEZER_PAGES: usize = 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Service {
    Spotify,
    AppleMusic,
    Deezer,
}

impl Service {
    pub fn label(self) -> &'static str {
        match self {
            Self::Spotify => "Spotify",
            Self::AppleMusic => "Apple Music",
            Self::Deezer => "Deezer",
        }
    }
}

/// A track as the other service names it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SourceTrack {
    pub title: String,
    pub artists: String,
    /// 0 when unknown.
    pub duration_ms: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SourcePlaylist {
    pub title: String,
    pub cover_url: String,
    pub tracks: Vec<SourceTrack>,
}

static HTTP: LazyLock<Client> = LazyLock::new(|| {
    Client::builder()
        .user_agent(USER_AGENT)
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(15))
        // a link must not lead outside of the services
        .redirect(Policy::custom(|attempt| {
            if attempt.previous().len() >= 5 || service_of(attempt.url()).is_none() {
                attempt.stop()
            } else {
                attempt.follow()
            }
        }))
        .build()
        .unwrap_or_default()
});

/// The service of an https link; look-alike hosts and unusual ports are refused.
pub fn service_of(url: &Url) -> Option<Service> {
    let plain = url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port_or_known_default() == Some(443);
    if !plain {
        return None;
    }
    match url.host_str()? {
        "open.spotify.com" | "spotify.link" | "spoti.fi" => Some(Service::Spotify),
        "music.apple.com" | "www.music.apple.com" | "geo.music.apple.com" | "itunes.apple.com" => {
            Some(Service::AppleMusic)
        }
        "deezer.com" | "www.deezer.com" | "deezer.page.link" | "link.deezer.com"
        | "api.deezer.com" => Some(Service::Deezer),
        _ => None,
    }
}

fn is_short(url: &Url) -> bool {
    matches!(
        url.host_str(),
        Some("spotify.link" | "spoti.fi" | "deezer.page.link" | "link.deezer.com")
    )
}

/// The link of a playlist of a known service. `spotify:playlist:<id>` works too; albums, songs
/// and artists do not.
pub fn parse_link(raw: &str) -> Option<(Service, Url)> {
    let raw = raw.trim();
    let full = if let Some(id) = raw.strip_prefix("spotify:playlist:") {
        format!("https://open.spotify.com/playlist/{id}")
    } else if raw.contains("://") {
        raw.to_owned()
    } else {
        format!("https://{raw}")
    };
    let url = Url::parse(&full).ok()?;
    let service = service_of(&url)?;
    (is_short(&url) || playlist_id(&url).is_some()).then_some((service, url))
}

/// The path segment after `playlist`; Apple Music puts the name between it and the id.
fn playlist_id(url: &Url) -> Option<String> {
    let mut parts = url.path_segments()?.skip_while(|part| *part != "playlist");
    parts.next()?;
    parts
        .filter(|part| !part.is_empty())
        .last()
        .map(str::to_owned)
}

async fn body(url: &str) -> Result<Vec<u8>> {
    let response = HTTP
        .get(url)
        .header(header::ACCEPT_LANGUAGE, "en-US,en;q=0.9")
        .send()
        .await?;
    let status = response.status();
    if !status.is_success() {
        let host = response.url().host_str().unwrap_or("service").to_owned();
        return Err(Error::http(host, status.as_u16()));
    }
    read_limited(response, PAGE_LIMIT).await
}

async fn page(url: &str) -> Result<String> {
    Ok(String::from_utf8_lossy(&body(url).await?).into_owned())
}

/// Follows a short link to the page of the playlist.
async fn expand(url: Url) -> Result<Url> {
    if !is_short(&url) {
        return Ok(url);
    }
    Ok(HTTP.get(url).send().await?.url().clone())
}

/// The content of `<script id="…">`.
fn script<'a>(html: &'a str, id: &str) -> Option<&'a str> {
    let at = html
        .find(&format!("id=\"{id}\""))
        .or_else(|| html.find(&format!("id='{id}'")))?;
    let rest = &html[at..];
    let rest = &rest[rest.find('>')? + 1..];
    Some(rest[..rest.find("</script>")?].trim())
}

/// The `content` of `<meta property="…">` or `<meta name="…">`.
fn meta(html: &str, name: &str) -> Option<String> {
    let at = ["property", "name"].iter().find_map(|attribute| {
        html.find(&format!("{attribute}=\"{name}\""))
            .or_else(|| html.find(&format!("{attribute}='{name}'")))
    })?;
    let tag = &html[at..];
    let tag = &tag[..tag.find('>')?];
    let value = &tag[tag.find("content=")? + "content=".len()..];
    let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    let value = &value[1..];
    Some(unescape(&value[..value.find(quote)?]))
}

fn unescape(text: &str) -> String {
    text.replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace('\u{a0}', " ")
        .replace("&amp;", "&")
}

fn milliseconds(value: Option<&Value>) -> u64 {
    value.and_then(Value::as_u64).unwrap_or(0)
}

/// Reads the player that Spotify gives to other sites. It lists the first 100 tracks at most.
fn read_spotify(html: &str) -> Result<SourcePlaylist> {
    let data = script(html, "__NEXT_DATA__")
        .ok_or_else(|| Error::Parse("Spotify's page has no playlist data".into()))?;
    let data: Value = serde_json::from_str(data)?;
    // a private or deleted playlist has no entity
    let entity = json::at(&data, "/props/pageProps/state/data/entity").ok_or(Error::NotFound)?;
    let cover = json::list(entity, "/coverArt/sources")
        .iter()
        .max_by_key(|source| milliseconds(source.get("width")))
        .and_then(|source| json::str_of(source, "url"));
    let tracks = json::items(entity, "trackList")
        .iter()
        .filter_map(|item| {
            Some(SourceTrack {
                title: json::trimmed(item, "title")?.to_owned(),
                artists: json::trimmed(item, "subtitle")
                    .unwrap_or_default()
                    .replace('\u{a0}', " "),
                duration_ms: milliseconds(item.get("duration")),
            })
        })
        .collect();
    Ok(SourcePlaylist {
        title: json::trimmed(entity, "name")
            .or_else(|| json::trimmed(entity, "title"))
            .unwrap_or("Spotify")
            .to_owned(),
        cover_url: cover.unwrap_or_default().to_owned(),
        tracks,
    })
}

fn apple_artwork(template: &str) -> String {
    template
        .replace("{w}", "500")
        .replace("{h}", "500")
        .replace("{c}", "bb")
        .replace("{f}", "jpg")
}

/// The items of the sections of one kind: stored under the kind, or in sections naming it.
fn apple_items<'a>(data: &'a Value, kind: &str) -> Vec<&'a Value> {
    let mut items = Vec::new();
    for found in json::find_all(data, kind) {
        match found {
            Value::Array(list) => items.extend(list),
            single => items.push(single),
        }
    }
    if items.is_empty() {
        json::walk_records(data, &mut |record| {
            let matches = json::str_of(record, "itemKind") == Some(kind);
            if matches {
                items.extend(json::items(record, "items"));
            }
            matches
        });
    }
    items
}

fn apple_track(item: &Value) -> Option<SourceTrack> {
    let artists: Vec<_> = json::items(item, "subtitleLinks")
        .iter()
        .filter_map(|link| json::trimmed(link, "title"))
        .collect();
    let artists = if artists.is_empty() {
        json::trimmed(item, "artistName")
            .unwrap_or_default()
            .to_owned()
    } else {
        artists.join(", ")
    };
    Some(SourceTrack {
        title: json::trimmed(item, "title")?.to_owned(),
        artists,
        duration_ms: milliseconds(
            item.get("duration")
                .or_else(|| item.get("durationInMillis")),
        ),
    })
}

fn read_apple(html: &str) -> Result<SourcePlaylist> {
    let data = script(html, "serialized-server-data")
        .ok_or_else(|| Error::Parse("Apple Music's page has no playlist data".into()))?;
    let data: Value = serde_json::from_str(data)?;
    let header = apple_items(&data, "containerDetailHeaderLockup");
    let header = header.first();
    let title = header
        .and_then(|header| json::trimmed(header, "title"))
        .map(str::to_owned)
        .or_else(|| meta(html, "apple:title"))
        .or_else(|| meta(html, "og:title"));
    let cover = header
        .and_then(|header| json::text(header, "/artwork/dictionary/url"))
        .map(apple_artwork)
        .or_else(|| meta(html, "og:image"));
    let mut seen = HashSet::new();
    let tracks = apple_items(&data, "trackLockup")
        .into_iter()
        .filter(|item| json::str_of(item, "id").is_none_or(|id| seen.insert(id.to_owned())))
        .filter_map(apple_track)
        .collect();
    Ok(SourcePlaylist {
        title: title.unwrap_or_else(|| "Apple Music".into()),
        cover_url: cover.unwrap_or_default(),
        tracks,
    })
}

fn deezer_tracks(page: &Value) -> Vec<SourceTrack> {
    json::items(page, "data")
        .iter()
        .filter_map(|item| {
            Some(SourceTrack {
                title: json::trimmed(item, "title")?.to_owned(),
                artists: json::text(item, "/artist/name")
                    .unwrap_or_default()
                    .trim()
                    .to_owned(),
                duration_ms: milliseconds(item.get("duration")) * 1000,
            })
        })
        .collect()
}

async fn deezer_answer(url: &str) -> Result<Value> {
    let answer: Value = serde_json::from_slice(&body(url).await?)?;
    match json::text(&answer, "/error/message") {
        Some(message) => Err(Error::Unplayable(format!("Deezer: {message}"))),
        None => Ok(answer),
    }
}

async fn fetch_deezer(id: &str) -> Result<SourcePlaylist> {
    let playlist = deezer_answer(&format!("https://api.deezer.com/playlist/{id}")).await?;
    let mut tracks = playlist
        .get("tracks")
        .map(deezer_tracks)
        .unwrap_or_default();
    let total = milliseconds(playlist.get("nb_tracks")) as usize;
    for _ in 0..DEEZER_PAGES {
        if tracks.is_empty() || tracks.len() >= total {
            break;
        }
        let at = tracks.len();
        let more = deezer_answer(&format!(
            "https://api.deezer.com/playlist/{id}/tracks?index={at}&limit=100"
        ))
        .await?;
        let more = deezer_tracks(&more);
        if more.is_empty() {
            break;
        }
        tracks.extend(more);
    }
    Ok(SourcePlaylist {
        title: json::trimmed(&playlist, "title")
            .unwrap_or("Deezer")
            .to_owned(),
        cover_url: json::trimmed(&playlist, "picture_xl")
            .or_else(|| json::trimmed(&playlist, "picture_big"))
            .unwrap_or_default()
            .to_owned(),
        tracks,
    })
}

/// Reads the playlist behind a link accepted by [`parse_link`].
pub async fn fetch(service: Service, url: Url) -> Result<SourcePlaylist> {
    let url = expand(url).await?;
    let id = playlist_id(&url)
        .filter(|_| service_of(&url) == Some(service))
        .ok_or(Error::NotFound)?;
    let plain = id
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b));
    if !plain {
        return Err(Error::NotFound);
    }
    match service {
        Service::Spotify => {
            let embed = format!("https://open.spotify.com/embed/playlist/{id}");
            read_spotify(&page(&embed).await?)
        }
        Service::AppleMusic => read_apple(&page(url.as_str()).await?),
        Service::Deezer => fetch_deezer(&id).await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_are_read_strictly() {
        let service = |raw: &str| parse_link(raw).map(|(service, _)| service);
        assert_eq!(
            service("open.spotify.com/playlist/abc?si=1"),
            Some(Service::Spotify)
        );
        assert_eq!(service("spotify:playlist:abc"), Some(Service::Spotify));
        assert_eq!(
            service("https://open.spotify.com/intl-de/playlist/abc"),
            Some(Service::Spotify)
        );
        assert_eq!(service("https://spotify.link/abc"), Some(Service::Spotify));
        assert_eq!(
            service("https://music.apple.com/us/playlist/todays-hits/pl.f4d1"),
            Some(Service::AppleMusic)
        );
        assert_eq!(
            service("https://www.deezer.com/en/playlist/42"),
            Some(Service::Deezer)
        );
        for wrong in [
            "https://open.spotify.com/album/abc",
            "http://open.spotify.com/playlist/abc",
            "https://open.spotify.com.attacker.test/playlist/abc",
            "https://attacker.music.apple.com/playlist/x/pl.1",
            "https://user:pass@open.spotify.com/playlist/abc",
            "https://api.deezer.com:444/playlist/42",
        ] {
            assert_eq!(service(wrong), None, "{wrong}");
        }
        let (_, url) = parse_link("https://music.apple.com/us/playlist/hits/pl.f4d1").unwrap();
        assert_eq!(playlist_id(&url).as_deref(), Some("pl.f4d1"));
    }

    #[test]
    fn reads_the_spotify_player() {
        let html = r#"<script id="__NEXT_DATA__" type="application/json">{"props":{"pageProps":{
            "state":{"data":{"entity":{"name":"Hits","coverArt":{"sources":[
                {"url":"small","width":64},{"url":"big","width":640}]},
            "trackList":[{"title":"One","subtitle":"A, B","duration":1000},
                {"title":" ","subtitle":"C"}]}}}}}}</script>"#;
        let html = html.replace("A, B", "A,\u{a0}B");
        let playlist = read_spotify(&html).unwrap();
        assert_eq!(
            (playlist.title.as_str(), playlist.cover_url.as_str()),
            ("Hits", "big")
        );
        assert_eq!(
            playlist.tracks,
            [SourceTrack {
                title: "One".into(),
                artists: "A, B".into(),
                duration_ms: 1000,
            }]
        );
        let private = r#"<script id="__NEXT_DATA__">{"props":{}}</script>"#;
        assert_eq!(read_spotify(private), Err(Error::NotFound));
    }

    #[test]
    fn reads_an_apple_music_page() {
        let html = r#"<meta property="og:title" content="Rock &amp; Roll">
            <script type="application/json" id="serialized-server-data">{"data":[{"data":{"sections":[
            {"itemKind":"containerDetailHeaderLockup","items":[
                {"title":"Rock","artwork":{"dictionary":{"url":"https://i/{w}x{h}{c}.{f}"}}}]},
            {"itemKind":"trackLockup","items":[
                {"id":"1","title":"One","subtitleLinks":[{"title":"A"},{"title":"B"}],"duration":1000},
                {"id":"1","title":"One","artistName":"A"},
                {"id":"2","title":"Two","artistName":"C"}]}]}}]}</script>"#;
        let playlist = read_apple(html).unwrap();
        assert_eq!(playlist.title, "Rock");
        assert_eq!(playlist.cover_url, "https://i/500x500bb.jpg");
        let tracks: Vec<_> = playlist
            .tracks
            .iter()
            .map(|t| (t.title.as_str(), t.artists.as_str()))
            .collect();
        assert_eq!(tracks, [("One", "A, B"), ("Two", "C")]);
        assert_eq!(meta(html, "og:title").as_deref(), Some("Rock & Roll"));
    }

    /// Needs the network: `cargo test live_import -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore = "talks to Spotify, Apple Music and the catalogs"]
    async fn live_import() {
        for link in [
            "https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M",
            "https://music.apple.com/us/playlist/todays-hits/pl.f4d106fed2bd41149aaacabb233eb5eb",
        ] {
            let (service, url) = parse_link(link).unwrap();
            let playlist = fetch(service, url).await.unwrap();
            println!("{}: {} tracks", playlist.title, playlist.tracks.len());
            assert!(!playlist.tracks.is_empty() && !playlist.cover_url.is_empty());
            for source in playlist.tracks.into_iter().take(5) {
                let wanted = format!("{} / {}", source.artists, source.title);
                let found = crate::state::import_match::find(source).await.unwrap();
                let track = found.track.map(|track| {
                    format!("{} {} / {}", track.id, track.artists_line(), track.title)
                });
                println!("  {wanted} -> {track:?} certain={}", found.certain);
            }
        }
    }
}
