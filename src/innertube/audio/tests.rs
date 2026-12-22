use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    sync::Arc,
};

use super::*;

const AAC: &str = "audio/mp4; codecs=\"mp4a.40.2\"";
const OPUS: &str = "audio/webm; codecs=\"opus\"";

fn format(itag: u32, mime: &str, bitrate: u32) -> Value {
    json!({
        "itag": itag, "mimeType": mime, "bitrate": bitrate, "contentLength": "3000000",
        "url": format!("https://rr1.googlevideo.com/videoplayback?itag={itag}&expire=1893456000"),
    })
}

fn player(formats: Vec<Value>, status: &str) -> Value {
    json!({
        "playabilityStatus": { "status": status, "reason": (status != "OK").then_some("Sign in to confirm") },
        "streamingData": { "adaptiveFormats": formats },
    })
}

fn pick(list: Vec<Value>) -> Option<u32> {
    select_format(formats(&player(list, "OK"))).map(|format| format.itag)
}

#[test]
fn format_choice() {
    let (opus, aac, he) = (
        format(251, OPUS, 135_000),
        format(140, AAC, 130_000),
        format(139, AAC, 50_000),
    );
    assert_eq!(pick(vec![he.clone(), opus.clone(), aac.clone()]), Some(140));
    assert_eq!(pick(vec![format(141, AAC, 260_000), he.clone()]), Some(139));
    assert_eq!(
        pick(vec![opus.clone(), format(141, AAC, 260_000)]),
        Some(141)
    );
    assert_eq!(
        pick(vec![opus, format(380, "audio/mp4; codecs=\"ec-3\"", 1)]),
        None
    );
    assert_eq!(pick(vec![]), None);

    let mut dubbed = format(140, AAC, 140_000);
    dubbed["audioTrack"] = json!({ "audioIsDefault": false });
    let mut drc = format(140, AAC, 135_000);
    drc["isDrc"] = true.into();
    let chosen = select_format(formats(&player(vec![dubbed, drc, aac], "OK"))).unwrap();
    assert_eq!(chosen.bitrate, 130_000);
    assert_eq!(chosen.content_length, 3_000_000);
}

#[test]
fn playability_and_ids_and_expiry() {
    assert_eq!(playability_error(&player(vec![], "OK")), None);
    assert_eq!(
        playability_error(&player(vec![], "UNPLAYABLE")).as_deref(),
        Some("Sign in to confirm")
    );
    assert_eq!(
        playability_error(&json!({ "playabilityStatus": { "status": "ERROR" } })).as_deref(),
        Some("Playability status ERROR")
    );
    assert_eq!(to_video_id("yt:dQw4w9WgXcQ"), Some("dQw4w9WgXcQ"));
    assert_eq!(to_video_id("sc:12345"), None);
    assert_eq!(
        expiry_of("https://x/y?expire=100"),
        Some(UNIX_EPOCH + Duration::from_secs(100))
    );
    assert_eq!(expiry_of("https://x/y"), None);
    assert_eq!(
        with_params("https://a.googlevideo.com/v?n=1&x=1", &[("n", "2".into())]).unwrap(),
        "https://a.googlevideo.com/v?x=1&n=2"
    );
}

#[derive(Default)]
struct Mock {
    /// The answer to a client by its key, else `default`.
    answers: HashMap<&'static str, Value>,
    default: Value,
    /// Clients whose urls googlevideo refuses.
    refused: Vec<&'static str>,
    /// It refuses all of them until the session was renewed this many times.
    distrusted: u32,
    may_renew: bool,
    asked: Mutex<Vec<String>>,
    probed: Mutex<Vec<(String, u64)>>,
    renewed: Mutex<u32>,
    player_drops: Mutex<u32>,
    offline: bool,
}

impl Mock {
    /// Every client answers with an url that names it.
    fn new() -> Self {
        Self {
            default: player(vec![format(140, AAC, 1)], "OK"),
            may_renew: true,
            ..Self::default()
        }
    }
}

