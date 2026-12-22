//! The ring between the decode thread and the cpal callback, the callback itself and the
//! output devices (`audioOutput.ts`).

use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
};

use cpal::{
    Device, FromSample, SampleFormat, SizedSample, Stream, StreamConfig,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};

use crate::player::state::SYSTEM_DEFAULT_DEVICE_ID;

/// Lock-free state of one producer (decode thread) and one consumer (callback).
pub struct Ring {
    frames: Box<[[AtomicU32; 2]]>,
    /// Frames ever written and read.
    head: AtomicU64,
    tail: AtomicU64,
    /// Everything before this frame is stale and gets faded away.
    flush_to: AtomicU64,
    pub playing: AtomicBool,
    volume: AtomicU32,
    /// The device stopped with an error.
    pub broken: AtomicBool,
}

impl Ring {
    pub fn new(capacity: usize) -> Arc<Self> {
        Arc::new(Self {
            frames: (0..capacity).map(|_| Default::default()).collect(),
            head: AtomicU64::new(0),
            tail: AtomicU64::new(0),
            flush_to: AtomicU64::new(0),
            playing: AtomicBool::new(false),
            volume: AtomicU32::new(1f32.to_bits()),
            broken: AtomicBool::new(false),
        })
    }

    pub fn set_volume(&self, volume: f32) {
        self.volume
            .store(volume.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }

    pub fn head(&self) -> u64 {
        self.head.load(Ordering::Acquire)
    }

    /// The next frame to be heard.
    pub fn played(&self) -> u64 {
        self.tail
            .load(Ordering::Acquire)
            .max(self.flush_to.load(Ordering::Acquire))
    }

    pub fn queued(&self) -> u64 {
        self.head().saturating_sub(self.played())
    }

    /// Returns how many frames fitted.
    pub fn push(&self, frames: &[[f32; 2]]) -> usize {
        let head = self.head.load(Ordering::Relaxed);
        let used = head - self.tail.load(Ordering::Acquire);
        let count = frames.len().min(self.frames.len() - used as usize);
        for (i, frame) in frames[..count].iter().enumerate() {
            let slot = &self.frames[(head as usize + i) % self.frames.len()];
            slot[0].store(frame[0].to_bits(), Ordering::Relaxed);
            slot[1].store(frame[1].to_bits(), Ordering::Relaxed);
        }
        self.head.store(head + count as u64, Ordering::Release);
        count
    }

    /// Drops what is queued.
    pub fn flush(&self) {
        self.flush_to.store(self.head(), Ordering::Release);
    }
}

/// The callback's side: fades for pause, resume and jumps, then the volume.
pub struct Render {
    ring: Arc<Ring>,
    fade: f32,
    volume: f32,
    quick: bool,
    fade_step: f32,
    quick_step: f32,
    volume_step: f32,
}

impl Render {
    pub fn new(ring: Arc<Ring>, sample_rate: u32) -> Self {
        let per_second = sample_rate as f32;
        Self {
            ring,
            fade: 0.0,
            volume: 0.0,
            quick: false,
            fade_step: 1.0 / (0.18 * per_second),
            quick_step: 1.0 / (0.015 * per_second),
            volume_step: 1.0 / (0.01 * per_second),
        }
    }

