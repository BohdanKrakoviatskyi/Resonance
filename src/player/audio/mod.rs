//! The decode thread: symphonia, the effects chain and cpal. The UI talks to it through
//! [`Engine`]; it answers with [`EngineEvent`]s.

pub mod buffer;
pub mod decode;
pub mod dsp;
pub mod hls;
mod opus;
pub mod output;
mod reverb;

use std::{
    collections::VecDeque,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    thread,
    time::{Duration, Instant},
};

use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use parking_lot::Mutex;

use decode::{Decoder, Input};
use dsp::{Chain, DspParams};
use output::{Output, Ring};

const RING_SECONDS: f32 = 0.25;
/// Buffered before a load counts as started.
const READY_SECONDS: f32 = 0.12;
const IDLE_SUSPEND: Duration = Duration::from_secs(3);

/// What the thread reports; `load` is the number given to [`Engine::load`].
#[derive(Debug)]
pub enum EngineEvent {
    Ready { load: u64, duration_ms: u64 },
    Ended { load: u64 },
    Failed { load: u64, message: String },
    OutputFailed { load: u64, message: String },
}

enum Command {
    Load {
        load: u64,
        input: Input,
        start: f64,
        cancel: Arc<AtomicBool>,
    },
    Seek(f64),
    Stop,
    Params(DspParams),
    Device(String),
}

/// The media time at the end of a pushed block.
struct Marker {
    end_frame: u64,
    end_seconds: f64,
    seconds_per_frame: f64,
}

#[derive(Default)]
struct Shared {
    ring: Mutex<Option<Arc<Ring>>>,
    markers: Mutex<VecDeque<Marker>>,
    /// Position while no block of the current jump has been pushed.
    fallback_ms: AtomicU64,
    playing: AtomicBool,
    volume: Mutex<f32>,
    sample_rate: AtomicU64,
}

/// The UI thread's handle.
pub struct Engine {
    commands: Sender<Command>,
    shared: Arc<Shared>,
    cancel: Arc<AtomicBool>,
}

impl Engine {
    pub fn start(device: String) -> (Self, UnboundedReceiver<EngineEvent>) {
        let (commands, inbox) = mpsc::channel();
        let (events, outbox) = unbounded();
        let shared = Arc::new(Shared {
            volume: Mutex::new(1.0),
            ..Shared::default()
        });
        let for_worker = shared.clone();
        // built inside the thread: the cpal stream it will own is not `Send`
        let spawned = thread::Builder::new()
            .name("resonance-audio".into())
            .spawn(move || {
                Worker {
                    shared: for_worker,
                    events,
                    device,
                    params: DspParams::default(),
                    output: None,
                    current: None,
                    idle_since: None,
                }
                .run(inbox)
            });
        if let Err(error) = spawned {
            log::error!("audio thread: {error}");
        }
        (
            Self {
                commands,
                shared,
                cancel: Arc::default(),
            },
            outbox,
        )
    }

    fn send(&self, command: Command) {
        if self.commands.send(command).is_err() {
            log::error!("the audio thread is gone");
        }
    }

    /// Silences what is queued at once and forgets its positions.
    fn jump(&self, seconds: f64) {
        self.shared.markers.lock().clear();
        self.shared
            .fallback_ms
            .store((seconds * 1000.0) as u64, Ordering::Release);
        if let Some(ring) = self.shared.ring.lock().as_ref() {
            ring.flush();
        }
    }

    pub fn load(&mut self, load: u64, input: Input, start_ms: u64) {
        self.cancel.store(true, Ordering::Relaxed);
        self.cancel = Arc::default();
        let start = start_ms as f64 / 1000.0;
        self.jump(start);
        self.send(Command::Load {
            load,
            input,
            start,
            cancel: self.cancel.clone(),
        });
    }

