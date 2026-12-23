//! `LocalDropZone.tsx`, `LocalDropStack.tsx` and `useAudioFileDrop.ts`: audio files and folders
//! dropped anywhere over the window.

use std::{path::PathBuf, time::Duration};

use gpui::{
    Animation, AnimationExt as _, Context, DragMoveEvent, ExternalPaths, FontWeight, Global,
    IntoElement, Render, Window, anchored, deferred, div, point, prelude::*, px,
};

use super::text::counted;
use crate::{
    i18n::t,
    state::{LocalTracks, local::LOCAL_AUDIO_EXTENSIONS},
    theme::{self, font},
    ui::{LibraryCover, LibraryCoverKind, ToastOptions, ToastVariant, show_toast},
};

/// Set once a zone covers the whole app, so the local page adds none of its own.
pub(super) struct AppWideDropZone;

impl Global for AppWideDropZone {}

/// The full window drop target; invisible until files are dragged over the window.
#[derive(Default)]
pub struct LocalDropZone {
    file_count: usize,
}

impl LocalDropZone {
    /// The one the shell mounts above every page.
    pub fn new(_: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.set_global(AppWideDropZone);
        Self::default()
    }

    fn drop_paths(&mut self, paths: &ExternalPaths, cx: &mut Context<Self>) {
        let audio: Vec<PathBuf> = paths
            .paths()
            .iter()
            .filter(|path| {
                path.is_dir()
                    || path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
                        LOCAL_AUDIO_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str())
                    })
            })
            .cloned()
            .collect();
        self.file_count = 0;
        if audio.is_empty() {
            if !paths.paths().is_empty() {
                show_toast(
                    cx,
                    t("library.local.unsupported"),
                    ToastVariant::Error,
                    ToastOptions::default(),
                );
            }
        } else {
            LocalTracks::global(cx).update(cx, |store, cx| store.import_paths(audio, cx));
        }
        cx.notify();
    }
}

impl Render for LocalDropZone {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let viewport = window.viewport_size();
        // no backdrop blur: the dimming is made denser
        let shade = theme::black(0.92);
        let zone = div()
            .id("local-drop-zone")
            .relative()
            .w(viewport.width)
            .h(viewport.height)
            .flex()
            .items_center()
            .justify_center()
            .opacity(0.)
            .drag_over::<ExternalPaths>(move |style, _, _, _| style.opacity(1.).bg(shade))
            .on_drag_move(
                cx.listener(|this, event: &DragMoveEvent<ExternalPaths>, _, cx| {
                    let count = event.drag(cx).paths().len();
                    if this.file_count != count {
                        this.file_count = count;
                        cx.notify();
                    }
                }),
            )
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| this.drop_paths(paths, cx)))
            .when(cx.has_active_drag(), |zone| {
                zone.child(ring()).child(message(self.file_count))
            });
        deferred(anchored().position(point(px(0.), px(0.))).child(zone)).with_priority(9999)
    }
}

/// The pulsing outline around the window.
fn ring() -> impl IntoElement {
    div()
        .absolute()
        .inset(px(10.))
        .rounded(crate::theme::radius::PANEL)
        .border_2()
        .border_color(theme::white(0.2))
        .with_animation(
            "drop-ring",
            Animation::new(Duration::from_millis(1800)).repeat(),
            |ring, t| ring.opacity(0.775 - 0.225 * (t * std::f32::consts::TAU).cos()),
        )
}

/// Up to three covers fanned behind each other; the front one bobs.
fn stack(file_count: usize) -> impl IntoElement {
    const FAN: [(f32, f32, f32); 2] = [(-34., 10., 0.55), (34., 8., 0.7)];
    let fanned = file_count.min(3).saturating_sub(1);
    let card = || {
        div()
            .absolute()
            .size(px(132.))
            .rounded(crate::theme::radius::XL2)
            .shadow(theme::shadow(20., 25., 0.25))
            .child(
                LibraryCover::new(LibraryCoverKind::LocalFiles).radius(crate::theme::radius::XL2),
            )
    };
    div()
        .relative()
        .size(px(132.))
        .children(
            FAN.iter()
                .take(fanned)
                .map(|(x, y, opacity)| card().left(px(*x)).top(px(*y)).opacity(*opacity)),
        )
        .child(
            card()
                .border_1()
                .border_color(theme::white(0.15))
                .with_animation(
                    "drop-bob",
                    Animation::new(Duration::from_millis(2400)).repeat(),
                    |card, t| card.top(px(-3. * (1. - (t * std::f32::consts::TAU).cos()))),
                ),
        )
}

fn message(file_count: usize) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(22.))
        .child(stack(file_count))
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(6.))
                .child(
                    div()
                        .font_family(font::DISPLAY)
                        .text_size(px(32.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::white(1.))
                        .child(t("library.local.drop_title")),
                )
                .child(
                    div()
                        .text_size(px(14.5))
                        .text_color(theme::white(0.6))
                        .child(t("library.local.drop_subtitle")),
                ),
        )
        .when(file_count > 0, |column| {
            column.child(
                div()
                    .rounded(crate::theme::radius::CONTROL)
                    .bg(theme::white(0.1))
                    .px(px(12.))
                    .py(px(5.))
                    .text_size(px(13.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme::white(0.85))
                    .child(counted("library.local.drop_count", file_count)),
            )
        })
}