    /// Fills interleaved output. Never blocks or allocates.
    pub fn fill<T: SizedSample + FromSample<f32>>(&mut self, out: &mut [T], channels: usize) {
        let ring = &*self.ring;
        let playing = ring.playing.load(Ordering::Relaxed);
        let target_volume = f32::from_bits(ring.volume.load(Ordering::Relaxed));
        let flush_to = ring.flush_to.load(Ordering::Acquire);
        let head = ring.head.load(Ordering::Acquire);
        let mut tail = ring.tail.load(Ordering::Relaxed);
        for output in out.chunks_mut(channels.max(1)) {
            let flushing = tail < flush_to;
            if flushing && self.fade <= 0.0 {
                tail = flush_to;
                self.quick = true;
            }
            let flushing = tail < flush_to;
            let step = if flushing || self.quick {
                self.quick_step
            } else {
                self.fade_step
            };
            if playing && !flushing {
                self.fade = (self.fade + step).min(1.0);
                if self.fade >= 1.0 {
                    self.quick = false;
                }
            } else {
                self.fade = (self.fade - step).max(0.0);
            }
            self.volume += (target_volume - self.volume) * self.volume_step.min(1.0);
            let mut frame = [0.0f32; 2];
            if (playing || self.fade > 0.0) && tail < head {
                let slot = &ring.frames[tail as usize % ring.frames.len()];
                let gain = (0.5 - 0.5 * (std::f32::consts::PI * self.fade).cos()) * self.volume;
                frame = [
                    f32::from_bits(slot[0].load(Ordering::Relaxed)) * gain,
                    f32::from_bits(slot[1].load(Ordering::Relaxed)) * gain,
                ];
                tail += 1;
            } else if flushing {
                tail = flush_to;
            }
            if let [mono] = output {
                *mono = T::from_sample((frame[0] + frame[1]) * 0.5);
                continue;
            }
            for (channel, sample) in output.iter_mut().enumerate() {
                *sample =
                    T::from_sample(frame.get(channel).copied().unwrap_or(0.0).clamp(-1.0, 1.0));
            }
        }
        ring.tail.store(tail, Ordering::Release);
    }
}

/// One selectable output.
#[derive(Clone, Debug, PartialEq)]
pub struct OutputDevice {
    /// The device name: cpal has no other stable id.
    pub id: String,
    pub label: String,
    pub is_system_default: bool,
}

/// The outputs present and which one the system uses.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OutputSnapshot {
    pub default_label: Option<String>,
    pub devices: Vec<OutputDevice>,
}

pub fn list_output_devices() -> OutputSnapshot {
    let host = cpal::default_host();
    let default_label = host.default_output_device().and_then(|d| d.name().ok());
    let mut devices: Vec<OutputDevice> = Vec::new();
    for name in host
        .output_devices()
        .into_iter()
        .flatten()
        .filter_map(|d| d.name().ok())
    {
        if devices.iter().all(|d| d.id != name) {
            devices.push(OutputDevice {
                is_system_default: default_label.as_ref() == Some(&name),
                label: name.clone(),
                id: name,
            });
        }
    }
    OutputSnapshot {
        default_label,
        devices,
    }
}

/// What a device list change means for the selected output.
#[derive(Debug, Default, PartialEq)]
pub struct OutputChange {
    pub should_pause: bool,
    pub fallback_to_default: bool,
}

pub fn evaluate_output_change(
    previous: Option<&OutputSnapshot>,
    next: &OutputSnapshot,
    selected: &str,
) -> OutputChange {
    let Some(previous) = previous else {
        return OutputChange::default();
    };
    if !selected.is_empty() && selected != SYSTEM_DEFAULT_DEVICE_ID {
        let gone = next.devices.iter().all(|d| d.id != selected);
        return OutputChange {
            should_pause: gone,
            fallback_to_default: gone,
        };
    }
    OutputChange {
        should_pause: previous.default_label.is_some()
            && previous.default_label != next.default_label,
        fallback_to_default: false,
    }
}

fn find_device(id: &str) -> Option<Device> {
    let host = cpal::default_host();
    if id != SYSTEM_DEFAULT_DEVICE_ID {
        let named = host
            .output_devices()
            .into_iter()
            .flatten()
            .find(|d| d.name().is_ok_and(|n| n == id));
        if named.is_some() {
            return named;
        }
    }
    host.default_output_device()
}

fn build<T: SizedSample + FromSample<f32>>(
    device: &Device,
    config: &StreamConfig,
    ring: Arc<Ring>,
) -> anyhow::Result<Stream> {
    let channels = usize::from(config.channels);
    let mut render = Render::new(ring.clone(), config.sample_rate.0);
    Ok(device.build_output_stream(
        config,
        move |out: &mut [T], _| render.fill(out, channels),
        move |error| {
            log::warn!("audio output: {error}");
            ring.broken.store(true, Ordering::Relaxed);
        },
        None,
    )?)
}

/// A device id that opens no device: tests drain the ring themselves.
#[cfg(test)]
pub const TEST_SINK: &str = "test-sink";