    pub fn stop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.set_playing(false);
        self.jump(0.0);
        self.send(Command::Stop);
    }

    pub fn seek(&self, ms: u64) {
        let seconds = ms as f64 / 1000.0;
        self.jump(seconds);
        self.send(Command::Seek(seconds));
    }

    pub fn set_playing(&self, playing: bool) {
        self.shared.playing.store(playing, Ordering::Release);
        if let Some(ring) = self.shared.ring.lock().as_ref() {
            ring.playing.store(playing, Ordering::Relaxed);
        }
    }

    pub fn set_volume(&self, volume: f32) {
        *self.shared.volume.lock() = volume;
        if let Some(ring) = self.shared.ring.lock().as_ref() {
            ring.set_volume(volume);
        }
    }

    pub fn set_params(&self, params: DspParams) {
        self.send(Command::Params(params));
    }

    pub fn set_device(&self, device: String) {
        self.send(Command::Device(device));
    }

    /// The media time of the frame being heard.
    pub fn position_ms(&self) -> u64 {
        let played = self.shared.ring.lock().as_ref().map(|r| r.played());
        let fallback = self.shared.fallback_ms.load(Ordering::Acquire);
        let mut markers = self.shared.markers.lock();
        let Some(played) = played else {
            return fallback;
        };
        while markers.len() > 1 && markers.front().is_some_and(|m| m.end_frame < played) {
            markers.pop_front();
        }
        markers.front().map_or(fallback, |marker| {
            let behind = marker.end_frame.saturating_sub(played) as f64;
            ((marker.end_seconds - behind * marker.seconds_per_frame).max(0.0) * 1000.0) as u64
        })
    }

    /// True when the device has run out of decoded audio.
    pub fn starved(&self) -> bool {
        self.shared
            .ring
            .lock()
            .as_ref()
            .is_none_or(|r| r.queued() == 0)
    }

    /// The device rate, once a device has been opened.
    pub fn sample_rate(&self) -> Option<u32> {
        Some(self.shared.sample_rate.load(Ordering::Relaxed) as u32).filter(|r| *r > 0)
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

struct Current {
    load: u64,
    input: Input,
    cancel: Arc<AtomicBool>,
    decoder: Decoder,
    chain: Chain,
    decoded: Vec<[f32; 2]>,
    pending: Vec<[f32; 2]>,
    sent: usize,
    /// Media time at the end of `pending`.
    seconds: f64,
    pushed: u64,
    ready: bool,
    eof: bool,
    ended: bool,
}

struct Worker {
    shared: Arc<Shared>,
    events: UnboundedSender<EngineEvent>,
    device: String,
    params: DspParams,
    output: Option<(Output, Arc<Ring>)>,
    current: Option<Current>,
    idle_since: Option<Instant>,
}

impl Worker {
    fn run(mut self, inbox: Receiver<Command>) {
        loop {
            let wait = if self.has_work() {
                Duration::ZERO
            } else if self.current.is_some() {
                Duration::from_millis(10)
            } else {
                Duration::from_millis(500)
            };
            match inbox.recv_timeout(wait) {
                Ok(command) => {
                    self.handle(command);
                    continue;
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            self.watch_output();
            self.pump();
        }
    }

    fn has_work(&self) -> bool {
        let Some(current) = &self.current else {
            return false;
        };
        let Some((_, ring)) = &self.output else {
            return false;
        };
        let room = ring.queued() < (RING_SECONDS * self.sample_rate() as f32 * 0.9) as u64;
        room && (!current.eof || current.sent < current.pending.len())
    }

    fn sample_rate(&self) -> u32 {
        self.output.as_ref().map_or(48_000, |(o, _)| o.sample_rate)
    }

    fn open_output(&mut self) -> anyhow::Result<()> {
        if self.output.is_some() {
            return Ok(());
        }
        let shared = self.shared.clone();
        let mut opened = None;
        let output = output::open(&self.device, |rate| {
            let ring = Ring::new((RING_SECONDS * rate as f32) as usize);
            ring.set_volume(*shared.volume.lock());
            ring.playing
                .store(shared.playing.load(Ordering::Acquire), Ordering::Relaxed);
            opened = Some(ring.clone());
            ring
        })?;
        let ring = opened.ok_or_else(|| anyhow::anyhow!("no audio ring"))?;
        self.shared
            .sample_rate
            .store(u64::from(output.sample_rate), Ordering::Relaxed);
        self.shared.markers.lock().clear();
        *self.shared.ring.lock() = Some(ring.clone());
        self.output = Some((output, ring));
        Ok(())
    }

    fn close_output(&mut self) {
        *self.shared.ring.lock() = None;
        self.shared.markers.lock().clear();
        self.output = None;
    }

    fn fail(&mut self, load: u64, message: String) {
        self.current = None;
        let _ = self
            .events
            .unbounded_send(EngineEvent::Failed { load, message });
    }

    fn output_failed(&mut self, load: u64, message: String) {
        self.current = None;
        let _ = self
            .events
            .unbounded_send(EngineEvent::OutputFailed { load, message });
    }

    fn start(&mut self, load: u64, input: Input, start: f64, cancel: Arc<AtomicBool>) {
        self.current = None;
        if let Err(error) = self.open_output() {
            return self.output_failed(load, error.to_string());
        }
        let opened = Decoder::open(input.clone(), cancel.clone()).and_then(|mut decoder| {
            if start > 0.0 {
                decoder.seek(start)?;
            }
            Ok(decoder)
        });
        let decoder = match opened {
            Ok(decoder) => decoder,
            Err(_) if cancel.load(Ordering::Relaxed) => return,
            Err(error) => return self.fail(load, error.to_string()),
        };
        let chain = Chain::new(decoder.sample_rate, self.sample_rate(), self.params.clone());
        if let Some((_, ring)) = &self.output {
            ring.flush();
        }
        self.shared.markers.lock().clear();
        self.current = Some(Current {
            load,
            input,
            cancel,
            decoder,
            chain,
            decoded: Vec::new(),
            pending: Vec::new(),
            sent: 0,
            seconds: start,
            pushed: 0,
            ready: false,
            eof: false,
            ended: false,
        });
    }

    /// Restarts the current track at `seconds` with a fresh chain.
    fn restart(&mut self, seconds: f64) {
        if let Some(c) = self.current.take() {
            let was_ready = c.ready;
            self.start(c.load, c.input, seconds, c.cancel);
            if let Some(current) = &mut self.current {
                current.ready = was_ready;
            }
        }
    }

    fn handle(&mut self, command: Command) {
        match command {
            Command::Load {
                load,
                input,
                start,
                cancel,
            } => {
                if !cancel.load(Ordering::Relaxed) {
                    self.start(load, input, start, cancel);
                }
            }
            Command::Seek(seconds) => {
                let Some(current) = &mut self.current else {
                    return;
                };
                if let Err(error) = current.decoder.seek(seconds) {
                    let load = current.load;
                    return self.fail(load, error.to_string());
                }
                current.chain = Chain::new(
                    current.decoder.sample_rate,
                    current.chain.output_rate(),
                    self.params.clone(),
                );
                current.pending.clear();
                current.sent = 0;
                current.seconds = seconds;
                current.pushed = 0;
                current.eof = false;
                current.ended = false;
                if let Some((_, ring)) = &self.output {
                    ring.flush();
                }
                self.shared.markers.lock().clear();
            }
            Command::Stop => self.current = None,
            Command::Params(params) => {
                self.params = params.clone();
                if let Some(current) = &mut self.current {
                    current.chain.set_params(params);
                }
            }
            Command::Device(device) => {
                self.device = device;
                if self.output.is_some() {
                    let seconds = self.position_seconds();
                    self.close_output();
                    self.shared
                        .fallback_ms
                        .store((seconds * 1000.0) as u64, Ordering::Release);
                    self.restart(seconds);
                }
            }
        }
    }

    fn position_seconds(&self) -> f64 {
        let Some((_, ring)) = &self.output else {
            return 0.0;
        };
        let played = ring.played();
        let markers = self.shared.markers.lock();
        markers
            .iter()
            .find(|m| m.end_frame >= played)
            .map(|m| m.end_seconds - (m.end_frame - played) as f64 * m.seconds_per_frame)
            .unwrap_or(self.shared.fallback_ms.load(Ordering::Acquire) as f64 / 1000.0)
            .max(0.0)
    }

    /// Releases an idle device and reopens a broken one.
    fn watch_output(&mut self) {
        let Some((output, ring)) = &mut self.output else {
            return;
        };
        if ring.broken.load(Ordering::Relaxed) {
            let seconds = self.position_seconds();
            self.close_output();
            self.restart(seconds);
            return;
        }
        if self.shared.playing.load(Ordering::Acquire) {
            self.idle_since = None;
            output.set_running(true);
        } else if self.idle_since.get_or_insert_with(Instant::now).elapsed() > IDLE_SUSPEND {
            output.set_running(false);
        }
    }

    fn pump(&mut self) {
        if !self.has_work() && !self.current.as_ref().is_some_and(|c| c.eof) {
            return;
        }
        let sample_rate = self.sample_rate();
        let Some((_, ring)) = &self.output else {
            return;
        };
        let Some(current) = &mut self.current else {
            return;
        };
        if current.sent >= current.pending.len() && !current.eof {
            current.decoded.clear();
            match current.decoder.next(&mut current.decoded) {
                Ok(true) => {}
                Ok(false) => current.eof = true,
                Err(_) if current.cancel.load(Ordering::Relaxed) => return,
                Err(error) => {
                    let load = current.load;
                    return self.fail(load, error.to_string());
                }
            }
            current.pending.clear();
            current.sent = 0;
            current
                .chain
                .process(&current.decoded, &mut current.pending);
            current.seconds += current.pending.len() as f64 * current.chain.seconds_per_frame();
        }
        let count = ring.push(&current.pending[current.sent..]);
        if count > 0 {
            current.sent += count;
            current.pushed += count as u64;
            let left = (current.pending.len() - current.sent) as f64;
            let seconds_per_frame = current.chain.seconds_per_frame();
            self.shared.markers.lock().push_back(Marker {
                end_frame: ring.head(),
                end_seconds: current.seconds - left * seconds_per_frame,
                seconds_per_frame,
            });
        }
        let drained = current.eof && current.sent >= current.pending.len();
        if !current.ready
            && (drained || current.pushed as f32 >= READY_SECONDS * sample_rate as f32)
        {
            current.ready = true;
            let _ = self.events.unbounded_send(EngineEvent::Ready {
                load: current.load,
                duration_ms: (current.decoder.duration * 1000.0) as u64,
            });
        }
        if drained && !current.ended && ring.queued() == 0 {
            current.ended = true;
            let _ = self
                .events
                .unbounded_send(EngineEvent::Ended { load: current.load });
        }
    }
}

#[cfg(test)]
#[path = "engine_tests.rs"]
mod tests;
