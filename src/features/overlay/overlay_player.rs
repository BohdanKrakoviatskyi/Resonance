//! Port of `OverlayPlayer.tsx`: the card inside the overlay window.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use gpui::{
    Animation, AnimationExt as _, Context, FocusHandle, FontWeight, InteractiveElement as _,
    IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, ParentElement as _, Pixels, Render,
    RenderImage, ScrollEvent, SharedString, StatefulInteractiveElement as _, Styled as _,
    StyledImage as _, Subscription, Task, Window, div, img, prelude::FluentBuilder as _, px,
    relative, rgb, svg,
};

use super::{
    backdrop, glyphs,
    lyrics_tray::{LAST_LINE_MS, Tray, lyrics_tray},
    overlay_lyrics,
    pixel_mascot::{self, Pose},
};
use crate::{
    i18n,
    models::{LyricLine, Track},
    player::{Player, PlayerStatus, volume},
    runtime,
    state::{
        Library, LyricsPrefs, OverlaySettings, Shortcuts, lyrics_library,
        shortcut_matching::matches_shortcut, shortcuts_store::ShortcutScope,
    },
    theme::{self, ActiveTheme as _, font},
    ui::{CoverImage, ScrollableText},
    util::{blur, ease::cubic_bezier},
};

const CARD_HEIGHT: f32 = 48.;
const CONTROL_ICON: f32 = 18.;
/// Wheel scrubbing: 5 seconds a notch, the seek sent once the wheel rests this long.
const SCRUB_MS_PER_PIXEL: f32 = 50.;
const NOTCH: Pixels = px(100.);
const SCRUB_SETTLE: Duration = Duration::from_millis(220);
const KEY_SEEK_MS: u64 = 5_000;
const TICK: Duration = Duration::from_millis(33);

/// What the card shows.
#[derive(Clone, Default)]
pub struct Model {
    pub track: Option<Track>,
    pub playing: bool,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub liked: bool,
}

/// Parts of the frame that only time changes: the tick redraws when one of them does.
#[derive(Clone, Copy, PartialEq, Default)]
struct Clock {
    second: u64,
    line: Option<usize>,
    pose: Option<Pose>,
}

