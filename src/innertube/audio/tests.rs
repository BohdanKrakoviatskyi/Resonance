use std::{
    collections::VecDeque,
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
    assert!(requires_bot_check(&player(vec![], "LOGIN_REQUIRED")));
    assert_eq!(to_video_id("yt:dQw4w9WgXcQ"), Some("dQw4w9WgXcQ"));
    assert_eq!(to_video_id("sc:12345"), None);
    assert_eq!(
        expiry_of("https://x/y?expire=100"),
        Some(UNIX_EPOCH + Duration::from_secs(100))
    );
    assert_eq!(expiry_of("https://x/y"), None);
    assert_eq!(
        with_range("https://a.googlevideo.com/v?x=1&range=0-1", 2, 3).unwrap(),
        "https://a.googlevideo.com/v?x=1&range=2-3"
    );
}

#[derive(Default)]
struct Mock {
    answers: Mutex<VecDeque<Value>>,
    /// Itags googlevideo refuses.
    refused: Vec<u32>,
    asked: Mutex<Vec<&'static str>>,
    offsets: Mutex<Vec<u64>>,
    resets: Mutex<u32>,
    offline: bool,
}

impl Mock {
    fn new(answers: Vec<Value>) -> Self {
        Self {
            answers: Mutex::new(answers.into()),
            ..Self::default()
        }
    }
}

impl Backend for Mock {
    async fn player(&self, profile: &'static Profile, _: &str) -> Result<Value> {
        self.asked.lock().push(profile.name);
        if self.offline {
            return Err(Error::Network("offline".into()));
        }
        let mut answers = self.answers.lock();
        let next = if answers.len() > 1 {
            answers.pop_front()
        } else {
            answers.front().cloned()
        };
        Ok(next.unwrap())
    }

    fn reset_session(&self) {
        *self.resets.lock() += 1;
    }

    async fn probe(&self, url: &str, offset: u64) -> Result<()> {
        self.offsets.lock().push(offset);
        if self
            .refused
            .iter()
            .any(|itag| url.contains(&format!("itag={itag}&")))
        {
            return Err(Error::Http {
                endpoint: "videoplayback".into(),
                status: 403,
            });
        }
        Ok(())
    }
}

const ID: &str = "dQw4w9WgXcQ";

#[tokio::test]
async fn retries_a_bot_check_once_and_probes_the_last_byte() {
    let mock = Mock::new(vec![
        player(vec![], "LOGIN_REQUIRED"),
        player(vec![format(140, AAC, 1)], "OK"),
    ]);
    let (stream, profile) = resolve_using(&mock, None, ID).await.unwrap();
    assert_eq!(
        (stream.itag, stream.client, profile.name),
        (140, "VISIONOS", "VISIONOS")
    );
    assert_eq!(stream.mime_type, "audio/mp4");
    assert_eq!(*mock.resets.lock(), 1);
    assert_eq!(mock.asked.lock().len(), 2);
    assert_eq!(*mock.offsets.lock(), [2_999_999]);
}

#[tokio::test]
async fn falls_back_and_starts_with_the_last_working_profile() {
    let mut mock = Mock::new(vec![
        player(vec![format(140, AAC, 1)], "OK"),
        player(vec![format(139, AAC, 1)], "OK"),
    ]);
    mock.refused = vec![140];
    let (stream, profile) = resolve_using(&mock, None, ID).await.unwrap();
    assert_eq!((stream.itag, stream.client), (139, "ANDROID_VR"));
    mock.asked.lock().clear();
    resolve_using(&mock, Some(profile), ID).await.unwrap();
    assert_eq!(mock.asked.lock()[0], "ANDROID_VR");
}

#[tokio::test]
async fn failures_are_named() {
    let mock = Mock::new(vec![player(vec![], "UNPLAYABLE")]);
    let Err(Error::Unplayable(message)) = resolve_using(&mock, None, ID).await else {
        panic!()
    };
    assert!(message.contains("VISIONOS") && message.contains("ANDROID_VR"));
    assert!(!message.starts_with(STREAMS_REFUSED_MESSAGE));

    let mut mock = Mock::new(vec![player(vec![format(140, AAC, 1)], "OK")]);
    mock.refused = vec![140];
    let Err(Error::Unplayable(message)) = resolve_using(&mock, None, ID).await else {
        panic!()
    };
    assert!(message.starts_with(STREAMS_REFUSED_MESSAGE));

    mock.offline = true;
    assert!(matches!(
        resolve_using(&mock, None, ID).await,
        Err(Error::Network(_))
    ));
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
        client: "VISIONOS",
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
async fn every_profile_answers_live() {
    for profile in PROFILES {
        match resolve_with(&YouTube, profile, ID).await {
            Ok(stream) => println!("{}: ok itag {}", profile.name, stream.itag),
            Err(Failure::Player(error) | Failure::Refused(error)) => {
                println!("{}: {error}", profile.name)
            }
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
            Ok(stream) => stream.client.to_owned(),
            Err(error) => error.to_string().chars().take(60).collect(),
        });
    }
    println!("served: {served:?}");
}
