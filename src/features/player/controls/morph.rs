//! `PlayerMorphIcon`: an icon whose outline flows into the next one on a snappy spring.

use std::{cell::Cell, rc::Rc};

use gpui::{
    AnimationExt as _, App, ElementId, Hsla, IntoElement, PathBuilder, Pixels, RenderOnce,
    SpringAnimation, SpringConfig, Window, canvas, div, point, prelude::*, px, svg,
};

use super::morph_paths;

/// Points per sub-path.
const SAMPLES: usize = 72;
/// Straight pieces per bezier when flattening.
const STEPS: usize = 12;

type Point2 = (f32, f32);
type Polygon = Vec<Point2>;

/// The icons that can turn into one another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MorphShape {
    Play,
    Pause,
    VolumeMute,
    VolumeLow,
    VolumeHigh,
}

impl MorphShape {
    fn asset(self) -> &'static str {
        match self {
            Self::Play => "icons/player/morph-play.svg",
            Self::Pause => "icons/player/morph-pause.svg",
            Self::VolumeMute => "icons/player/morph-volume-mute.svg",
            Self::VolumeLow => "icons/player/morph-volume-low.svg",
            Self::VolumeHigh => "icons/player/morph-volume-high.svg",
        }
    }

    fn outlines(self) -> Vec<Polygon> {
        let paths = match self {
            Self::Play => morph_paths::PLAY,
            Self::Pause => morph_paths::PAUSE,
            Self::VolumeMute => morph_paths::VOLUME_MUTE,
            Self::VolumeLow => morph_paths::VOLUME_LOW,
            Self::VolumeHigh => morph_paths::VOLUME_HIGH,
        };
        paths.iter().map(|d| resample(&flatten(d))).collect()
    }
}

/// The path data used here: absolute `M L H V C Z`.
fn flatten(d: &str) -> Polygon {
    let mut tokens = Vec::new();
    let mut number = String::new();
    let push = |number: &mut String, tokens: &mut Vec<Result<f32, char>>| {
        if let Ok(value) = number.parse() {
            tokens.push(Ok(value));
        }
        number.clear();
    };
    for c in d.chars() {
        if c.is_ascii_alphabetic() && c != 'e' {
            push(&mut number, &mut tokens);
            tokens.push(Err(c));
        } else if c == ' ' || c == ',' {
            push(&mut number, &mut tokens);
        } else {
            if c == '-' && !number.is_empty() && !number.ends_with('e') {
                push(&mut number, &mut tokens);
            }
            number.push(c);
        }
    }
    push(&mut number, &mut tokens);

    let mut out: Polygon = Vec::new();
    let mut command = 'M';
    let mut args: Vec<f32> = Vec::new();
    let mut at = (0., 0.);
    for token in tokens {
        match token {
            Err(next) => {
                command = next;
                args.clear();
            }
            Ok(value) => {
                args.push(value);
                match (command, args.len()) {
                    ('M' | 'L', 2) => at = (args[0], args[1]),
                    ('H', 1) => at = (args[0], at.1),
                    ('V', 1) => at = (at.0, args[0]),
                    ('C', 6) => {
                        let (from, to) = (at, (args[4], args[5]));
                        for step in 1..STEPS {
                            let t = step as f32 / STEPS as f32;
                            let u = 1. - t;
                            let mix = |a: f32, b: f32, c: f32, d: f32| {
                                u * u * u * a
                                    + 3. * u * u * t * b
                                    + 3. * u * t * t * c
                                    + t * t * t * d
                            };
                            out.push((
                                mix(from.0, args[0], args[2], to.0),
                                mix(from.1, args[1], args[3], to.1),
                            ));
                        }
                        at = to;
                    }
                    _ => continue,
                }
                out.push(at);
                args.clear();
            }
        }
    }
    out
}

fn distance(a: Point2, b: Point2) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// `SAMPLES` points evenly spaced along the outline, wound the same way for every shape.
fn resample(outline: &[Point2]) -> Polygon {
    let count = outline.len();
    if count == 0 {
        return vec![(12., 12.); SAMPLES];
    }
    let edge = |i: usize| (outline[i], outline[(i + 1) % count]);
    let total: f32 = (0..count).map(|i| distance(edge(i).0, edge(i).1)).sum();
    let mut points = Vec::with_capacity(SAMPLES);
    let (mut index, mut passed) = (0, 0.);
    for sample in 0..SAMPLES {
        let target = total * sample as f32 / SAMPLES as f32;
        while index + 1 < count && passed + distance(edge(index).0, edge(index).1) < target {
            passed += distance(edge(index).0, edge(index).1);
            index += 1;
        }
        let (a, b) = edge(index);
        let length = distance(a, b);
        let t = if length > 0. {
            ((target - passed) / length).clamp(0., 1.)
        } else {
            0.
        };
        points.push((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
    }
    let area: f32 = (0..SAMPLES)
        .map(|i| {
            let (a, b) = (points[i], points[(i + 1) % SAMPLES]);
            a.0 * b.1 - b.0 * a.1
        })
        .sum();
    if area < 0. {
        points.reverse();
    }
    points
}

fn centroid(polygon: &[Point2]) -> Point2 {
    let n = polygon.len().max(1) as f32;
    let (x, y) = polygon
        .iter()
        .fold((0., 0.), |sum, p| (sum.0 + p.0, sum.1 + p.1));
    (x / n, y / n)
}

/// `target` rotated so that its points travel the least from `source`.
fn align(source: &[Point2], target: &mut Polygon) {
    let cost = |shift: usize| -> f32 {
        source
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let d = distance(*p, target[(i + shift) % target.len()]);
                d * d
            })
            .sum()
    };
    let best = (0..target.len())
        .min_by(|&a, &b| cost(a).total_cmp(&cost(b)))
        .unwrap_or(0);
    target.rotate_left(best);
}