/// The overlay's content.
pub struct OverlayPlayer {
    focus: FocusHandle,
    hovered: bool,
    lyrics: Option<(String, Arc<Vec<LyricLine>>)>,
    lyrics_track: Option<String>,
    lyrics_task: Option<Task<()>>,
    backdrop: Option<Arc<RenderImage>>,
    backdrop_url: String,
    backdrop_task: Option<Task<()>>,
    scrub: Option<u64>,
    scrub_task: Option<Task<()>>,
    /// The progress fill's last step: from, to and its number.
    fill: (f32, f32, usize),
    tray_open: bool,
    slide: usize,
    swap: usize,
    line: (SharedString, i64, i64),
    previous_line: SharedString,
    line_key: Option<(String, Option<usize>)>,
    dance_since: Instant,
    dancing: bool,
    hop: Option<Instant>,
    clock: Clock,
    #[cfg(test)]
    pub preview: Option<Model>,
    _tick: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl OverlayPlayer {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let subscriptions = vec![
            cx.observe(&Player::global(cx), |this, _, cx| {
                this.load(cx);
                cx.notify();
            }),
            cx.observe(&OverlaySettings::global(cx), |this, _, cx| {
                this.load(cx);
                cx.notify();
            }),
            cx.observe(&Library::global(cx), |_, _, cx| cx.notify()),
            cx.observe(&crate::state::AccountLikes::global(cx), |_, _, cx| cx.notify()),
            cx.observe(&LyricsPrefs::global(cx), |_, _, cx| cx.notify()),
        ];
        let tick = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(TICK).await;
                if this.update(cx, |this, cx| this.tick(cx)).is_err() {
                    break;
                }
            }
        });
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let mut this = Self {
            focus,
            hovered: false,
            lyrics: None,
            lyrics_track: None,
            lyrics_task: None,
            backdrop: None,
            backdrop_url: String::new(),
            backdrop_task: None,
            scrub: None,
            scrub_task: None,
            fill: (0., 0., 0),
            tray_open: false,
            slide: 0,
            swap: 0,
            line: Default::default(),
            previous_line: SharedString::default(),
            line_key: None,
            dance_since: Instant::now(),
            dancing: false,
            hop: None,
            clock: Clock::default(),
            #[cfg(test)]
            preview: None,
            _tick: tick,
            _subscriptions: subscriptions,
        };
        this.load(cx);
        this
    }

    fn model(&self, cx: &Context<Self>) -> Model {
        #[cfg(test)]
        if let Some(preview) = &self.preview {
            return preview.clone();
        }
        let player = Player::global(cx).read(cx);
        let state = player.state();
        let track = player.current_track().cloned();
        let duration_ms = match state.duration_ms {
            0 => track.as_ref().map_or(0, |track| track.duration_ms),
            known => known,
        };
        Model {
            playing: state.status == PlayerStatus::Playing,
            position_ms: player.position_now(),
            duration_ms: duration_ms.max(1),
            liked: track
                .as_ref()
                .is_some_and(|track| crate::state::is_liked(&track.id, cx)),
            track,
        }
    }

    /// Fetches the artwork backdrop and the lyrics of a new track.
    fn load(&mut self, cx: &mut Context<Self>) {
        let track = self.model(cx).track;
        let url = track
            .as_ref()
            .map_or("", |track| track.cover_url())
            .to_owned();
        if url != self.backdrop_url {
            self.backdrop_url = url.clone();
            self.scrub = None;
            self.scrub_task = None;
            if url.is_empty() {
                self.backdrop = None;
                self.backdrop_task = None;
            } else {
                self.backdrop_task = Some(cx.spawn(async move |this, cx| {
                    let image = backdrop::load(url).await;
                    let _ = this.update(cx, |this, cx| {
                        this.backdrop = image
                            .inspect_err(|error| log::debug!("overlay backdrop: {error}"))
                            .ok();
                        cx.notify();
                    });
                }));
            }
        }

        let wanted = track
            .filter(|track| !track.is_local())
            .filter(|_| OverlaySettings::global(cx).read(cx).values().show_lyrics)
            .map(|track| track.id);
        if wanted == self.lyrics_track {
            return;
        }
        self.lyrics_track = wanted.clone();
        self.lyrics_task = wanted.map(|id| {
            cx.spawn(async move |this, cx| {
                let found = fetch_lyrics(id.clone()).await;
                let _ = this.update(cx, |this, cx| {
                    if let Some(lines) = found {
                        this.lyrics = Some((id, Arc::new(lines)));
                        cx.notify();
                    }
                });
            })
        });
    }

    /// The synced lines of the track on screen.
    fn lines(&self, model: &Model, cx: &Context<Self>) -> Option<Arc<Vec<LyricLine>>> {
        let track = model.track.as_ref()?;
        let shown = OverlaySettings::global(cx).read(cx).values().show_lyrics;
        self.lyrics
            .as_ref()
            .filter(|(id, _)| shown && *id == track.id)
            .map(|(_, lines)| lines.clone())
    }

    fn line_at(&self, model: &Model, cx: &Context<Self>) -> Option<usize> {
        let lines = self.lines(model, cx)?;
        let offset = model.track.as_ref().map_or(0, |track| {
            LyricsPrefs::global(cx).read(cx).offset(&track.id)
        });
        let position = self.scrub.unwrap_or(model.position_ms);
        overlay_lyrics::cursor(&lines, position as i64, offset)
    }

    fn pose(&self, model: &Model, cx: &Context<Self>) -> Option<Pose> {
        if !OverlaySettings::global(cx).read(cx).values().mascot || !self.tray_open {
            return None;
        }
        let since = |at: Instant| at.elapsed().as_millis() as u64;
        Some(pixel_mascot::pose_at(
            model.playing && self.scrub.is_none(),
            since(self.dance_since),
            self.hop.map(since),
        ))
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
        let model = self.model(cx);
        if model.track.is_none() {
            return;
        }
        let clock = Clock {
            second: model.position_ms / 1000,
            line: self.line_at(&model, cx),
            pose: self.pose(&model, cx),
        };
        // a long line scrolls smoothly while it is sung
        let scrolling = model.playing && self.tray_open && !self.line.0.is_empty();
        if clock != self.clock || scrolling {
            self.clock = clock;
            cx.notify();
        }
    }

    fn seek(&mut self, ms: u64, cx: &mut Context<Self>) {
        Player::global(cx).update(cx, |player, cx| player.seek(ms, cx));
    }

    fn scroll(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let model = self.model(cx);
        if model.track.is_none() {
            return;
        }
        // wheel up or right goes forward
        let delta = event.delta.pixel_delta(NOTCH);
        let (x, y) = (f32::from(delta.x), f32::from(delta.y));
        let delta = if x.abs() > y.abs() { -x } else { y };
        if delta == 0. {
            return;
        }
        let from = self.scrub.unwrap_or(model.position_ms) as f32;
        let next = (from + delta * SCRUB_MS_PER_PIXEL).clamp(0., model.duration_ms as f32) as u64;
        self.scrub = Some(next);
        self.scrub_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SCRUB_SETTLE).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(target) = this.scrub.take() {
                    this.seek(target, cx);
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }

    fn like(&mut self, cx: &mut Context<Self>) {
        let Some(track) = self.model(cx).track.filter(|track| !track.is_local()) else {
            return;
        };
        crate::features::player::controls::press_like(track, cx);
    }

    /// The miniplayer's own shortcuts, while the overlay has the keyboard.
    fn key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let shortcuts = Shortcuts::global(cx).read(cx);
        let Some(action) = shortcuts
            .bindings(ShortcutScope::Miniplayer)
            .iter()
            .find(|(_, keys)| matches_shortcut(&event.keystroke, keys))
            .map(|(action, _)| *action)
        else {
            return;
        };
        let step = shortcuts.volume_step();
        let repeats = shortcuts.volume_hold_repeats();
        cx.stop_propagation();
        let model = self.model(cx);
        let player = Player::global(cx);
        match action {
            "volumeUp" | "volumeDown" => {
                if event.is_held && !repeats {
                    return;
                }
                let direction = if action == "volumeUp" { 1 } else { -1 };
                player.update(cx, |player, cx| {
                    let gain = volume::step_gain(player.state().volume, direction, step);
                    player.set_volume(gain, cx);
                });
            }
            "focusMainWindow" => super::focus_main_window(cx),
            "playPause" => player.update(cx, |player, cx| player.toggle_play_pause(cx)),
            "seekBackward" => self.seek(model.position_ms.saturating_sub(KEY_SEEK_MS), cx),
            "seekForward" => {
                self.seek((model.position_ms + KEY_SEEK_MS).min(model.duration_ms), cx);
            }
            "likeTrack" => self.like(cx),
            "prevTrack" => player.update(cx, |player, cx| player.previous(cx)),
            "nextTrack" => player.update(cx, |player, cx| player.next(cx)),
            _ => {}
        }
    }

    /// Restarts the tray's animations when what it shows changes.
    fn follow_tray(&mut self, model: &Model, cx: &Context<Self>) -> Option<Tray> {
        let lines = self.lines(model, cx);
        let open = lines.is_some();
        if open != self.tray_open {
            self.tray_open = open;
            self.slide += 1;
        }
        if self.slide == 0 {
            return None;
        }
        if let Some(lines) = &lines {
            let id = model.track.as_ref().map_or("", |track| track.id.as_str());
            let offset = LyricsPrefs::global(cx).read(cx).offset(id);
            let at = self.line_at(model, cx);
            let key = Some((id.to_owned(), at));
            if key != self.line_key {
                if self.line_key.is_some() {
                    self.swap += 1;
                    self.hop = Some(Instant::now());
                }
                self.line_key = key;
                self.previous_line = self.line.0.clone();
            }
            let line = at.and_then(|at| lines.get(at));
            let start = line.map_or(0, |line| line.start_ms as i64 + offset);
            let end = at
                .and_then(|at| lines.get(at + 1))
                .map_or(start + LAST_LINE_MS, |next| next.start_ms as i64 + offset);
            let text = line.map_or("", overlay_lyrics::text);
            self.line = (SharedString::from(text.to_owned()), start, end);
        }
        let dancing = model.playing && self.scrub.is_none();
        if dancing != self.dancing {
            self.dancing = dancing;
            self.dance_since = Instant::now();
        }
        Some(Tray {
            open,
            slide: self.slide,
            swap: self.swap,
            line: self.line.0.clone(),
            previous: self.previous_line.clone(),
            start_ms: self.line.1,
            end_ms: self.line.2,
            position_ms: self.scrub.unwrap_or(model.position_ms) as i64,
            mascot: self.pose(model, cx),
        })
    }

    fn controls(&self, model: &Model, cx: &mut Context<Self>) -> impl IntoElement {
        let accent = cx.theme().dark_scope().accent_brand;
        let quiet = theme::white(0.7);
        let white = theme::white(1.);
        let control = |id: &'static str| {
            div()
                .id(id)
                .group(id)
                .flex()
                .flex_shrink_0()
                .size(px(30.))
                .items_center()
                .justify_center()
                .rounded(px(10.))
                .cursor_pointer()
                // a press on a button must not drag the window
                .on_mouse_down(MouseButton::Left, |_, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                })
        };
        let icon = |path: &'static str, size: f32, color: gpui::Hsla| {
            svg().path(path).size(px(size)).text_color(color)
        };
        // the glyphs are painted, so hover swaps between two layers
        let skip = |id: &'static str, back: bool| {
            control(id)
                .relative()
                .child(div().group_hover(id, |s| s.invisible()).child(glyphs::skip(
                    px(CONTROL_ICON),
                    quiet,
                    back,
                )))
                .child(
                    div()
                        .absolute()
                        .top(px(6.))
                        .left(px(6.))
                        .invisible()
                        .group_hover(id, |s| s.visible())
                        .child(glyphs::skip(px(CONTROL_ICON), white, back)),
                )
        };
        let local = model.track.as_ref().is_some_and(Track::is_local);
        let like = (!local).then(|| {
            let color = if model.liked { accent } else { quiet };
            let path = if model.liked {
                "icons/mingcute/heart-fill.svg"
            } else {
                "icons/mingcute/heart-line.svg"
            };
            let glyph = icon(path, CONTROL_ICON, color);
            control("overlay-like")
                .child(if model.liked {
                    glyph
                } else {
                    glyph.group_hover("overlay-like", move |s| s.text_color(white))
                })
                .on_click(cx.listener(|this, _, _, cx| this.like(cx)))
        });
        let toggle = control("overlay-play")
            .child(div().when(!model.playing, |s| s.ml(px(2.))).child(icon(
                if model.playing {
                    "icons/mingcute/pause-fill.svg"
                } else {
                    "icons/mingcute/play-fill.svg"
                },
                CONTROL_ICON + 2.,
                white,
            )))
            .on_click(|_, _, cx| {
                Player::global(cx).update(cx, |player, cx| player.toggle_play_pause(cx));
            });
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(px(2.))
            .pl(px(4.))
            .children(like)
            .child(skip("overlay-previous", true).on_click(|_, _, cx| {
                Player::global(cx).update(cx, |player, cx| player.previous(cx));
            }))
            .child(toggle)
            .child(skip("overlay-next", false).on_click(|_, _, cx| {
                Player::global(cx).update(cx, |player, cx| player.next(cx));
            }))
    }

    fn info(&self, model: &Model, cx: &mut Context<Self>) -> impl IntoElement {
        let track = model.track.as_ref();
        let cover = track.map_or("", |track| track.cover_url()).to_owned();
        let id = track.map_or("none", |track| track.id.as_str()).to_owned();
        let title: SharedString = track.map_or_else(
            || i18n::t("player.nothing_playing"),
            |track| track.title.clone().into(),
        );
        let artist: SharedString = track.map(Track::artists_line).unwrap_or_default().into();
        let art = div()
            .flex()
            .flex_shrink_0()
            .size(px(38.))
            .items_center()
            .justify_center()
            .rounded(px(10.))
            .bg(rgb(0x16161a))
            .map(|art| {
                if cover.is_empty() {
                    art.text_size(px(11.))
                        .text_color(theme::white(0.3))
                        .child("♪")
                } else {
                    art.child(CoverImage::new(cover).size(px(38.)).radius(px(10.)))
                }
            });
        let text = div()
            .relative()
            .flex()
            .flex_col()
            .justify_center()
            .child(
                ScrollableText::new(SharedString::from(format!("overlay-title-{id}")), title)
                    .parent_hovered(self.hovered)
                    .no_fade()
                    .text_size(theme::text::BODY)
                    .line_height(px(16.))
                    .text_color(theme::white(1.)),
            )
            .child(
                ScrollableText::new(SharedString::from(format!("overlay-artist-{id}")), artist)
                    .parent_hovered(self.hovered)
                    .no_fade()
                    .mt(px(1.))
                    .text_size(px(11.))
                    .line_height(px(14.))
                    .font_weight(FontWeight::LIGHT)
                    .text_color(theme::white(0.5)),
            )
            // the new title and artist come in from below
            .with_animation(
                SharedString::from(format!("overlay-text-{id}")),
                Animation::new(Duration::from_millis(260))
                    .with_easing(cubic_bezier(0.22, 1., 0.36, 1.)),
                |text, delta| text.top(px(4. * (1. - delta))).opacity(delta),
            );
        div()
            .id("overlay-info")
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(px(10.))
            .pr(px(8.))
            .overflow_hidden()
            .on_hover(cx.listener(|this, hovered, _, cx| {
                this.hovered = *hovered;
                cx.notify();
            }))
            // Windows moves a window by its drag area only
            .when(cfg!(target_os = "windows"), |info| {
                info.window_control_area(gpui::WindowControlArea::Drag)
            })
            .child(art)
            .child(div().flex_1().min_w_0().overflow_hidden().child(text))
    }
}

