//! Test helper: draws a view without a window and saves a PNG.

use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use gpui::{
    AnyWindowHandle, App, AppContext as _, Context, Entity, HeadlessAppContext, IntoElement,
    Keystroke, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _,
    PlatformInput, Render, ScrollDelta, ScrollWheelEvent, Styled as _, Window, WindowAppearance,
    div, point, px, size,
};

use crate::{
    router::Router,
    state,
    theme::{ActiveTheme as _, Theme, ThemeMode, font},
};

/// The view under test on the app's canvas, with its fonts and colors.
struct Canvas<V>(Entity<V>);

impl<V: Render> Render for Canvas<V> {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .relative()
            .size_full()
            .bg(cx.colors().bg_canvas)
            .font_family(font::SANS)
            .text_color(cx.colors().text_primary)
            .child(self.0.clone())
    }
}

pub struct Snapshot {
    pub cx: HeadlessAppContext,
    pub window: AnyWindowHandle,
}

impl Snapshot {
    /// Starts the whole app state in a temporary data directory and opens `build`'s view.
    pub fn open<V: Render + 'static>(
        width: f32,
        height: f32,
        mode: ThemeMode,
        build: impl FnOnce(&mut Window, &mut App) -> Entity<V>,
    ) -> Self {
        let data = std::env::temp_dir().join(format!("liner-snapshot-{}", std::process::id()));
        // SAFETY: snapshots run with --test-threads=1, before anything reads the variable.
        unsafe { std::env::set_var("LINER_DATA_DIR", &data) };
        let mut cx = HeadlessAppContext::with_platform(
            text_system(),
            Arc::new(crate::assets::Assets),
            gpui_platform::current_headless_renderer,
        );
        cx.allow_parking();
        cx.update(|cx| {
            crate::assets::load_fonts(cx).expect("fonts load");
            cx.set_global(Theme::resolve(mode, WindowAppearance::Dark));
            Router::init(cx);
            state::init(cx);
            crate::ui::init_text_input(cx);
            crate::ui::init_toasts(cx);
            crate::player::Player::init(cx);
            state::press::init(cx);
            crate::bridge::init(cx);
        });
        let window = cx
            .open_window(size(px(width), px(height)), |window, cx| {
                let view = build(window, cx);
                cx.new(|_| Canvas(view))
            })
            .expect("the window opens")
            .into();
        Self { cx, window }
    }

    /// Lets tasks, requests and animations run for `time` of real time.
    pub fn settle(&mut self, time: Duration) {
        let end = Instant::now() + time;
        while Instant::now() < end {
            self.cx.run_until_parked();
            std::thread::sleep(Duration::from_millis(16));
            self.cx.advance_clock(Duration::from_millis(16));
        }
        self.cx.run_until_parked();
    }

    /// Changes something, e.g. opens a modal or fills a store.
    pub fn update<R>(&mut self, change: impl FnOnce(&mut Window, &mut App) -> R) -> R {
        self.cx
            .update_window(self.window, |_, window, cx| change(window, cx))
            .expect("the window is open")
    }

    fn send(&mut self, input: PlatformInput) {
        self.update(|window, cx| {
            window.dispatch_event(input, cx);
        });
        self.cx.run_until_parked();
        self.draw();
    }

    fn draw(&mut self) {
        self.update(|window, cx| {
            window.refresh();
            let _ = window.draw(cx);
        });
    }

    pub fn hover(&mut self, x: f32, y: f32) {
        self.send(PlatformInput::MouseMove(MouseMoveEvent {
            position: point(px(x), px(y)),
            ..Default::default()
        }));
    }

    pub fn click_with(&mut self, x: f32, y: f32, button: MouseButton, count: usize) {
        self.hover(x, y);
        let position = point(px(x), px(y));
        for click_count in 1..=count {
            self.send(PlatformInput::MouseDown(MouseDownEvent {
                button,
                position,
                click_count,
                ..Default::default()
            }));
            self.send(PlatformInput::MouseUp(MouseUpEvent {
                button,
                position,
                click_count,
                ..Default::default()
            }));
        }
    }

    pub fn click(&mut self, x: f32, y: f32) {
        self.click_with(x, y, MouseButton::Left, 1);
    }

    /// Presses at the first point, moves through the others and lets go at the last.
    pub fn drag(&mut self, points: &[(f32, f32)]) {
        let Some(&(x, y)) = points.first() else {
            return;
        };
        self.hover(x, y);
        self.send(PlatformInput::MouseDown(MouseDownEvent {
            button: MouseButton::Left,
            position: point(px(x), px(y)),
            click_count: 1,
            ..Default::default()
        }));
        let mut last = (x, y);
        for &(x, y) in &points[1..] {
            last = (x, y);
            self.send(PlatformInput::MouseMove(MouseMoveEvent {
                position: point(px(x), px(y)),
                pressed_button: Some(MouseButton::Left),
                ..Default::default()
            }));
            self.settle(Duration::from_millis(30));
        }
        self.send(PlatformInput::MouseUp(MouseUpEvent {
            button: MouseButton::Left,
            position: point(px(last.0), px(last.1)),
            click_count: 1,
            ..Default::default()
        }));
    }

    pub fn scroll(&mut self, x: f32, y: f32, dy: f32) {
        self.hover(x, y);
        self.send(PlatformInput::Scroll(ScrollWheelEvent {
            position: point(px(x), px(y)),
            delta: ScrollDelta::Pixels(point(px(0.), px(dy))),
            ..Default::default()
        }));
    }

    /// A key such as `escape` or `cmd-a`.
    pub fn key(&mut self, key: &str) {
        let key = Keystroke::parse(String::leak(key.to_owned())).expect("a valid key");
        self.update(|window, cx| {
            window.dispatch_keystroke(key, cx);
        });
        self.cx.run_until_parked();
        self.draw();
    }

    pub fn type_text(&mut self, text: &str) {
        for letter in text.chars() {
            self.key(&if letter == ' ' {
                "space".to_owned()
            } else {
                letter.to_string()
            });
        }
    }

    /// Draws and writes `$LINER_SNAPSHOTS/<name>.png` (`target/snapshots` by default).
    pub fn save(&mut self, name: &str) -> PathBuf {
        self.draw();
        let image = match self.cx.capture_screenshot(self.window) {
            Ok(image) => image,
            // GPUI has an offscreen renderer on macOS only; elsewhere the checks still run
            Err(error) if !cfg!(target_os = "macos") => {
                println!("no picture of {name}: {error}");
                return PathBuf::new();
            }
            Err(error) => panic!("the window is drawn: {error}"),
        };
        let dir = std::env::var_os("LINER_SNAPSHOTS")
            .map_or_else(|| PathBuf::from("target/snapshots"), PathBuf::from);
        std::fs::create_dir_all(&dir).expect("the directory is writable");
        let path = dir.join(format!("{name}.png"));
        image.save(&path).expect("the picture is written");
        path
    }
}

