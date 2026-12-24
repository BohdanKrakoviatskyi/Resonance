//! The effects chain: playback rate and pitch, reverb, 10-band equalizer (the order of the
//! original graph; volume is applied last, in the output).

use std::f64::consts::PI;

use super::reverb::Reverb;
use crate::player::equalizer::{EQ_BAND_Q, EQ_BANDS, FLAT_EQ, eq_preamp_db, is_eq_active};

/// What the chain does, taken from the player state.
#[derive(Clone, Debug, PartialEq)]
pub struct DspParams {
    pub rate: f32,
    pub semitones: f32,
    pub pitch_linked: bool,
    pub reverb_enabled: bool,
    pub reverb_level: f32,
    pub eq_enabled: bool,
    pub eq_gains: Vec<f32>,
}

impl Default for DspParams {
    fn default() -> Self {
        Self {
            rate: 1.0,
            semitones: 0.0,
            pitch_linked: true,
            reverb_enabled: false,
            reverb_level: 0.35,
            eq_enabled: false,
            eq_gains: FLAT_EQ.to_vec(),
        }
    }
}

/// Catmull-Rom resampling; `ratio` is input frames per output frame.
#[derive(Default)]
struct Resampler {
    buffer: Vec<[f32; 2]>,
    pos: f64,
}

impl Resampler {
    fn process(&mut self, input: &[[f32; 2]], ratio: f64, out: &mut Vec<[f32; 2]>) {
        if self.buffer.is_empty() {
            self.buffer.push(input.first().copied().unwrap_or_default());
            self.pos = 1.0;
        }
        self.buffer.extend_from_slice(input);
        while (self.pos as usize) + 2 < self.buffer.len() {
            let i = self.pos as usize;
            let t = (self.pos - i as f64) as f32;
            let [a, b, c, d] = [
                self.buffer[i - 1],
                self.buffer[i],
                self.buffer[i + 1],
                self.buffer[i + 2],
            ];
            out.push(std::array::from_fn(|ch| {
                let (a, b, c, d) = (a[ch], b[ch], c[ch], d[ch]);
                b + 0.5
                    * t
                    * (c - a + t * (2.0 * a - 5.0 * b + 4.0 * c - d + t * (3.0 * (b - c) + d - a)))
            }));
            self.pos += ratio;
        }
        let used = (self.pos as usize).saturating_sub(1).min(self.buffer.len());
        self.buffer.drain(..used);
        self.pos -= used as f64;
    }
}

/// WSOLA time stretch: what `preservesPitch` does for the original's unlinked speed.
#[derive(Default)]
struct Stretch {
    input: Vec<[f32; 2]>,
    tail: Vec<[f32; 2]>,
    window: Vec<f32>,
    nominal: f64,
    previous: usize,
}

impl Stretch {
    fn process(
        &mut self,
        sample_rate: u32,
        input: &[[f32; 2]],
        rate: f64,
        out: &mut Vec<[f32; 2]>,
    ) {
        let hop = (sample_rate as usize / 50).max(16);
        let search = hop * 3 / 4;
        if self.window.len() != hop * 2 {
            self.window = (0..hop * 2)
                .map(|i| (0.5 - 0.5 * (PI * i as f64 / hop as f64).cos()) as f32)
                .collect();
            *self = Self {
                window: std::mem::take(&mut self.window),
                ..Self::default()
            };
        }
        self.input.extend_from_slice(input);
        loop {
            let nominal = self.nominal as usize;
            let needed = (nominal + search).max(self.previous + hop) + hop * 2;
            if self.input.len() < needed {
                break;
            }
            let start = if self.tail.is_empty() {
                self.tail = (0..hop)
                    .map(|i| {
                        let gain = 1.0 - self.window[i];
                        self.input[i].map(|s| s * gain)
                    })
                    .collect();
                0
            } else {
                self.best_offset(nominal, self.previous + hop, hop, search)
            };
            for i in 0..hop {
                let (tail, window) = (self.tail[i], self.window[i]);
                let head = self.input[start + i];
                out.push(std::array::from_fn(|ch| tail[ch] + head[ch] * window));
                let window = self.window[hop + i];
                self.tail[i] = self.input[start + hop + i].map(|s| s * window);
            }
            self.previous = start;
            self.nominal += hop as f64 * rate;
            let used = self.previous.min(self.nominal as usize);
            self.input.drain(..used);
            self.previous -= used;
            self.nominal -= used as f64;
        }
    }

