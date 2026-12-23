//! `ImportingPlaylistCard.tsx`.

use gpui::{
    AnyElement, App, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, Pixels,
    SharedString, StatefulInteractiveElement as _, Styled as _, div, prelude::FluentBuilder as _,
    px, relative, svg,
};

use super::ViewMode;
use crate::{
    i18n::{t, t_with},
    state::{
        Import,
        import_store::{ImportJob, ImportStatus},
    },
    theme::{ActiveTheme as _, font, radius, text},
    ui::{SegmentBar, Spinner, UsageSegment, pulse},
};

fn subtitle(job: &ImportJob) -> SharedString {
    let result = job.result;
    match job.status {
        ImportStatus::Queued => t("import.status_queued"),
        ImportStatus::Running if result.total > 0 => t_with(
            "import.status_running_progress",
            &[
                ("count", &(result.imported + result.skipped).to_string()),
                ("total", &result.total.to_string()),
            ],
        ),
        ImportStatus::Running => t("import.status_searching_sub"),
        ImportStatus::AwaitingDecision => t("import.status_awaiting_decision"),
        ImportStatus::Finalizing => t("import.status_finalizing_sub"),
        _ => t("import.status_searching"),
    }
}

fn dot(pulsing: bool, cx: &App) -> AnyElement {
    let dot = div()
        .flex_none()
        .size(px(6.))
        .rounded_full()
        .bg(cx.colors().text_primary);
    if pulsing {
        pulse("import-dot", dot).into_any_element()
    } else {
        dot.into_any_element()
    }
}

fn spinner(side: f32, cx: &App) -> Spinner {
    Spinner::new()
        .size(px(side))
        .thickness(px(2.))
        .color(cx.colors().text_primary)
        .track(cx.colors().text_tertiary.opacity(0.2))
}

/// "Review required" opens the review of the job.
pub(super) fn importing_card(
    job: &ImportJob,
    view: ViewMode,
    width: Pixels,
    cx: &App,
) -> AnyElement {
    let colors = cx.colors();
    let awaiting = job.status == ImportStatus::AwaitingDecision;
    let result = job.result;
    let progress = job.status == ImportStatus::Running && result.total > 0;
    let title: SharedString = job
        .title
        .clone()
        .filter(|title| !title.is_empty())
        .map(Into::into)
        .unwrap_or_else(|| t("import.active_import"));
    let status = div()
        .flex()
        .min_w_0()
        .items_center()
        .gap(px(if view == ViewMode::List { 6. } else { 5. }))
        .child(dot(!awaiting, cx))
        .child(div().min_w_0().truncate().child(subtitle(job)));
    let glyph = |side: f32, alpha: f32| {
        svg()
            .path("icons/mingcute/playlist-fill.svg")
            .size(px(side))
            .text_color(colors.text_tertiary.opacity(alpha))
    };
    let base = div()
        .id("importing-playlist")
        .opacity(if awaiting { 0.9 } else { 0.7 })
        .when(awaiting, |card| {
            card.cursor_pointer().on_click(|_, _, cx| {
                Import::global(cx).update(cx, |import, cx| import.open_review(cx));
            })
        });
    if view == ViewMode::List {
        let fill = colors.fill;
        return base
            .flex()
            .w_full()
            .items_center()
            .justify_between()
            .rounded(radius::CONTROL)
            .p(px(8.))
            .when(awaiting, |card| card.hover(move |s| s.bg(fill)))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap(px(16.))
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_center()
                            .size(px(48.))
                            .rounded(radius::CONTROL)
                            .bg(colors.fill)
                            .map(|cover| {
                                if awaiting {
                                    cover.child(glyph(22., 0.6))
                                } else {
                                    cover.child(spinner(20., cx))
                                }
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .gap(px(2.))
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(17.))
                                    .line_height(relative(1.2))
                                    .text_color(colors.text_primary)
                                    .child(title),
                            )
                            .child(
                                status
                                    .text_size(text::LABEL)
                                    .line_height(relative(1.2))
                                    .text_color(colors.text_secondary),
                            ),
                    ),
            )
            .when(awaiting, |card| {
                card.child(
                    div()
                        .flex_none()
                        .rounded(crate::theme::radius::CONTROL)
                        .px(px(8.))
                        .py(px(3.))
                        .bg(colors.fill_hover)
                        .text_size(px(12.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors.text_primary)
                        .child(t("import.review_action")),
                )
            })
            .into_any_element();
    }
    let segment = |key: &'static str, value: usize, color| UsageSegment {
        key: key.into(),
        value: value as f64,
        color,
        label: None,
    };
    let cover = div()
        .relative()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .size(width)
        .overflow_hidden()
        .rounded(radius::CONTROL)
        .bg(colors.fill)
        .when(awaiting, |cover| {
            cover.child(glyph(44., 0.5)).child(
                div()
                    .absolute()
                    .top(px(8.))
                    .right(px(8.))
                    .rounded(crate::theme::radius::CONTROL)
                    .px(px(6.))
                    .py(px(2.))
                    .bg(colors.fill_hover)
                    .text_size(px(11.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(colors.text_primary)
                    .child(t("import.status_awaiting_decision")),
            )
        })
        .when(!awaiting && !progress, |cover| {
            cover.child(spinner(28., cx))
        })
        .when(progress, |cover| {
            cover.child(
                div()
                    .absolute()
                    .left(px(12.))
                    .right(px(12.))
                    .bottom(px(12.))
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(
                        div()
                            .flex()
                            .items_end()
                            .gap(px(5.))
                            .child(
                                div()
                                    .font_family(font::DISPLAY)
                                    .text_size(px(36.))
                                    .line_height(relative(1.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(colors.text_primary)
                                    .child(SharedString::from(
                                        (result.imported + result.skipped).to_string(),
                                    )),
                            )
                            .child(
                                div()
                                    .text_size(text::TITLE)
                                    .line_height(relative(1.1))
                                    .text_color(colors.text_tertiary)
                                    .child(SharedString::from(format!("/ {}", result.total))),
                            ),
                    )
                    .child(SegmentBar::new(
                        "import-progress",
                        vec![
                            segment("imported", result.imported, colors.text_primary),
                            segment("skipped", result.skipped, colors.text_tertiary.opacity(0.6)),
                            segment(
                                "left",
                                result
                                    .total
                                    .saturating_sub(result.imported + result.skipped),
                                colors.fill_hover,
                            ),
                        ],
                    )),
            )
        });
    base.flex()
        .flex_col()
        .gap(px(8.))
        .w(width)
        .child(cover)
        .child(
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .child(
                    div()
                        .truncate()
                        .text_size(text::LABEL)
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors.text_primary)
                        .child(title),
                )
                .child(
                    status
                        .text_size(text::BODY)
                        .text_color(colors.text_tertiary),
                ),
        )
        .into_any_element()
}
