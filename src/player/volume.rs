//! Port of `engine/volume.ts`: the perceptual slider curve over linear gain.

const VOLUME_CURVE: f32 = 2.0;

/// Slider position (0..1) of a linear gain.
pub fn to_level(gain: f32) -> f32 {
    gain.clamp(0.0, 1.0).powf(1.0 / VOLUME_CURVE)
}

/// Linear gain of a slider position.
pub fn to_gain(level: f32) -> f32 {
    level.clamp(0.0, 1.0).powf(VOLUME_CURVE)
}

/// One keyboard or wheel step on the slider, returned as gain.
pub fn step_gain(gain: f32, direction: i32, step: f32) -> f32 {
    let next = (to_level(gain) + direction as f32 * step).clamp(0.0, 1.0);
    to_gain((next * 100.0).round() / 100.0)
}