/// What each sub-path turns into. A part without a partner splits off the last one (`split`),
/// or grows out of its own middle.
fn pair(from: &[Polygon], to: &[Polygon], split: bool) -> Vec<(Polygon, Polygon)> {
    (0..from.len().max(to.len()))
        .map(|i| {
            let partner = |own: &[Polygon], other: &[Polygon]| match own.get(i) {
                Some(polygon) => polygon.clone(),
                None => match own.last().filter(|_| split) {
                    Some(last) => last.clone(),
                    None => vec![centroid(&other[i]); SAMPLES],
                },
            };
            let a = partner(from, to);
            let mut b = partner(to, from);
            align(&a, &mut b);
            (a, b)
        })
        .collect()
}

fn blend(pairs: &[(Polygon, Polygon)], t: f32) -> Vec<Polygon> {
    pairs
        .iter()
        .map(|(a, b)| {
            a.iter()
                .zip(b)
                .map(|(a, b)| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t))
                .collect()
        })
        .collect()
}

struct State {
    shape: MorphShape,
    pairs: Rc<Vec<(Polygon, Polygon)>>,
    progress: Rc<Cell<f32>>,
    generation: usize,
}

/// A filled icon that morphs when its shape changes.
#[derive(IntoElement)]
pub struct MorphIcon {
    id: ElementId,
    shape: MorphShape,
    size: Pixels,
    color: Hsla,
}

impl MorphIcon {
    pub fn new(id: impl Into<ElementId>, shape: MorphShape, size: Pixels, color: Hsla) -> Self {
        Self {
            id: id.into(),
            shape,
            size,
            color,
        }
    }
}

impl RenderOnce for MorphIcon {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let shape = self.shape;
        let state = window.use_keyed_state(self.id, cx, |_, _| State {
            shape,
            pairs: Rc::new(Vec::new()),
            progress: Rc::new(Cell::new(1.)),
            generation: 0,
        });
        if state.read(cx).shape != shape {
            state.update(cx, |state, _| {
                let from = if state.progress.get() < 1. && !state.pairs.is_empty() {
                    blend(&state.pairs, state.progress.get())
                } else {
                    state.shape.outlines()
                };
                let split = matches!(shape, MorphShape::Play | MorphShape::Pause);
                state.pairs = Rc::new(pair(&from, &shape.outlines(), split));
                state.shape = shape;
                state.progress.set(0.);
                state.generation += 1;
            });
        }
        let state = state.read(cx);
        let (size, color, asset) = (self.size, self.color, shape.asset());
        let still = move || svg().path(asset).size(size).text_color(color);
        let holder = div().flex_none().size(size);
        if state.generation == 0 {
            return holder.child(still()).into_any_element();
        }
        let pairs = state.pairs.clone();
        let progress = state.progress.clone();
        holder
            .with_spring(
                ("morph", state.generation),
                SpringAnimation::new(SpringConfig::new(420., 36., 1.))
                    .to(1.)
                    .from(0.),
                move |holder, t: f32| {
                    progress.set(t.clamp(0., 1.));
                    if (t - 1.).abs() < 0.002 {
                        progress.set(1.);
                        return holder.child(still());
                    }
                    let pairs = pairs.clone();
                    holder.child(
                        canvas(
                            |_, _, _| (),
                            move |bounds, (), window, _| {
                                let unit = f32::from(bounds.size.width) / 24.;
                                for polygon in blend(&pairs, t) {
                                    let mut path = PathBuilder::fill();
                                    for (i, (x, y)) in polygon.into_iter().enumerate() {
                                        let at = bounds.origin + point(px(x * unit), px(y * unit));
                                        if i == 0 {
                                            path.move_to(at);
                                        } else {
                                            path.line_to(at);
                                        }
                                    }
                                    path.close();
                                    if let Ok(path) = path.build() {
                                        window.paint_path(path, color);
                                    }
                                }
                            },
                        )
                        .size_full(),
                    )
                },
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outlines_stay_inside_the_box_and_pairs_match_up() {
        for shape in [
            MorphShape::Play,
            MorphShape::Pause,
            MorphShape::VolumeMute,
            MorphShape::VolumeLow,
            MorphShape::VolumeHigh,
        ] {
            for polygon in shape.outlines() {
                assert_eq!(polygon.len(), SAMPLES);
                assert!(
                    polygon
                        .iter()
                        .all(|p| (0. ..=24.).contains(&p.0) && (0. ..=24.).contains(&p.1)),
                    "{shape:?}"
                );
            }
        }
        let pairs = pair(
            &MorphShape::Play.outlines(),
            &MorphShape::Pause.outlines(),
            true,
        );
        assert_eq!(pairs.len(), 2);
    }
}