#[test]
#[ignore = "draws pictures"]
fn snapshot_ui_samples() {
    use crate::ui::{Button, CoverImage, Spinner};
    struct Samples;
    impl Render for Samples {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .flex()
                .gap(px(16.))
                .p(px(24.))
                .child(Button::new("play").child("Play Музыка"))
                .child(
                    CoverImage::new("https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg")
                        .size(px(96.))
                        .radius(crate::theme::radius::ITEM),
                )
                .child(Spinner::new())
        }
    }
    for (mode, name) in [
        (ThemeMode::Dark, "samples-dark"),
        (ThemeMode::Light, "samples-light"),
    ] {
        let mut shot = Snapshot::open(480., 160., mode, |_, cx| cx.new(|_| Samples));
        shot.settle(Duration::from_secs(3));
        println!("{}", shot.save(name).display());
    }
}

/// Real glyphs without the platform object, which only the main thread may create.
#[cfg(target_os = "macos")]
fn text_system() -> Arc<dyn gpui::PlatformTextSystem> {
    Arc::new(gpui_platform_apple::AppleTextSystem::new())
}

#[cfg(not(target_os = "macos"))]
fn text_system() -> Arc<dyn gpui::PlatformTextSystem> {
    gpui_platform::current_platform(true).text_system()
}
