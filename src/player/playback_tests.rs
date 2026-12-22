//! Real playback into a buffer: nothing is opened on the machine's audio devices.

use std::{
    sync::{Arc, atomic::AtomicBool},
    time::{Duration, Instant},
};

use super::{
    audio::{
        decode::Decoder,
        dsp::{Chain, DspParams},
    },
    stream::{Prepared, now_ms},
};
use crate::{innertube, models::Track, runtime};

/// Decodes `seconds` of audio through the chain; returns the media time reached and the RMS.
fn listen(decoder: &mut Decoder, chain: &mut Chain, seconds: f64) -> (f64, f32) {
    let mut media = 0.0;
    let mut energy = 0.0;
    let mut count = 0usize;
    let (mut decoded, mut out) = (Vec::new(), Vec::new());
    while media < seconds {
        decoded.clear();
        out.clear();
        assert!(decoder.next(&mut decoded).expect("decodes"), "ended early");
        chain.process(&decoded, &mut out);
        media += out.len() as f64 * chain.seconds_per_frame();
        energy += out.iter().map(|f| f64::from(f[0] * f[0])).sum::<f64>();
        count += out.len();
    }
    (media, (energy / count as f64).sqrt() as f32)
}

#[test]
#[ignore = "network"]
fn streams_decodes_and_seeks_a_youtube_track() {
    let track = Track {
        id: "dQw4w9WgXcQ".into(),
        ..Track::default()
    };
    let stream = runtime::io(async { innertube::audio::resolve("dQw4w9WgXcQ").await });
    let stream = futures::executor::block_on(stream)
        .expect("runtime")
        .expect("resolves");
    let prepared = Prepared::from_stream(&track, stream, now_ms());
    println!("{:?}", prepared.meta);

    let cancel = Arc::new(AtomicBool::new(false));
    let started = Instant::now();
    let mut decoder = Decoder::open(prepared.input.clone(), cancel).expect("opens");
    println!(
        "opened in {:?}: {} Hz, {:.1} s",
        started.elapsed(),
        decoder.sample_rate,
        decoder.duration
    );
    assert!((decoder.duration - 212.0).abs() < 3.0);
    let mut chain = Chain::new(decoder.sample_rate, 48_000, DspParams::default());

    let (media, rms) = listen(&mut decoder, &mut chain, 5.0);
    println!("start: {media:.2} s, rms {rms:.4}");
    assert!(rms > 0.01);

    for target in [60.0, 190.0, 12.0] {
        let started = Instant::now();
        decoder.seek(target).expect("seeks");
        let (media, rms) = listen(&mut decoder, &mut chain, 3.0);
        println!(
            "seek {target}: +{media:.2} s, rms {rms:.4}, {:?}",
            started.elapsed()
        );
        assert!(rms > 0.01);
        assert!(started.elapsed() < Duration::from_secs(20));
    }

    // what is left after a seek matches the duration, so the seek landed on the target
    decoder.seek(200.0).expect("seeks");
    let (mut frames, mut decoded) = (0usize, Vec::new());
    while decoder.next(&mut decoded).expect("decodes") {
        frames += decoded.len();
        decoded.clear();
    }
    let left = frames as f64 / f64::from(decoder.sample_rate);
    println!("after 200 s: {left:.2} s left");
    assert!((left - (decoder.duration - 200.0)).abs() < 0.1);
}

/// A refusal opens the sign-in card and keeps the track; closing the card skips it, and the card
/// does not come back.
#[test]
#[ignore = "draws pictures"]
fn walk_refusal_offers_to_sign_in() {
    use gpui::AppContext as _;

    use crate::{
        innertube::Error, player::PlayerStatus, shell::AppFrame, snapshot::Snapshot,
        state::YoutubeAuth, theme::ThemeMode,
    };
    let mut shot = Snapshot::open(1200., 780., ThemeMode::Dark, |window, cx| {
        cx.new(|cx| AppFrame::new(window, cx))
    });
    let track = |id: &str| Track {
        id: id.into(),
        title: id.into(),
        ..Default::default()
    };
    let queue = vec![track("AAAAAAAAAAA"), track("BBBBBBBBBBB")];
    let refuse = |shot: &mut Snapshot| {
        shot.update(|_, cx| {
            crate::player::Player::global(cx).update(cx, |player, cx| {
                player.load_task = None;
                player.ask_to_sign_in(&Error::Refused("test".into()), cx)
            })
        })
    };
    let state = |shot: &mut Snapshot| {
        shot.update(|_, cx| {
            let player = crate::player::Player::global(cx);
            let state = &player.read(cx).core.state;
            let id = state.current_track().map(|track| track.id.clone());
            (id, state.status, YoutubeAuth::global(cx).read(cx).open)
        })
    };
    let set = |shot: &mut Snapshot, prompt: bool| {
        shot.update(|_, cx| {
            YoutubeAuth::global(cx).update(cx, |auth, cx| {
                let mut preferences = auth.preferences();
                preferences.prompt_sign_in = prompt;
                auth.set_preferences(preferences, cx);
            });
        });
    };
    shot.update(|_, cx| {
        crate::player::Player::global(cx).update(cx, |player, cx| {
            player.play_queue(queue, 0, None, None, cx);
        });
    });

    set(&mut shot, false);
    assert!(!refuse(&mut shot), "the listener does not want the card");
    set(&mut shot, true);
    assert!(refuse(&mut shot));
    shot.settle(std::time::Duration::from_millis(600));
    let first = Some("AAAAAAAAAAA".to_owned());
    assert_eq!(state(&mut shot), (first, PlayerStatus::Paused, true));
    println!("{}", shot.save("refusal-sign-in").display());

    shot.update(|_, cx| YoutubeAuth::global(cx).update(cx, |auth, cx| auth.dismiss(cx)));
    let (id, _, open) = state(&mut shot);
    assert_eq!((id.as_deref(), open), (Some("BBBBBBBBBBB"), false));
    assert!(!refuse(&mut shot), "asked once per run");
}