/// An open device with its ring. Lives on the decode thread: a cpal stream is not `Send`.
pub struct Output {
    /// `None` only for the silent sink of the tests.
    stream: Option<Stream>,
    pub sample_rate: u32,
    pub running: bool,
}

/// Opens the device and hands back the ring it plays from.
pub fn open(id: &str, ring_for: impl FnOnce(u32) -> Arc<Ring>) -> anyhow::Result<Output> {
    #[cfg(test)]
    if id == TEST_SINK {
        ring_for(48_000);
        return Ok(Output {
            stream: None,
            sample_rate: 48_000,
            running: true,
        });
    }
    let device = find_device(id).ok_or_else(|| anyhow::anyhow!("no audio output device"))?;
    let supported = device.default_output_config()?;
    let config = supported.config();
    let ring = ring_for(config.sample_rate.0);
    let stream = match supported.sample_format() {
        SampleFormat::F32 => build::<f32>(&device, &config, ring)?,
        SampleFormat::I16 => build::<i16>(&device, &config, ring)?,
        SampleFormat::U16 => build::<u16>(&device, &config, ring)?,
        SampleFormat::I32 => build::<i32>(&device, &config, ring)?,
        other => anyhow::bail!("unsupported sample format {other}"),
    };
    let mut output = Output {
        stream: Some(stream),
        sample_rate: config.sample_rate.0,
        running: false,
    };
    output.set_running(true);
    Ok(output)
}

impl Output {
    /// Releases the device while nothing plays.
    pub fn set_running(&mut self, running: bool) {
        if self.running == running {
            return;
        }
        let result = match &self.stream {
            Some(stream) if running => stream.play().map_err(anyhow::Error::from),
            Some(stream) => stream.pause().map_err(anyhow::Error::from),
            None => Ok(()),
        };
        match result {
            Ok(()) => self.running = running,
            Err(error) => log::warn!("audio output: {error}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot(default: &str, names: &[&str]) -> OutputSnapshot {
        OutputSnapshot {
            default_label: Some(default.into()),
            devices: names
                .iter()
                .map(|n| OutputDevice {
                    id: (*n).into(),
                    label: (*n).into(),
                    is_system_default: *n == default,
                })
                .collect(),
        }
    }

    #[test]
    fn only_real_output_changes_pause() {
        let before = snapshot("Speakers", &["Speakers", "Headset"]);
        let unrelated = evaluate_output_change(Some(&before), &before, "default");
        assert_eq!(unrelated, OutputChange::default());
        let switched = snapshot("Headset", &["Speakers", "Headset"]);
        assert!(evaluate_output_change(Some(&before), &switched, "default").should_pause);
        assert!(!evaluate_output_change(Some(&before), &switched, "Speakers").should_pause);
        let unplugged = snapshot("Speakers", &["Speakers"]);
        let change = evaluate_output_change(Some(&before), &unplugged, "Headset");
        assert!(change.should_pause && change.fallback_to_default);
        assert_eq!(
            evaluate_output_change(None, &unplugged, "Headset"),
            OutputChange::default()
        );
    }

    #[test]
    fn the_callback_fades_in_freezes_on_pause_and_jumps_on_flush() {
        let ring = Ring::new(48_000);
        let mut render = Render::new(ring.clone(), 48_000);
        assert_eq!(ring.push(&vec![[0.5, 0.5]; 40_000]), 40_000);
        let mut out = vec![0.0f32; 2 * 4800];
        render.fill(&mut out, 2);
        assert_eq!(ring.played(), 0);
        ring.playing.store(true, Ordering::Relaxed);
        render.fill(&mut out, 2);
        render.fill(&mut out, 2);
        assert!(out[0] > 0.2 && out[out.len() - 1] > 0.49);
        ring.playing.store(false, Ordering::Relaxed);
        render.fill(&mut out, 2);
        render.fill(&mut out, 2);
        let frozen = ring.played();
        render.fill(&mut out, 2);
        assert_eq!(ring.played(), frozen);
        assert!(out.iter().all(|s| *s == 0.0));
        ring.flush();
        render.fill(&mut out, 2);
        assert_eq!(ring.played(), 40_000);
        assert_eq!(ring.queued(), 0);
        assert_eq!(ring.push(&vec![[0.1, 0.1]; 100]), 100);
    }
}
