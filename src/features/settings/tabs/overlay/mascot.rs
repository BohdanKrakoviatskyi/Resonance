//! `PixelMascot.tsx`: the pixel critter on the easter egg's card.

use std::time::{Duration, Instant};

use gpui::{Context, IntoElement, Render, Subscription, Task, Window, div, prelude::*, px, rgb};

use crate::{
    player::{Player, PlayerStatus},
    state::OverlaySettings,
};

/// Screen pixels per sprite pixel.
pub const PIXEL: f32 = 3.;
const COLS: usize = 14;
const ROWS: usize = 8;

type Frame = [&'static str; ROWS];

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

/// A frame as drawn, mirrored, or with its eyes shut.
#[derive(Clone, Copy)]
struct Pose {
    frame: Frame,
    mirrored: bool,
    blink: bool,
}

const fn pose(frame: Frame) -> Pose {
    Pose {
        frame,
        mirrored: false,
        blink: false,
    }
}

const DANCE: [Pose; 6] = [
    pose(SQUISH),
    pose(SWAY),
    pose(REST),
    pose(SQUISH),
    Pose {
        frame: SWAY,
        mirrored: true,
        blink: false,
    },
    pose(REST),
];
/// Side on, its back, the other side, front again.
const TURN: [Pose; 4] = [
    pose(SIDE),
    Pose {
        frame: REST,
        mirrored: false,
        blink: true,
    },
    Pose {
        frame: SIDE,
        mirrored: true,
        blink: false,
    },
    pose(REST),
];
const TURN_STEP_MS: u128 = 90;
const DANCE_STEP_MS: u128 = 160;
const BLINK_EVERY_ROUNDS: u128 = 4;
const IDLE_BLINK_EVERY_TICKS: u128 = 24;
const REDRAW: Duration = Duration::from_millis(30);

fn dance_pose(tick: u128, dancing: bool) -> Pose {
    let shut = Pose {
        blink: true,
        ..pose(REST)
    };
    if !dancing {
        return if tick % IDLE_BLINK_EVERY_TICKS == IDLE_BLINK_EVERY_TICKS - 1 {
            shut
        } else {
            pose(REST)
        };
    }
    let step = (tick % DANCE.len() as u128) as usize;
    let round = tick / DANCE.len() as u128;
    // the sprite at rest is at steps 2 and 5
    if step % 3 == 2 && round % BLINK_EVERY_ROUNDS == BLINK_EVERY_ROUNDS - 1 {
        shut
    } else {
        DANCE[step]
    }
}

/// Dances while music plays and it is switched on; hops and turns round on every switch.
pub struct Mascot {
    on: bool,
    dancing: bool,
    since: Instant,
    hopped: Instant,
    _redraw: Task<()>,
    _subscriptions: [Subscription; 2],
}

impl Mascot {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let subscriptions = [
            cx.observe(&OverlaySettings::global(cx), |this: &mut Self, _, cx| {
                this.sync(cx)
            }),
            cx.observe(&Player::global(cx), |this: &mut Self, _, cx| this.sync(cx)),
        ];
        let redraw = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(REDRAW).await;
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    return;
                }
            }
        });
        let mut this = Self {
            on: OverlaySettings::global(cx).read(cx).values().mascot,
            dancing: false,
            since: Instant::now(),
            hopped: Instant::now(),
            _redraw: redraw,
            _subscriptions: subscriptions,
        };
        this.sync(cx);
        this
    }

    fn sync(&mut self, cx: &mut Context<Self>) {
        let on = OverlaySettings::global(cx).read(cx).values().mascot;
        let playing = Player::global(cx).read(cx).state().status == PlayerStatus::Playing;
        if on != self.on {
            self.on = on;
            self.hopped = Instant::now();
        }
        if (on && playing) != self.dancing {
            self.dancing = on && playing;
            self.since = Instant::now();
        }
    }
}

impl Render for Mascot {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let turning = self.hopped.elapsed().as_millis();
        let turn = (turning / TURN_STEP_MS) as usize;
        let pose = TURN.get(turn).copied().unwrap_or_else(|| {
            dance_pose(
                self.since.elapsed().as_millis() / DANCE_STEP_MS,
                self.dancing,
            )
        });
        // up and back in four steps over the turn
        let progress = turning as f32 / (TURN_STEP_MS as f32 * TURN.len() as f32);
        let hop = if progress < 1. {
            let stepped = (progress * 4.).round() / 4.;
            -4. * PIXEL * (1. - (2. * stepped - 1.).abs())
        } else {
            0.
        };
        let cells = pose.frame.iter().enumerate().flat_map(|(y, row)| {
            row.bytes().enumerate().filter_map(move |(x, cell)| {
                let color = match cell {
                    b'X' => 0xd97757,
                    b'E' if pose.blink => 0xd97757,
                    b'E' => 0x000000,
                    _ => return None,
                };
                let column = if pose.mirrored { COLS - 1 - x } else { x };
                Some(
                    div()
                        .absolute()
                        .left(px(column as f32 * PIXEL))
                        .top(px(y as f32 * PIXEL))
                        .size(px(PIXEL))
                        .bg(rgb(color)),
                )
            })
        });
        div()
            .relative()
            .top(px(hop))
            .w(px(COLS as f32 * PIXEL))
            .h(px(ROWS as f32 * PIXEL))
            .children(cells)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_fit_the_sprite() {
        for pose in DANCE.iter().chain(&TURN) {
            assert!(pose.frame.iter().all(|row| row.len() == COLS));
        }
        assert!(dance_pose(23, false).blink);
        assert!(dance_pose(20, true).blink);
    }
}