    /// The offset near `nominal` that continues `target` best.
    fn best_offset(&self, nominal: usize, target: usize, hop: usize, search: usize) -> usize {
        let mono = |i: usize| self.input[i][0] + self.input[i][1];
        let score = |start: usize| {
            let (mut dot, mut energy) = (0.0f32, 1e-9f32);
            for i in (0..hop).step_by(4) {
                let sample = mono(start + i);
                dot += sample * mono(target + i);
                energy += sample * sample;
            }
            dot / energy.sqrt()
        };
        let mut best = (nominal, f32::MIN);
        for start in (nominal.saturating_sub(search)..=nominal + search).step_by(3) {
            let value = score(start);
            if value > best.1 {
                best = (start, value);
            }
        }
        best.0
    }
}

const GRAIN_PERIOD: f64 = 0.038;
const NUM_TAPS: usize = 4;
const DELAY_LEN: usize = 1 << 14;

/// The Hann-windowed four-tap delay line of `HannPitchShifter`.
struct PitchShifter {
    line: Vec<[f32; 2]>,
    frame: u64,
    depth: f64,
    target_depth: f64,
    up: bool,
    wet: f32,
    target_wet: f32,
}

impl PitchShifter {
    fn new() -> Self {
        Self {
            line: vec![[0.0; 2]; DELAY_LEN],
            frame: 0,
            depth: 0.0,
            target_depth: 0.0,
            up: true,
            wet: 0.0,
            target_wet: 0.0,
        }
    }

    fn set(&mut self, active: bool, semitones: f32) {
        self.target_wet = if active { 1.0 } else { 0.0 };
        if !active || semitones.abs() < 0.02 {
            self.target_depth = 0.0;
            return;
        }
        let ratio = 2f64.powf(f64::from(semitones) / 12.0);
        self.up = semitones > 0.0;
        self.target_depth = ((1.0 - ratio).abs() * GRAIN_PERIOD).min(0.035);
    }

    fn process(&mut self, sample_rate: f64, frames: &mut [[f32; 2]]) {
        if self.target_wet == 0.0 && self.wet < 1e-4 {
            self.wet = 0.0;
            for frame in frames {
                self.line[self.frame as usize % DELAY_LEN] = *frame;
                self.frame += 1;
            }
            return;
        }
        let period = GRAIN_PERIOD * sample_rate;
        let depth_step = 1.0 - (-1.0 / (0.012 * sample_rate)).exp();
        let wet_step = (1.0 - (-1.0 / (0.015 * sample_rate)).exp()) as f32;
        for frame in frames {
            self.line[self.frame as usize % DELAY_LEN] = *frame;
            self.depth += (self.target_depth - self.depth) * depth_step;
            self.wet += (self.target_wet - self.wet) * wet_step;
            let phase = self.frame as f64 / period;
            let mut shifted = [0.0f32; 2];
            for tap in 0..NUM_TAPS {
                let phase = (phase - tap as f64 / NUM_TAPS as f64).rem_euclid(1.0);
                let hann = (PI * phase).sin().powi(2) as f32;
                let ramp = if self.up { 1.0 - phase } else { phase };
                let delay = (self.depth * ramp * sample_rate).min((DELAY_LEN - 2) as f64);
                let whole = delay as u64;
                let t = (delay - whole as f64) as f32;
                let at = |back: u64| {
                    if back > self.frame {
                        [0.0; 2]
                    } else {
                        self.line[(self.frame - back) as usize % DELAY_LEN]
                    }
                };
                let (a, b) = (at(whole), at(whole + 1));
                for ch in 0..2 {
                    shifted[ch] += 0.5 * hann * (a[ch] + (b[ch] - a[ch]) * t);
                }
            }
            for ch in 0..2 {
                frame[ch] = frame[ch] * (1.0 - self.wet) + shifted[ch] * self.wet;
            }
            self.frame += 1;
        }
    }
}