impl Backend for Mock {
    async fn player(&self, client: &Client, _: &str) -> Result<Value> {
        self.asked.lock().push(client.key.clone());
        if self.offline {
            return Err(Error::Network("offline".into()));
        }
        let mut answer = self
            .answers
            .get(client.key.as_str())
            .unwrap_or(&self.default)
            .clone();
        if let Some(url) = answer.pointer_mut("/streamingData/adaptiveFormats/0/url") {
            *url = format!("{}&by={}", url.as_str().unwrap(), client.key).into();
        }
        Ok(answer)
    }

    async fn solve(&self, signature: Option<&str>, n: Option<&str>) -> Result<Solved> {
        let solved = |value: &str| value.chars().rev().collect();
        Ok((signature.map(solved), n.map(solved)))
    }

    fn renew_session(&self) -> bool {
        *self.renewed.lock() += u32::from(self.may_renew);
        self.may_renew
    }

    fn drop_player(&self) {
        *self.player_drops.lock() += 1;
    }

    async fn probe(&self, url: &str, offset: u64) -> Result<()> {
        self.probed.lock().push((url.to_owned(), offset));
        let by = query_param(url, "by");
        if *self.renewed.lock() < self.distrusted
            || self.refused.iter().any(|key| by.as_deref() == Some(*key))
        {
            return Err(stream_error(reqwest::StatusCode::FORBIDDEN));
        }
        Ok(())
    }
}

const ID: &str = "dQw4w9WgXcQ";
const VR: &str = "ANDROID_VR_1_65_10";
const OLD_VR: &str = "ANDROID_VR_1_43_32";
const EMBEDDED: &str = "WEB_EMBEDDED_PLAYER";

async fn run(mock: &Mock, gates: &Gates) -> Result<AudioStream> {
    resolve_using(mock, &Registry::bundled(), gates, false, ID).await
}

fn turned_away(reason: &str) -> Value {
    json!({ "playabilityStatus": { "status": "LOGIN_REQUIRED", "reason": reason } })
}

#[tokio::test]
async fn the_first_client_plays_and_its_last_byte_is_probed() {
    let mock = Mock::new();
    let stream = run(&mock, &Gates::default()).await.unwrap();
    assert_eq!((stream.itag, stream.client.as_str()), (140, "VISIONOS"));
    assert_eq!(stream.mime_type, "audio/mp4");
    assert_eq!(mock.probed.lock()[0].1, 2_999_999);
}

#[tokio::test]
async fn a_refused_client_rests_for_the_next_track() {
    let mut mock = Mock::new();
    mock.refused = vec!["VISIONOS"];
    let gates = Gates::default();
    assert_eq!(run(&mock, &gates).await.unwrap().client, VR);
    mock.asked.lock().clear();
    assert_eq!(run(&mock, &gates).await.unwrap().client, VR);
    assert!(!mock.asked.lock().iter().any(|key| key == "VISIONOS"));
}

#[tokio::test]
async fn a_refused_session_is_renewed() {
    let mut mock = Mock::new();
    mock.distrusted = 1;
    assert_eq!(
        run(&mock, &Gates::default()).await.unwrap().client,
        "VISIONOS"
    );
    assert_eq!(*mock.renewed.lock(), 1);
}

#[tokio::test]
async fn a_ciphered_url_of_the_tv_is_solved() {
    let mut mock = Mock::new();
    mock.default = turned_away("Sign in to confirm you’re not a bot");
    let mut ciphered = format(140, AAC, 1);
    ciphered.as_object_mut().unwrap().remove("url");
    ciphered["signatureCipher"] =
        "s=abc&sp=sig&url=https%3A%2F%2Fr1.googlevideo.com%2Fv%3Fn%3Dxyz".into();
    mock.answers = HashMap::from([(TV_KEY, player(vec![ciphered], "OK"))]);
    let stream = run(&mock, &Gates::default()).await.unwrap();
    assert_eq!(stream.client, TV_KEY);
    assert_eq!(stream.url, "https://r1.googlevideo.com/v?sig=cba&n=zyx");
}

