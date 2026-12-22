//! The original's `ConvolverNode` reverb: a generated 2.8 s impulse, uniformly partitioned FFT
//! convolution, then a 120 Hz high pass and the wet gain.

use std::f32::consts::PI;

use super::dsp::{Biquad, Filter};

const BLOCK: usize = 1024;
const SIZE: usize = BLOCK * 2;

#[derive(Clone, Copy, Default)]
struct Complex {
    re: f32,
    im: f32,
}

struct Fft {
    twiddles: Vec<Complex>,
}

impl Fft {
    fn new() -> Self {
        let twiddles = (0..SIZE / 2)
            .map(|i| {
                let angle = -2.0 * PI * i as f32 / SIZE as f32;
                Complex {
                    re: angle.cos(),
                    im: angle.sin(),
                }
            })
            .collect();
        Self { twiddles }
    }

    /// In-place radix-2; the inverse is not scaled.
    fn run(&self, data: &mut [Complex], inverse: bool) {
        let shift = usize::BITS - SIZE.trailing_zeros();
        for i in 0..SIZE {
            let j = i.reverse_bits() >> shift;
            if i < j {
                data.swap(i, j);
            }
        }
        let mut half = 1;
        while half < SIZE {
            let stride = SIZE / (half * 2);
            for start in (0..SIZE).step_by(half * 2) {
                for k in 0..half {
                    let w = self.twiddles[k * stride];
                    let im = if inverse { -w.im } else { w.im };
                    let b = data[start + half + k];
                    let t = Complex {
                        re: b.re * w.re - b.im * im,
                        im: b.re * im + b.im * w.re,
                    };
                    let a = data[start + k];
                    data[start + k] = Complex {
                        re: a.re + t.re,
                        im: a.im + t.im,
                    };
                    data[start + half + k] = Complex {
                        re: a.re - t.re,
                        im: a.im - t.im,
                    };
                }
            }
            half *= 2;
        }
    }
}

fn impulse(sample_rate: u32) -> [Vec<f32>; 2] {
    const DURATION: f32 = 2.8;
    const DECAY: f32 = 2.4;
    let length = (sample_rate as f32 * DURATION) as usize;
    let mut channels = [vec![0.0; length], vec![0.0; length]];
    let mut low = [0.0f32; 2];
    for i in 0..length {
        let t = i as f32 / sample_rate as f32;
        let envelope = (t / 0.015).min(1.0) * (-2.5 * t / DECAY).exp();
        let damping = (0.75 - 0.45 * (t / DURATION)).max(0.15);
        for (channel, low) in channels.iter_mut().zip(&mut low) {
            let noise = rand::random::<f32>() * 2.0 - 1.0;
            *low += damping * (noise - *low);
            channel[i] = *low * envelope;
        }
    }
    // ConvolverNode.normalize, after the original's peak normalization (which it cancels)
    let power = channels.iter().flatten().map(|s| s * s).sum::<f32>() / (2 * length) as f32;
    let scale = 0.00125 / power.sqrt().max(0.000125) * 44_100.0 / sample_rate as f32;
    for sample in channels.iter_mut().flatten() {
        *sample *= scale;
    }
    channels
}

struct Convolver {
    fft: Fft,
    /// Spectra of the impulse blocks, per channel.
    filters: [Vec<Vec<Complex>>; 2],
    /// Spectra of the last input blocks, newest at `head`.
    history: [Vec<Vec<Complex>>; 2],
    head: usize,
    input: [Vec<f32>; 2],
    output: [Vec<f32>; 2],
    filled: usize,
}

impl Convolver {
    fn new(sample_rate: u32) -> Self {
        let fft = Fft::new();
        let filters = impulse(sample_rate).map(|channel| {
            channel
                .chunks(BLOCK)
                .map(|block| {
                    let mut data = vec![Complex::default(); SIZE];
                    for (slot, sample) in data.iter_mut().zip(block) {
                        slot.re = *sample;
                    }
                    fft.run(&mut data, false);
                    data
                })
                .collect::<Vec<_>>()
        });
        let history = [0, 1].map(|ch| vec![vec![Complex::default(); SIZE]; filters[ch].len()]);
        Self {
            fft,
            filters,
            history,
            head: 0,
            input: [vec![0.0; SIZE], vec![0.0; SIZE]],
            output: [vec![0.0; BLOCK], vec![0.0; BLOCK]],
            filled: 0,
        }
    }

    /// One frame in, one (a block late) out.
    fn push(&mut self, frame: [f32; 2]) -> [f32; 2] {
        let out = [self.output[0][self.filled], self.output[1][self.filled]];
        for ch in 0..2 {
            self.input[ch][BLOCK + self.filled] = frame[ch];
        }
        self.filled += 1;
        if self.filled == BLOCK {
            self.filled = 0;
            self.block();
        }
        out
    }

    fn block(&mut self) {
        let parts = self.filters[0].len();
        self.head = (self.head + 1) % parts;
        let mut sum = vec![Complex::default(); SIZE];
        for ch in 0..2 {
            let spectrum = &mut self.history[ch][self.head];
            for (slot, sample) in spectrum.iter_mut().zip(&self.input[ch]) {
                *slot = Complex {
                    re: *sample,
                    im: 0.0,
                };
            }
            self.fft.run(spectrum, false);
            sum.fill(Complex::default());
            for (age, filter) in self.filters[ch].iter().enumerate() {
                let past = &self.history[ch][(self.head + parts - age) % parts];
                for ((s, x), h) in sum.iter_mut().zip(past).zip(filter) {
                    s.re += x.re * h.re - x.im * h.im;
                    s.im += x.re * h.im + x.im * h.re;
                }
            }
            self.fft.run(&mut sum, true);
            for (out, value) in self.output[ch].iter_mut().zip(&sum[BLOCK..]) {
                *out = value.re / SIZE as f32;
            }
            self.input[ch].copy_within(BLOCK.., 0);
        }
    }
}

/// The reverb send; the convolver exists only while it is audible.
pub struct Reverb {
    sample_rate: u32,
    convolver: Option<Box<Convolver>>,
    highpass: Biquad,
    wet: f32,
    target: f32,
}

impl Reverb {
    pub fn new(sample_rate: u32) -> Self {
        let mut highpass = Biquad::default();
        highpass.set(Filter::HighPass, f64::from(sample_rate), 120.0, 0.7, 0.0);
        Self {
            sample_rate,
            convolver: None,
            highpass,
            wet: 0.0,
            target: 0.0,
        }
    }

    pub fn set_wet(&mut self, wet: f32) {
        self.target = wet;
    }

    /// Adds the wet signal to the dry one.
    pub fn process(&mut self, frames: &mut [[f32; 2]]) {
        if self.target == 0.0 && self.wet < 1e-3 {
            self.wet = 0.0;
            self.convolver = None;
            return;
        }
        let rate = self.sample_rate;
        let convolver = self
            .convolver
            .get_or_insert_with(|| Box::new(Convolver::new(rate)));
        let step = 1.0 - (-1.0 / (0.02 * rate as f32)).exp();
        for frame in frames {
            self.wet += (self.target - self.wet) * step;
            let wet = convolver.push(*frame);
            for ch in 0..2 {
                frame[ch] += self.highpass.run(ch, f64::from(wet[ch])) as f32 * self.wet;
            }
        }
    }
}
