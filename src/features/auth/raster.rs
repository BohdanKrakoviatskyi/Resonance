//! The two canvas effects GPUI lacks: stroked paths and blur, rasterized on the CPU.

/// One stroked polyline in canvas pixels, with miter joins and butt caps.
pub(crate) struct Stroke<'a> {
    pub points: &'a [(f32, f32)],
    pub width: f32,
    pub miter_limit: f32,
}

type Polygon = Vec<(f32, f32)>;

fn polygons(stroke: &Stroke) -> Vec<Polygon> {
    let half = stroke.width / 2.;
    let normals: Vec<(f32, f32)> = stroke
        .points
        .windows(2)
        .map(|pair| {
            let (dx, dy) = (pair[1].0 - pair[0].0, pair[1].1 - pair[0].1);
            let length = dx.hypot(dy).max(f32::EPSILON);
            (-dy / length, dx / length)
        })
        .collect();
    let mut out: Vec<Polygon> = stroke
        .points
        .windows(2)
        .zip(&normals)
        .map(|(pair, n)| {
            let (a, b) = (pair[0], pair[1]);
            let (ox, oy) = (n.0 * half, n.1 * half);
            vec![
                (a.0 + ox, a.1 + oy),
                (b.0 + ox, b.1 + oy),
                (b.0 - ox, b.1 - oy),
                (a.0 - ox, a.1 - oy),
            ]
        })
        .collect();
    for (ix, pair) in normals.windows(2).enumerate() {
        let (first, second) = (pair[0], pair[1]);
        let joint = stroke.points[ix + 1];
        // the outer side of the turn
        let turn = first.0 * second.1 - first.1 * second.0;
        let side = if turn > 0. { -half } else { half };
        let start = (joint.0 + first.0 * side, joint.1 + first.1 * side);
        let end = (joint.0 + second.0 * side, joint.1 + second.1 * side);
        let spread = 1. + first.0 * second.0 + first.1 * second.1;
        let miter_ratio = (2. / spread.max(f32::EPSILON)).sqrt();
        let mut join = vec![joint, start];
        if miter_ratio <= stroke.miter_limit {
            join.push((
                joint.0 + (first.0 + second.0) * side / spread,
                joint.1 + (first.1 + second.1) * side / spread,
            ));
        }
        join.push(end);
        out.push(join);
    }
    out
}

fn contains(polygon: &[(f32, f32)], x: f32, y: f32) -> bool {
    let mut inside = false;
    let mut previous = polygon[polygon.len() - 1];
    for &point in polygon {
        if (point.1 > y) != (previous.1 > y)
            && x < (previous.0 - point.0) * (y - point.1) / (previous.1 - point.1) + point.0
        {
            inside = !inside;
        }
        previous = point;
    }
    inside
}

/// Coverage (0..1) of the stroke over a `width` by `height` grid, 3x3 samples a cell.
pub(crate) fn coverage(stroke: &Stroke, width: usize, height: usize) -> Vec<f32> {
    const SAMPLES: usize = 3;
    let mut hits = vec![0u16; width * height];
    for polygon in polygons(stroke) {
        let bounds = polygon
            .iter()
            .fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |b, p| {
                (b.0.min(p.0), b.1.min(p.1), b.2.max(p.0), b.3.max(p.1))
            });
        let columns = (bounds.0.max(0.) as usize)..(bounds.2.ceil().max(0.) as usize).min(width);
        let rows = (bounds.1.max(0.) as usize)..(bounds.3.ceil().max(0.) as usize).min(height);
        for y in rows {
            for x in columns.clone() {
                for sample in 0..SAMPLES * SAMPLES {
                    let sx = x as f32 + ((sample % SAMPLES) as f32 + 0.5) / SAMPLES as f32;
                    let sy = y as f32 + ((sample / SAMPLES) as f32 + 0.5) / SAMPLES as f32;
                    if contains(&polygon, sx, sy) {
                        hits[y * width + x] |= 1 << sample;
                    }
                }
            }
        }
    }
    hits.into_iter()
        .map(|mask| mask.count_ones() as f32 / (SAMPLES * SAMPLES) as f32)
        .collect()
}

/// Gaussian blur of a grid, approximated by three box blurs.
pub(crate) fn blur(values: &mut [f32], width: usize, height: usize, sigma: f32) {
    if width == 0 || height == 0 {
        return;
    }
    let radius = (((4. * sigma * sigma + 1.).sqrt() - 1.) / 2.).round() as usize;
    if radius == 0 {
        return;
    }
    let mut line = vec![0.; width.max(height)];
    let mut pass = |values: &mut [f32], start: usize, step: usize, count: usize| {
        for (i, slot) in line[..count].iter_mut().enumerate() {
            *slot = values[start + i * step];
        }
        let span = (2 * radius + 1) as f32;
        // outside the grid is transparent, as on a canvas
        let mut sum: f32 = line[..(radius + 1).min(count)].iter().sum();
        for i in 0..count {
            values[start + i * step] = sum / span;
            if i + radius + 1 < count {
                sum += line[i + radius + 1];
            }
            if i >= radius {
                sum -= line[i - radius];
            }
        }
    };
    for _ in 0..3 {
        for y in 0..height {
            pass(values, y * width, 1, width);
        }
        for x in 0..width {
            pass(values, x, width, height);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn covers_the_line_and_fills_the_miter() {
        let points = [(0., 10.), (10., 10.), (10., 0.)];
        let stroke = Stroke {
            points: &points,
            width: 4.,
            miter_limit: 10.,
        };
        let mask = coverage(&stroke, 16, 16);
        assert_eq!(mask[10 * 16 + 5], 1.);
        assert_eq!(mask[11 * 16 + 11], 1.);
        assert_eq!(mask[2 * 16 + 2], 0.);
    }
}