/// Web Audio's biquad formulas.
#[derive(Clone, Copy, Debug)]
pub(super) enum Filter {
    LowShelf,
    Peaking,
    HighShelf,
    /// `q` is in dB, as `BiquadFilterNode` reads it.
    HighPass,
}

#[derive(Clone, Copy, Default)]
pub(super) struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
    state: [[f64; 2]; 2],
}

impl Biquad {
    pub(super) fn set(
        &mut self,
        kind: Filter,
        sample_rate: f64,
        frequency: f64,
        q: f64,
        gain_db: f64,
    ) {
        let w = 2.0 * PI * (frequency / sample_rate).min(0.49);
        let (sin, cos) = w.sin_cos();
        let a = 10f64.powf(gain_db / 40.0);
        let (b0, b1, b2, a0, a1, a2) = match kind {
            Filter::Peaking => {
                let alpha = sin / (2.0 * q);
                (
                    1.0 + alpha * a,
                    -2.0 * cos,
                    1.0 - alpha * a,
                    1.0 + alpha / a,
                    -2.0 * cos,
                    1.0 - alpha / a,
                )
            }
            Filter::LowShelf | Filter::HighShelf => {
                // shelf slope 1
                let k = 2.0 * a.sqrt() * sin / 2.0 * std::f64::consts::SQRT_2;
                let s = if matches!(kind, Filter::LowShelf) {
                    1.0
                } else {
                    -1.0
                };
                (
                    a * ((a + 1.0) - s * (a - 1.0) * cos + k),
                    s * 2.0 * a * ((a - 1.0) - s * (a + 1.0) * cos),
                    a * ((a + 1.0) - s * (a - 1.0) * cos - k),
                    (a + 1.0) + s * (a - 1.0) * cos + k,
                    s * -2.0 * ((a - 1.0) + s * (a + 1.0) * cos),
                    (a + 1.0) + s * (a - 1.0) * cos - k,
                )
            }
            Filter::HighPass => {
                let alpha = sin / (2.0 * 10f64.powf(q / 20.0));
                (
                    (1.0 + cos) / 2.0,
                    -(1.0 + cos),
                    (1.0 + cos) / 2.0,
                    1.0 + alpha,
                    -2.0 * cos,
                    1.0 - alpha,
                )
            }
        };
        self.b = [b0 / a0, b1 / a0, b2 / a0];
        self.a = [a1 / a0, a2 / a0];
    }