#[tokio::test]
async fn a_lasting_refusal_says_so_and_starts_over_next_time() {
    let mut mock = Mock::new();
    mock.distrusted = u32::MAX;
    let gates = Gates::default();
    let error = run(&mock, &gates).await.unwrap_err();
    assert!(matches!(error, Error::Refused(_)), "{error}");
    assert_eq!(error.message_key(), "player.youtube_refused_title");
    assert_eq!(*mock.renewed.lock(), 1);
    assert_eq!(
        *mock.asked.lock(),
        [
            "VISIONOS", VR, "VISIONOS", VR, OLD_VR, EMBEDDED, TV_KEY, EMBEDDED
        ]
    );
    assert!(gates.is_open("VISIONOS"));

    mock.may_renew = false;
    mock.asked.lock().clear();
    run(&mock, &gates).await.unwrap_err();
    assert_eq!(
        *mock.asked.lock(),
        ["VISIONOS", VR, OLD_VR, EMBEDDED, TV_KEY, EMBEDDED]
    );
}

#[tokio::test]
async fn failures_are_told_apart() {
    let mut mock = Mock::new();
    for (reason, refused) in [
        ("Sign in to confirm you’re not a bot", true),
        ("Sign in to confirm your age", false),
        ("Video unavailable", false),
    ] {
        mock.default = turned_away(reason);
        let error = run(&mock, &Gates::default()).await.unwrap_err();
        assert_eq!(matches!(error, Error::Refused(_)), refused, "{error}");
        assert!(error.to_string().contains("VISIONOS"));
    }
    // a removed video is not blamed on the connection, whatever the other clients say
    mock.default = turned_away("Sign in to confirm you’re not a bot");
    mock.answers = HashMap::from([("VISIONOS", turned_away("Video unavailable"))]);
    let error = run(&mock, &Gates::default()).await.unwrap_err();
    assert!(matches!(error, Error::Unplayable(_)), "{error}");

    mock.offline = true;
    let error = run(&mock, &Gates::default()).await.unwrap_err();
    assert!(matches!(error, Error::Network(_)), "{error}");
}

#[tokio::test]
async fn youtube_music_is_asked_last_and_only_when_signed_in() {
    let mut mock = Mock::new();
    mock.default = turned_away("Sign in to confirm you’re not a bot");
    mock.answers = HashMap::from([("WEB_REMIX", player(vec![format(140, AAC, 1)], "OK"))]);
    assert!(run(&mock, &Gates::default()).await.is_err());
    let registry = Registry::bundled();
    let stream = resolve_using(&mock, &registry, &Gates::default(), true, ID).await;
    assert_eq!(stream.unwrap().client, "WEB_REMIX");
}

#[test]
fn a_dead_stream_is_not_answered_again() {
    let id = "deadstream0";
    let stream = AudioStream {
        url: String::new(),
        mime_type: String::new(),
        bitrate: 1,
        content_length: 1,
        itag: 140,
        client: "VISIONOS".into(),
        expires_at: None,
    };
    STATE.lock().streams.insert(id.into(), stream);
    forget(&format!("yt:{id}"));
    assert!(!STATE.lock().streams.contains_key(id));
}

#[test]
fn a_stream_is_cached_until_five_minutes_before_expiry() {
    let now = SystemTime::now();
    let mut stream = AudioStream {
        url: String::new(),
        mime_type: String::new(),
        bitrate: 1,
        content_length: 1,
        itag: 140,
        client: "VISIONOS".into(),
        expires_at: Some(now + Duration::from_secs(600)),
    };
    assert!(fresh(&stream, now));
    stream.expires_at = Some(now + Duration::from_secs(200));
    assert!(!fresh(&stream, now));
    stream.expires_at = None;
    assert!(!fresh(&stream, now));
}

