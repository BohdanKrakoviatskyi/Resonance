//! Prints the window: which two inks it wears, and the change from one cover's to the next.

use std::time::{Duration, Instant};

use gpui::{App, Task};

use super::{Accent, accent_store::FROM_COVER};
use crate::{
    inks::{self, Print},
    models::Track,
    player::Player,
    theme::{ActiveTheme as _, Theme},
    util::ease,
};

/// One pass of the press. Long enough to be seen, short enough not to wait for.
const PASS: Duration = Duration::from_millis(420);
const FRAME: Duration = Duration::from_millis(16);

/// The inks of the playing song's cover.
pub struct Press {
    cover: Option<String>,
    /// Of `cover`; stays while the next one is read.
    sleeve: Option<Print>,
    /// Where the window is going, once a pass has run.
    target: Option<Print>,
    load: Option<Task<()>>,
    pass: Option<Task<()>>,
    running: bool,
}

impl Press {
    /// The inks are between two covers right now.
    pub fn is_running(&self) -> bool {
        self.running
    }

    /// What the playing song's cover asks for, whatever the setting.
    pub fn sleeve(&self) -> Print {
        self.sleeve.unwrap_or_else(Print::house)
    }
}

global_store!(Press);

impl Default for Press {
    fn default() -> Self {
        Self {
            cover: None,
            sleeve: None,
            target: None,
            load: None,
            pass: None,
            running: false,
        }
    }
}

/// The print the settings and the playing song ask for.
fn wanted(cx: &App) -> Print {
    let accent = Accent::global(cx).read(cx).accent();
    if accent == FROM_COVER {
        Press::global(cx).read(cx).sleeve()
    } else {
        super::accent_store::print_of(accent)
    }
}

fn wear(print: Print, cx: &mut App) {
    let theme = cx.theme();
    if theme.print == print {
        return;
    }
    cx.set_global(Theme::printed(theme.mode, theme.is_dark, print));
    cx.refresh_windows();
}

/// Runs the press towards the wanted print.
fn reprint(cx: &mut App) {
    let to = wanted(cx);
    let press = Press::global(cx);
    if press.read(cx).target == Some(to) {
        return;
    }
    // the first print is simply there
    let first = press.read(cx).target.is_none();
    press.update(cx, |press, _| {
        press.target = Some(to);
        press.pass = None;
        press.running = false;
    });
    let from = cx.theme().print;
    if first || cx.reduce_motion() {
        wear(to, cx);
        return;
    }
    let pass = cx.spawn(async move |cx| {
        let started = Instant::now();
        loop {
            let t = (started.elapsed().as_secs_f32() / PASS.as_secs_f32()).min(1.);
            cx.update(|cx| {
                if t >= 1. {
                    Press::global(cx).update(cx, |press, _| press.running = false);
                }
                wear(from.mix(to, ease::out_quint_ui()(t)), cx);
            });
            if t >= 1. {
                break;
            }
            cx.background_executor().timer(FRAME).await;
        }
    });
    press.update(cx, |press, _| {
        press.pass = Some(pass);
        press.running = true;
    });
}

/// Reads the playing cover when it changed.
fn follow(cx: &mut App) {
    let cover = Player::global(cx)
        .read(cx)
        .current_track()
        .map(Track::cover_url)
        .filter(|url| !url.is_empty())
        .map(str::to_owned);
    let press = Press::global(cx);
    if cover == press.read(cx).cover {
        return;
    }
    let load = cover.clone().map(|url| {
        cx.spawn(async move |cx| {
            let answer = inks::of_cover(url).await;
            cx.update(|cx| {
                let print = answer.unwrap_or_else(|error| {
                    log::debug!("cover inks: {error}");
                    Print::house()
                });
                Press::global(cx).update(cx, |press, _| press.sleeve = Some(print));
                reprint(cx);
            });
        })
    });
    let bare = load.is_none();
    press.update(cx, |press, _| {
        press.cover = cover;
        press.load = load;
        if bare {
            press.sleeve = None;
        }
    });
    if bare {
        reprint(cx);
    }
}

/// Follows the player and the color setting. Call after the player is there.
pub fn init(cx: &mut App) {
    let player = Player::global(cx);
    cx.observe(&player, |_, cx| follow(cx)).detach();
    let accent = Accent::global(cx);
    cx.observe(&accent, |_, cx| reprint(cx)).detach();
    follow(cx);
    reprint(cx);
}
