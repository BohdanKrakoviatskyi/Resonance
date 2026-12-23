//! The decode thread against a sink that the test drains: no audio device is opened.

use std::{
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};

use futures::channel::mpsc::UnboundedReceiver;

use super::{
    Engine, EngineEvent,
    decode::Input,
    output::{Render, TEST_SINK},
};

/// A 2 s stereo 44.1 kHz square wave as a wav file.
fn wav() -> PathBuf {
    let frames = 88_200u32;
    let mut bytes = b"RIFF".to_vec();
    bytes.extend((36 + frames * 4).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16u32.to_le_bytes());
    for half in [1u16, 2] {
        bytes.extend(half.to_le_bytes());
    }
    bytes.extend(44_100u32.to_le_bytes());
    bytes.extend((44_100u32 * 4).to_le_bytes());
    for half in [4u16, 16] {
        bytes.extend(half.to_le_bytes());
    }
    bytes.extend(b"data");
    bytes.extend((frames * 4).to_le_bytes());
    for i in 0..frames {
        let sample: i16 = if (i / 50) % 2 == 0 { 8000 } else { -8000 };
        bytes.extend(sample.to_le_bytes());
        bytes.extend(sample.to_le_bytes());
    }
    let path = std::env::temp_dir().join(format!("resonance-engine-test-{}.wav", std::process::id()));
    std::fs::write(&path, bytes).expect("writes the fixture");
    path
}

/// Consumes about 10 ms of audio; returns the loudest sample.
fn drain(engine: &Engine, render: &mut Option<Render>) -> f32 {
    let mut out = [0.0f32; 960];
    if let Some(ring) = engine.shared.ring.lock().clone() {
        render
            .get_or_insert_with(|| Render::new(ring, 48_000))
            .fill(&mut out, 2);
    }
    thread::sleep(Duration::from_millis(1));
    out.iter().fold(0.0, |max, s| max.max(s.abs()))
}

fn wait_for(
    engine: &Engine,
    events: &mut UnboundedReceiver<EngineEvent>,
    render: &mut Option<Render>,
    loudest: &mut f32,
) -> EngineEvent {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if let Ok(event) = events.try_recv() {
            return event;
        }
        assert!(Instant::now() < deadline, "no event from the engine");
        *loudest = loudest.max(drain(engine, render));
    }
}

#[test]
fn loads_plays_seeks_pauses_and_ends() {
    let path = wav();
    let (mut engine, mut events) = Engine::start(TEST_SINK.to_owned());
    let (mut render, mut loudest) = (None, 0.0);
    engine.load(1, Input::File(path.clone()), 500);
    engine.set_playing(true);
    let ready = wait_for(&engine, &mut events, &mut render, &mut loudest);
    assert!(
        matches!(
            ready,
            EngineEvent::Ready {
                load: 1,
                duration_ms: 2000
            }
        ),
        "{ready:?}"
    );
    for _ in 0..30 {
        loudest = loudest.max(drain(&engine, &mut render));
    }
    let position = engine.position_ms();
    assert!(
        loudest > 0.2 && (600..1200).contains(&position),
        "{loudest} at {position}"
    );

    engine.set_playing(false);
    for _ in 0..40 {
        drain(&engine, &mut render);
    }
    let paused = engine.position_ms();
    for _ in 0..20 {
        drain(&engine, &mut render);
    }
    assert_eq!(engine.position_ms(), paused);

    engine.seek(1500);
    assert_eq!(engine.position_ms(), 1500);
    engine.set_playing(true);
    let ended = wait_for(&engine, &mut events, &mut render, &mut loudest);
    assert!(matches!(ended, EngineEvent::Ended { load: 1 }), "{ended:?}");
    assert!(
        (1950..=2000).contains(&engine.position_ms()),
        "{}",
        engine.position_ms()
    );

    engine.load(2, Input::File(path.with_extension("missing")), 0);
    let failed = wait_for(&engine, &mut events, &mut render, &mut loudest);
    assert!(
        matches!(failed, EngineEvent::Failed { load: 2, .. }),
        "{failed:?}"
    );

    engine.stop();
    assert_eq!(engine.position_ms(), 0);
    let _ = std::fs::remove_file(path);
}