    pub(super) fn run(&mut self, channel: usize, x: f64) -> f64 {
        let state = &mut self.state[channel];
        let y = self.b[0] * x + state[0];
        state[0] = self.b[1] * x - self.a[0] * y + state[1];
        state[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

#[derive(Default)]
struct Equalizer {
    bands: [Biquad; 10],
    gains: [f32; 10],
    /// The gains the coefficients were last computed for.
    applied: [f32; 10],
    applied_rate: f64,
    preamp: f32,
    target: [f32; 10],
    running: bool,
}

impl Equalizer {
    fn set(&mut self, enabled: bool, gains: &[f32]) {
        self.target = if is_eq_active(enabled, gains) {
            std::array::from_fn(|i| gains.get(i).copied().unwrap_or(0.0))
        } else {
            [0.0; 10]
        };
    }

    fn process(&mut self, sample_rate: f64, frames: &mut [[f32; 2]]) {
        const BLOCK: usize = 128;
        let step = (1.0 - (-(BLOCK as f64) / (sample_rate * 0.02)).exp()) as f32;
        let preamp_target = 10f32.powf(eq_preamp_db(&self.target) / 20.0);
        for block in frames.chunks_mut(BLOCK) {
            let flat = self.target == [0.0; 10] && self.gains.iter().all(|g| g.abs() < 0.01);
            if flat {
                self.gains = [0.0; 10];
                self.running = false;
                continue;
            }
            if !self.running {
                *self = Self {
                    target: self.target,
                    preamp: 1.0,
                    running: true,
                    ..Self::default()
                };
            }
            for (i, band) in self.bands.iter_mut().enumerate() {
                self.gains[i] += (self.target[i] - self.gains[i]) * step;
                // the coefficients only depend on the gain and the sample rate, so once the
                // smoothing has settled there is nothing to recompute
                if (self.gains[i] - self.applied[i]).abs() > 0.001 || self.applied_rate != sample_rate
                {
                    self.applied[i] = self.gains[i];
                    let kind = match i {
                        0 => Filter::LowShelf,
                        9 => Filter::HighShelf,
                        _ => Filter::Peaking,
                    };
                    band.set(
                        kind,
                        sample_rate,
                        f64::from(EQ_BANDS[i]),
                        f64::from(EQ_BAND_Q),
                        f64::from(self.gains[i]),
                    );
                }
            }
            self.applied_rate = sample_rate;
            self.preamp += (preamp_target - self.preamp) * step;
            for frame in block {
                for (ch, sample) in frame.iter_mut().enumerate() {
                    let mut x = f64::from(*sample * self.preamp);
                    for band in &mut self.bands {
                        x = band.run(ch, x);
                    }
                    *sample = x as f32;
                }
            }
        }
    }
}

/// Source frames in, device frames out.
pub struct Chain {
    source_rate: u32,
    output_rate: u32,
    params: DspParams,
    stretch: Stretch,
    stretched: Vec<[f32; 2]>,
    resampler: Resampler,
    pitch: PitchShifter,
    reverb: Reverb,
    equalizer: Equalizer,
}

impl Chain {
    pub fn new(source_rate: u32, output_rate: u32, params: DspParams) -> Self {
        let mut chain = Self {
            source_rate,
            output_rate,
            params: DspParams::default(),
            stretch: Stretch::default(),
            stretched: Vec::new(),
            resampler: Resampler::default(),
            pitch: PitchShifter::new(),
            reverb: Reverb::new(output_rate),
            equalizer: Equalizer::default(),
        };
        chain.set_params(params);
        chain
    }

    pub fn set_params(&mut self, params: DspParams) {
        let pitch_active = !params.pitch_linked && params.semitones.abs() >= 0.05;
        self.pitch.set(pitch_active, params.semitones);
        let wet = if params.reverb_enabled && params.reverb_level > 0.01 {
            params.reverb_level.clamp(0.0, 1.2)
        } else {
            0.0
        };
        self.reverb.set_wet(wet);
        self.equalizer.set(params.eq_enabled, &params.eq_gains);
        self.params = params;
    }

    pub fn output_rate(&self) -> u32 {
        self.output_rate
    }

    /// Seconds of the track one output frame covers.
    pub fn seconds_per_frame(&self) -> f64 {
        f64::from(self.params.rate) / f64::from(self.output_rate)
    }

    /// Appends the processed frames to `out`.
    pub fn process(&mut self, input: &[[f32; 2]], out: &mut Vec<[f32; 2]>) {
        let from = out.len();
        let rate = f64::from(self.params.rate);
        let base = f64::from(self.source_rate) / f64::from(self.output_rate);
        if !self.params.pitch_linked && (rate - 1.0).abs() > 0.001 {
            self.stretched.clear();
            self.stretch
                .process(self.source_rate, input, rate, &mut self.stretched);
            self.resampler.process(&self.stretched, base, out);
        } else {
            // linked pitch is plain resampling
            let ratio = if self.params.pitch_linked {
                base * rate
            } else {
                base
            };
            self.resampler.process(input, ratio, out);
        }
        let output_rate = f64::from(self.output_rate);
        self.pitch.process(output_rate, &mut out[from..]);
        self.reverb.process(&mut out[from..]);
        self.equalizer.process(output_rate, &mut out[from..]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(rate: u32, hz: f64, seconds: f64) -> Vec<[f32; 2]> {
        (0..(f64::from(rate) * seconds) as usize)
            .map(|i| [(2.0 * PI * hz * i as f64 / f64::from(rate)).sin() as f32 * 0.5; 2])
            .collect()
    }

    fn run(params: DspParams, input: &[[f32; 2]]) -> Vec<[f32; 2]> {
        let mut chain = Chain::new(44_100, 48_000, params);
        let mut out = Vec::new();
        for block in input.chunks(1024) {
            chain.process(block, &mut out);
        }
        out
    }

    fn rms(frames: &[[f32; 2]]) -> f32 {
        (frames.iter().map(|f| f[0] * f[0]).sum::<f32>() / frames.len() as f32).sqrt()
    }

    /// Zero crossings per second of the middle part.
    fn pitch_of(frames: &[[f32; 2]]) -> f64 {
        let middle = &frames[9600..frames.len() - 4800];
        let crossings = middle
            .windows(2)
            .filter(|w| w[0][0] < 0.0 && w[1][0] >= 0.0)
            .count();
        crossings as f64 * 48_000.0 / middle.len() as f64
    }

    fn close(value: f64, expected: f64, tolerance: f64) -> bool {
        (value - expected).abs() <= tolerance
    }

    #[test]
    fn rate_and_pitch_change_length_and_frequency_as_asked() {
        let input = sine(44_100, 440.0, 2.0);
        let linked = run(
            DspParams {
                rate: 1.25,
                ..Default::default()
            },
            &input,
        );
        assert!(
            close(linked.len() as f64, 96_000.0 / 1.25, 100.0),
            "{}",
            linked.len()
        );
        assert!(
            close(pitch_of(&linked), 550.0, 3.0),
            "{}",
            pitch_of(&linked)
        );

        let stretched = run(
            DspParams {
                rate: 1.5,
                pitch_linked: false,
                ..Default::default()
            },
            &input,
        );
        assert!(
            close(stretched.len() as f64, 64_000.0, 3_000.0),
            "{}",
            stretched.len()
        );
        assert!(
            close(pitch_of(&stretched), 440.0, 8.0),
            "{}",
            pitch_of(&stretched)
        );
        assert!(rms(&stretched) > 0.25);

        let shifted = run(
            DspParams {
                semitones: 12.0,
                pitch_linked: false,
                ..Default::default()
            },
            &input,
        );
        assert!(close(shifted.len() as f64, 96_000.0, 100.0));
        assert!(pitch_of(&shifted) > 650.0, "{}", pitch_of(&shifted));
    }

    #[test]
    fn the_equalizer_boosts_behind_its_preamp_and_reverb_adds_a_tail() {
        let mut gains = FLAT_EQ.to_vec();
        gains[9] = 6.0;
        let input = sine(44_100, 500.0, 1.0);
        let flat = run(DspParams::default(), &input);
        let boosted = run(
            DspParams {
                eq_enabled: true,
                eq_gains: gains,
                ..Default::default()
            },
            &input,
        );
        // a far band is only pulled down by the preamp: -6 dB
        let ratio = rms(&boosted[24_000..]) / rms(&flat[24_000..]);
        assert!(close(f64::from(ratio), 0.5, 0.03), "{ratio}");

        let mut burst = sine(44_100, 500.0, 0.3);
        burst.extend(vec![[0.0; 2]; 44_100]);
        let dry = run(DspParams::default(), &burst);
        let wet = run(
            DspParams {
                reverb_enabled: true,
                reverb_level: 0.8,
                ..Default::default()
            },
            &burst,
        );
        assert!(rms(&dry[24_000..]) < 1e-4);
        assert!(
            rms(&wet[24_000..48_000]) > 1e-3,
            "{}",
            rms(&wet[24_000..48_000])
        );
        assert!(wet.iter().all(|f| f[0].is_finite() && f[0].abs() < 2.0));
    }
}
