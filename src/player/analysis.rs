//! A track as plain samples, for speech recognition.

use std::{
    f32::consts::PI,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use super::{
    audio::{
        buffer::HttpSource,
        decode::{Decoder, Input},
        hls::HlsSource,
    },
    hooks,
};
use crate::{
    innertube::{Error, Result},
    models::Track,
    soundcloud::media,
    sources::{self, Audio},
};

pub const SAMPLE_RATE: u32 = 16_000;
/// Longer tracks are mixes; only their beginning is read.
pub const LONGEST_SECONDS: usize = 600;

/// The file of a track that is on this computer. Called on the UI thread.
pub fn file_of(track: &Track) -> Option<PathBuf> {
    if track.is_local() {
        hooks::local_file(&track.id)
    } else {
        hooks::cached_file(&track.id)
    }
}

/// Stops the decoder when the future that waits for it is dropped.
struct CancelOnDrop(Arc<AtomicBool>);

impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// The first ten minutes of a track, 16 kHz mono. Runs inside [`crate::runtime::io`].
pub async fn samples(track: Track, file: Option<PathBuf>) -> Result<Vec<f32>> {
    let input = match file {
        Some(path) => Input::File(path),
        None if track.is_local() => return Err(Error::NotFound),
        None => stream(&track.id).await?,
    };
    let cancel = CancelOnDrop(Arc::default());
    let stop = cancel.0.clone();
    let decoded = tokio::task::spawn_blocking(move || decode(input, stop)).await;
    drop(cancel);
    decoded.map_err(|error| Error::Unplayable(error.to_string()))?
}

/// The stream without the cache of played tracks behind it.
async fn stream(track_id: &str) -> Result<Input> {
    Ok(match sources::resolve(track_id).await? {
        Audio::Youtube(stream) => Input::Http(Arc::new(HttpSource::start_youtube(
            track_id.to_owned(),
            stream,
            None,
        ))),
        Audio::SoundCloud(stream) if stream.preview => {
            return Err(Error::Unplayable(
                "SoundCloud offers only a preview of this track".into(),
            ));
        }
        Audio::SoundCloud(stream) => match stream.body {
            media::Body::File { url, length } => {
                Input::Http(Arc::new(HttpSource::start(url, length, None)))
            }
            media::Body::Hls(segments) => {
                Input::Hls(Arc::new(HlsSource::start(segments, None, media::fetch)))
            }
        },
    })
}

fn decode(input: Input, cancel: Arc<AtomicBool>) -> Result<Vec<f32>> {
    let failed = |error: symphonia::core::errors::Error| {
        input
            .error()
            .unwrap_or_else(|| Error::Unplayable(error.to_string()))
    };
    let mut decoder = Decoder::open(input.clone(), cancel.clone()).map_err(failed)?;
    let mut resampler: Option<Resampler> = None;
    let mut frames = Vec::new();
    let mut out = Vec::new();
    let longest = LONGEST_SECONDS * SAMPLE_RATE as usize;
    while out.len() < longest && !cancel.load(Ordering::Relaxed) {
        frames.clear();
        if !decoder.next(&mut frames).map_err(failed)? {
            break;
        }
        // the rate is certain once a packet is decoded
        resampler
            .get_or_insert_with(|| Resampler::new(decoder.sample_rate))
            .push(frames.iter().map(|[l, r]| (l + r) / 2.), &mut out);
    }
    if let Some(error) = input.error() {
        return Err(error);
    }
    if let Some(mut resampler) = resampler {
        resampler.finish(&mut out);
    }
    out.truncate(longest);
    out.shrink_to_fit();
    Ok(out)
}

/// Zero crossings of the filter on each side.
const LOBES: f64 = 12.;

/// Converts to [`SAMPLE_RATE`] through a windowed sinc, so that cymbals do not fold into speech.
struct Resampler {
    /// Input samples per output sample.
    step: f64,
    /// How many input samples the filter reaches to each side.
    reach: usize,
    /// Relative to the input rate.
    cutoff: f64,
    held: Vec<f32>,
    /// The position of the next output sample in `held`.
    at: f64,
}

impl Resampler {
    fn new(rate: u32) -> Self {
        let step = f64::from(rate) / f64::from(SAMPLE_RATE);
        let cutoff = (1. / step).min(1.);
        let reach = (LOBES / cutoff).ceil() as usize;
        Self {
            step,
            reach,
            cutoff,
            // silence before the first sample
            held: vec![0.; reach],
            at: reach as f64,
        }
    }

    fn push(&mut self, samples: impl Iterator<Item = f32>, out: &mut Vec<f32>) {
        self.held.extend(samples);
        while self.at as usize + self.reach + 1 < self.held.len() {
            out.push(self.sample());
            self.at += self.step;
        }
        let done = (self.at as usize).saturating_sub(self.reach);
        self.held.drain(..done);
        self.at -= done as f64;
    }

    /// Gives out what still waits for input after it.
    fn finish(&mut self, out: &mut Vec<f32>) {
        let silence = std::iter::repeat_n(0., self.reach + 1);
        self.push(silence, out);
    }

    fn sample(&self) -> f32 {
        let center = self.at as usize;
        let from = center + 1 - self.reach;
        let (mut sum, mut weights) = (0., 0.);
        for (index, sample) in self.held[from..center + self.reach + 1].iter().enumerate() {
            let distance = ((from + index) as f64 - self.at) as f32;
            let turn = PI * distance * self.cutoff as f32;
            let sinc = if turn.abs() < 1e-6 {
                1.
            } else {
                turn.sin() / turn
            };
            let window = 0.5 + 0.5 * (PI * distance / (self.reach + 1) as f32).cos();
            sum += sample * sinc * window;
            weights += sinc * window;
        }
        sum / weights
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resampled(rate: u32, frequency: f32) -> Vec<f32> {
        let input: Vec<f32> = (0..rate)
            .map(|i| (2. * PI * frequency * i as f32 / rate as f32).sin())
            .collect();
        let mut resampler = Resampler::new(rate);
        let mut out = Vec::new();
        for chunk in input.chunks(1024) {
            resampler.push(chunk.iter().copied(), &mut out);
        }
        resampler.finish(&mut out);
        out
    }

    #[test]
    fn speech_passes_and_what_16_khz_cannot_hold_does_not() {
        let loudest = |samples: &[f32]| {
            samples[800..15_000]
                .iter()
                .fold(0_f32, |a, b| a.max(b.abs()))
        };
        for rate in [44_100, 48_000, 22_050] {
            let low = resampled(rate, 440.);
            assert!(low.len().abs_diff(16_000) <= 2, "{rate}: {}", low.len());
            let expected = (2. * PI * 440. * 4000. / 16_000_f32).sin();
            assert!((low[4000] - expected).abs() < 0.02, "{rate}");
            assert!((loudest(&low) - 1.).abs() < 0.02, "{rate}");
        }
        assert!(loudest(&resampled(44_100, 12_000.)) < 0.02);
    }
}
