use super::*;
use crate::models::{LyricLine, LyricWord, TrackArtist};

fn lyrics(source: &str, synced: bool, words: bool) -> Lyrics {
    let word = LyricWord {
        start_ms: 1,
        end_ms: 2,
        text: "a".into(),
    };
    Lyrics {
        lines: vec![LyricLine {
            text: "a".into(),
            words: if words { vec![word] } else { Vec::new() },
            ..LyricLine::default()
        }],
        synced,
        source: Some(source.into()),
    }
}

fn chosen(netease: Found, lrclib: Found, youtube: Found) -> Option<String> {
    choose(netease, lrclib, youtube).ok()?.source
}

#[test]
fn sources_are_ranked_by_their_timing_first() {
    let plain = |name| Ok(Some(lyrics(name, false, false)));
    let lines = |name| Ok(Some(lyrics(name, true, false)));
    let words = |name| Ok(Some(lyrics(name, true, true)));
    let name = |found: Option<String>| found.unwrap_or_default();
    assert_eq!(name(chosen(words("ne"), lines("lr"), lines("yt"))), "ne");
    assert_eq!(name(chosen(lines("ne"), lines("lr"), lines("yt"))), "lr");
    assert_eq!(name(chosen(lines("ne"), plain("lr"), lines("yt"))), "yt");
    assert_eq!(name(chosen(lines("ne"), plain("lr"), plain("yt"))), "ne");
    assert_eq!(name(chosen(Ok(None), plain("lr"), plain("yt"))), "yt");
    assert_eq!(name(chosen(Ok(None), plain("lr"), Ok(None))), "lr");
    assert_eq!(name(chosen(plain("ne"), Ok(None), plain("yt"))), "yt");
    assert_eq!(name(chosen(plain("ne"), plain("lr"), Ok(None))), "lr");
}

#[test]
fn a_failed_source_is_not_an_absent_text() {
    let failed = || Err(Error::Network("down".into()));
    assert_eq!(choose(Ok(None), Ok(None), Ok(None)), Err(Error::NotFound));
    assert_eq!(
        choose(failed(), Ok(None), Ok(None)),
        Err(failed().unwrap_err())
    );
    assert!(choose(failed(), Ok(Some(lyrics("lr", true, false))), failed()).is_ok());
}

fn track(id: &str, title: &str, artist: &str, seconds: u64) -> Track {
    Track {
        id: id.into(),
        title: title.into(),
        artists: vec![TrackArtist {
            id: None,
            name: artist.into(),
        }],
        duration_ms: seconds * 1000,
        ..Track::default()
    }
}

#[tokio::test]
#[ignore = "network"]
async fn finds_lyrics_live() {
    let tracks = [
        track("dQw4w9WgXcQ", "Never Gonna Give You Up", "Rick Astley", 213),
        track("sc:1", "Daft Punk - One More Time", "reuploads", 320),
        track("sc:2", "Кино - Группа крови (slowed)", "someone", 330),
        track("local:1", "Bohemian Rhapsody", "Queen", 354),
    ];
    for track in tracks {
        let wanted = Wanted::of(&track);
        let show = |name: &str, found: &Found| match found {
            Ok(Some(lyrics)) => println!(
                "  {name}: {:?}, quality {}, {} lines, first at {:?}",
                lyrics.source,
                lyrics.quality(),
                lyrics.lines.len(),
                lyrics.lines.first().map(|line| (line.start_ms, &line.text)),
            ),
            other => println!("  {name}: {other:?}"),
        };
        println!("{}", track.title);
        show("NetEase", &netease::find(&wanted).await);
        show("LRCLIB", &from_lrclib(&track).await);
        show("YouTube", &from_youtube(&track).await);
        let started = std::time::Instant::now();
        let found = find(&track).await;
        show("chosen", &found.map(Some));
        println!("  in {:?}", started.elapsed());
    }
}
