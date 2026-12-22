//! Port of `PixelMascot.tsx`: the dancing critter, drawn frame by frame.

use gpui::{Bounds, IntoElement, Rgba, Styled as _, canvas, fill, point, px, rgb, size};

type Frame = [&'static str; 8];

const REST: Frame = [
    "..............",
    "..............",
    "...XXXXXXXX...",
    "...XEXXXXEX...",
    ".XXXXXXXXXXXX.",
    "...XXXXXXXX...",
    "...XXXXXXXX...",
    "...X.X..X.X...",
];
const SQUISH: Frame = [
    "..............",
    "..............",
    "..............",
    "..XXXXXXXXXX..",
    "..XXEXXXXEXX..",
    "XXXXXXXXXXXXXX",
    "..XXXXXXXXXX..",
    "..X..X..X..X..",
];
const SWAY: Frame = [
    "..............",
    "..XXXXXXXX....",
    "X.XEXXXXEX....",
    "XXXXXXXXXXX...",
    "..XXXXXXXX.X..",
    "..XXXXXXXX....",
    "..X.X..X.X....",
    "..X.X..X.X....",
];
const SIDE: Frame = [
    "..............",
    "..............",
    "....XXXXXX....",
    "....XXXXEX....",
    "....XXXXXXXX..",
    "....XXXXXX....",
    "....XXXXXX....",
    "....X.X.X.X...",
];

pub const DANCE_STEP_MS: u64 = 160;
pub const TURN_STEP_MS: u64 = 90;
const TURN_STEPS: u64 = 4;
const BLINK_EVERY_ROUNDS: u64 = 4;
const IDLE_BLINK_EVERY_TICKS: u64 = 24;
/// Screen pixels per sprite pixel.
const PIXEL: f32 = 2.;
pub const WIDTH: f32 = 14. * PIXEL;
pub const HEIGHT: f32 = 8. * PIXEL;

/// One drawn pose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pose {
    frame: &'static Frame,
    mirrored: bool,
    /// Eyes shut.
    blink: bool,
    /// Pixels above the resting place.
    pub lift: u8,
}

fn pose(frame: &'static Frame) -> Pose {
    Pose {
        frame,
        mirrored: false,
        blink: false,
        lift: 0,
    }
}

/// The pose `dance_ms` after the dance (or the standing still) began, `turn_ms` after the last hop.
pub fn pose_at(dancing: bool, dance_ms: u64, turn_ms: Option<u64>) -> Pose {
    if let Some(turn_ms) = turn_ms.filter(|ms| *ms < TURN_STEP_MS * TURN_STEPS) {
        // side on, back (no eyes), the other side, front; the hop moves in whole steps
        let mut turned = match turn_ms / TURN_STEP_MS {
            0 => pose(&SIDE),
            1 => Pose {
                blink: true,
                ..pose(&REST)
            },
            2 => Pose {
                mirrored: true,
                ..pose(&SIDE)
            },
            _ => pose(&REST),
        };
        let t = turn_ms as f32 / (TURN_STEP_MS * TURN_STEPS) as f32;
        let t = (t * 4.).round() / 4.;
        let height = 1. - (t * 2. - 1.).abs();
        turned.lift = (height * 4. * PIXEL).round() as u8;
        return turned;
    }
    let tick = dance_ms / DANCE_STEP_MS;
    if !dancing {
        let blink = tick % IDLE_BLINK_EVERY_TICKS == IDLE_BLINK_EVERY_TICKS - 1;
        return Pose {
            blink,
            ..pose(&REST)
        };
    }
    let blink = (tick / 6) % BLINK_EVERY_ROUNDS == BLINK_EVERY_ROUNDS - 1;
    match tick % 6 {
        0 | 3 => pose(&SQUISH),
        1 => pose(&SWAY),
        4 => Pose {
            mirrored: true,
            ..pose(&SWAY)
        },
        _ => Pose {
            blink,
            ..pose(&REST)
        },
    }
}

/// The sprite, `WIDTH` by `HEIGHT`.
pub fn mascot(pose: Pose) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let body: Rgba = rgb(0xd97757);
            let eye: Rgba = rgb(0x000000);
            for (y, row) in pose.frame.iter().enumerate() {
                for (x, cell) in row.bytes().enumerate() {
                    let color = match cell {
                        b'X' => body,
                        b'E' if pose.blink => body,
                        b'E' => eye,
                        _ => continue,
                    };
                    let x = if pose.mirrored { 13 - x } else { x };
                    let origin = bounds.origin + point(px(x as f32 * PIXEL), px(y as f32 * PIXEL));
                    window.paint_quad(fill(Bounds::new(origin, size(px(PIXEL), px(PIXEL))), color));
                }
            }
        },
    )
    .w(px(WIDTH))
    .h(px(HEIGHT))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hops_once_then_dances() {
        assert_eq!(pose_at(true, 0, Some(180)).lift, 8);
        assert_eq!(pose_at(true, 0, Some(1000)), pose(&SQUISH));
        assert!(pose_at(false, DANCE_STEP_MS * 23, None).blink);
    }
}