async fn fetch_lyrics(id: String) -> Option<Vec<LyricLine>> {
    let held = {
        let id = id.clone();
        blur::blocking(move || lyrics_library::read(&id))
            .await
            .ok()?
    };
    let now = chrono::Utc::now().timestamp_millis();
    let fresh = held
        .as_ref()
        .is_some_and(|held| !lyrics_library::needs_check(held, now));
    let lyrics = if fresh {
        held.map(|held| held.lyrics)
    } else {
        let asked = id.clone();
        match runtime::io(async move { crate::innertube::lyrics::fetch(asked).await }).await {
            Ok(Ok(lyrics)) => {
                let kept = lyrics.clone();
                let _ = blur::blocking(move || lyrics_library::store(&id, &kept)).await;
                Some(lyrics)
            }
            _ => held.map(|held| held.lyrics),
        }
    };
    // plain lyrics have no place in the tray
    lyrics
        .filter(|lyrics| lyrics.synced && !lyrics.lines.is_empty())
        .map(|lyrics| lyrics.lines)
}

impl Render for OverlayPlayer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let model = self.model(cx);
        let tray = self.follow_tray(&model, cx);

        // whole seconds while playing, the exact spot while scrubbing
        let shown = self.scrub.unwrap_or(model.position_ms / 1000 * 1000);
        let ratio = (shown as f32 / model.duration_ms.max(1) as f32).clamp(0., 1.);
        if ratio != self.fill.1 {
            self.fill = (self.fill.1, ratio, self.fill.2 + 1);
        }
        let (from, to, step) = self.fill;
        let glide = if self.scrub.is_some() { 200 } else { 600 };
        let progress = div()
            .absolute()
            .top_0()
            .bottom_0()
            .left_0()
            .rounded_l(px(16.))
            .when(to > 0.97, |fill| fill.rounded_r(px(16.)))
            .bg(theme::white(0.08))
            .with_animation(
                ("overlay-fill", step),
                Animation::new(Duration::from_millis(glide))
                    .with_easing(cubic_bezier(0.22, 1., 0.36, 1.)),
                move |fill, delta| fill.w(relative(from + (to - from) * delta)),
            );

        let card = div()
            .id("overlay-card")
            .relative()
            .w_full()
            .h(px(CARD_HEIGHT))
            .flex_shrink_0()
            .rounded(px(16.))
            .bg(rgb(0x0d0d10))
            .overflow_hidden()
            .on_scroll(cx.listener(Self::scroll))
            .on_mouse_down(MouseButton::Left, |event: &MouseDownEvent, window, cx| {
                if event.click_count < 2 {
                    window.start_window_move();
                } else if OverlaySettings::global(cx)
                    .read(cx)
                    .values()
                    .open_main_on_double_click
                {
                    super::focus_main_window(cx);
                }
            })
            .children(self.backdrop.clone().map(|image| {
                div()
                    .absolute()
                    .inset_0()
                    .child(
                        img(image)
                            .size_full()
                            .rounded(px(16.))
                            .object_fit(gpui::ObjectFit::Fill),
                    )
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .rounded(px(16.))
                            .bg(theme::black(0.45)),
                    )
            }))
            .child(progress)
            .child(
                div()
                    .relative()
                    .flex()
                    .size_full()
                    .items_center()
                    .justify_between()
                    .pl(px(5.))
                    .pr(px(10.))
                    .child(self.info(&model, cx))
                    .child(self.controls(&model, cx)),
            )
            // the card comes up as the window opens
            .with_animation(
                "overlay-card-in",
                Animation::new(Duration::from_millis(80))
                    .with_easing(cubic_bezier(0.16, 1., 0.3, 1.)),
                |card, delta| card.opacity(delta),
            );

        div()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .p(px(4.))
            .overflow_hidden()
            .font_family(font::SANS)
            .text_color(theme::white(1.))
            // under the card: painted first
            .children(tray.map(|tray| lyrics_tray(tray, window)))
            .child(card)
    }
}

#[cfg(test)]
mod tests;
