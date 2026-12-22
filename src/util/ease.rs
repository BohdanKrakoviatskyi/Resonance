//! CSS timing functions for `Animation::with_easing`.

/// CSS `cubic-bezier(x1, y1, x2, y2)`: maps linear progress to eased progress.
pub fn cubic_bezier(x1: f32, y1: f32, x2: f32, y2: f32) -> impl Fn(f32) -> f32 + Clone {
    let (x1, x2) = (x1.clamp(0., 1.), x2.clamp(0., 1.));
    move |x: f32| {
        if x <= 0. {
            return 0.;
        }
        if x >= 1. {
            return 1.;
        }
        curve(solve(x, x1, x2), y1, y2)
    }
}

/// `cubic-bezier(0.22, 1, 0.36, 1)`, the easing of most of the interface.
pub fn out_quint_ui() -> impl Fn(f32) -> f32 + Clone {
    cubic_bezier(0.22, 1., 0.36, 1.)
}

/// One axis of the bezier with end points 0 and 1.
fn curve(t: f32, a: f32, b: f32) -> f32 {
    let u = 1. - t;
    3. * u * u * t * a + 3. * u * t * t * b + t * t * t
}

fn slope(t: f32, a: f32, b: f32) -> f32 {
    let u = 1. - t;
    3. * u * u * a + 6. * u * t * (b - a) + 3. * t * t * (1. - b)
}

/// The curve parameter whose x is `x`: Newton's method, bisection when it does not converge.
fn solve(x: f32, x1: f32, x2: f32) -> f32 {
    const EPSILON: f32 = 1e-6;
    let mut t = x;
    for _ in 0..8 {
        let error = curve(t, x1, x2) - x;
        if error.abs() < EPSILON {
            return t;
        }
        let d = slope(t, x1, x2);
        if d.abs() < EPSILON {
            break;
        }
        t -= error / d;
        if !(0. ..=1.).contains(&t) {
            break;
        }
    }
    let (mut low, mut high) = (0.0f32, 1.0f32);
    t = x;
    for _ in 0..32 {
        let value = curve(t, x1, x2);
        if (value - x).abs() < EPSILON {
            break;
        }
        if value < x {
            low = t;
        } else {
            high = t;
        }
        t = (low + high) / 2.;
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linear_is_identity() {
        let linear = cubic_bezier(0., 0., 1., 1.);
        for x in [0., 0.1, 0.37, 0.5, 0.9, 1.] {
            assert!((linear(x) - x).abs() < 1e-4, "{x}");
        }
    }

    #[test]
    fn matches_css_reference_points() {
        // `ease` at half time is 0.8024 in every browser
        let ease = cubic_bezier(0.25, 0.1, 0.25, 1.);
        assert!((ease(0.5) - 0.8024).abs() < 1e-3);
        let in_out = cubic_bezier(0.42, 0., 0.58, 1.);
        assert!((in_out(0.5) - 0.5).abs() < 1e-4);
    }

    #[test]
    fn out_quint_is_monotonic_with_fixed_ends() {
        let f = out_quint_ui();
        assert_eq!((f(0.), f(1.)), (0., 1.));
        let mut last = 0.;
        for i in 1..=100 {
            let value = f(i as f32 / 100.);
            assert!(value >= last - 1e-5);
            last = value;
        }
    }
}