/// Serves `source` by the Range header; the first request for `flaky` gets a 503.
fn range_server(
    source: Arc<Vec<u8>>,
    flaky: Option<&'static str>,
) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/media", listener.local_addr().unwrap());
    let seen: Arc<Mutex<Vec<String>>> = Arc::default();
    let log = seen.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut range = String::new();
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                    break;
                }
                if let Some(value) = line.to_ascii_lowercase().strip_prefix("range: bytes=") {
                    range = value.trim().to_owned();
                }
            }
            let first = !log.lock().contains(&range);
            log.lock().push(range.clone());
            let (status, body) = match range.split_once('-') {
                Some(_) if first && flaky == Some(range.as_str()) => ("503 Busy", Vec::new()),
                Some((start, end)) => {
                    let start: usize = start.parse().unwrap();
                    let end: usize = end.parse::<usize>().unwrap().min(source.len() - 1);
                    ("206 Partial Content", source[start..=end].to_vec())
                }
                None => ("200 OK", source.to_vec()),
            };
            let head = format!(
                "HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream
                .write_all(head.as_bytes())
                .and_then(|()| stream.write_all(&body));
        }
    });
    (url, seen)
}

fn source() -> Arc<Vec<u8>> {
    Arc::new((0..2500u32).map(|i| (i % 251) as u8).collect())
}

#[tokio::test]
async fn downloads_chunks_in_order_and_retries_one() {
    let (url, seen) = range_server(source(), Some("1000-1999"));
    let mut progress = Vec::new();
    let bytes = download_chunks(&url, 2500, 1000, |done, total| progress.push((done, total)))
        .await
        .unwrap();
    assert_eq!(bytes, *source());
    assert_eq!(progress.last(), Some(&(2500, 2500)));
    let mut ranges = seen.lock().clone();
    ranges.sort();
    assert_eq!(ranges, ["0-999", "1000-1999", "1000-1999", "2000-2499"]);
}

#[tokio::test]
async fn a_short_chunk_fails_and_other_hosts_download_whole() {
    let (url, _) = range_server(source(), None);
    let error = download_range(&url, 2000, 2999).await.unwrap_err();
    assert!(error.to_string().contains("500 of 1000 bytes"), "{error}");
    assert_eq!(
        download_all(&url, 2500, |_, _| {}).await.unwrap(),
        *source()
    );
}

#[tokio::test]
#[ignore = "network"]
async fn resolves_and_downloads_live() {
    for id in [ID, "fJ9rUzIMcZQ"] {
        let stream = resolve(id).await.unwrap();
        println!(
            "{id}: itag {} {} {} bytes via {}, expires {:?}",
            stream.itag, stream.mime_type, stream.content_length, stream.client, stream.expires_at
        );
        let head = download_range(&stream.url, 0, 65_535).await.unwrap();
        assert_eq!(&head[4..8], b"ftyp");
        assert_eq!(resolve(id).await.unwrap(), stream);
    }
    let stream = resolve(ID).await.unwrap();
    let all = download_all(&stream.url, stream.content_length, |_, _| {})
        .await
        .unwrap();
    assert_eq!(all.len() as u64, stream.content_length);
}

#[tokio::test]
#[ignore = "network"]
async fn every_client_answers_live() {
    let registry = Registry::bundled();
    let mut all = registry.stream_ladder.clone();
    all.push(Client::tv());
    all.push(Client {
        needs_player: true,
        ..registry.stream_ladder[3].clone()
    });
    for client in all {
        match ask(&YouTube, &client, ID).await {
            Ok(stream) => println!("{}: ok itag {}", client.key, stream.itag),
            Err(failure) => println!("{}: {}", client.key, failure.error()),
        }
    }
}

/// How many of a few tracks play in one anonymous session.
#[tokio::test]
#[ignore = "network"]
async fn availability_live() {
    let mut served = Vec::new();
    for id in ["fJ9rUzIMcZQ", "HgzGwKwLmgM", "dQw4w9WgXcQ", "kR4zpS-ky9o", "1w7OgIMMRc4"] {
        served.push(match resolve(id).await {
            Ok(stream) => stream.client,
            Err(error) => error.to_string().chars().take(60).collect(),
        });
    }
    println!("served: {served:?}");
}
