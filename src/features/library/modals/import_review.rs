//! `ImportReviewModal.tsx`: approve or skip the matches of an import.

use std::{collections::HashSet, rc::Rc};

use gpui::{
    AnyElement, Context, FontWeight, IntoElement, ListAlignment, ListState, Render, SharedString,
    Subscription, Window, div, list, prelude::*, px, svg,
};

use super::close;
use crate::{
    features::library::local::text::counted,
    i18n::{t, t_with},
    models::Track,
    player::{Player, PlayerStatus},
    state::{Import, import_store::ImportReview},
    theme::{ActiveTheme as _, radius, text},
    ui::{CoverImage, Dialog, DialogActions, DialogButton, Skeleton, UsageOverview, UsageSegment},
    util::format,
};

/// Card heights with and without a candidate, and the space between cards.
const CARD: f32 = 115.;
const EMPTY_CARD: f32 = 101.;
const GAP: f32 = 10.;

/// The dialog of one waiting import job.
pub(super) struct ImportReviewDialog {
    job_id: String,
    items: Rc<Vec<ImportReview>>,
    skipped: HashSet<String>,
    list: ListState,
    _subscriptions: Vec<Subscription>,
}

impl ImportReviewDialog {
    pub(super) fn new(job_id: String, cx: &mut Context<Self>) -> Self {
        let import = Import::global(cx);
        let player = Player::global(cx);
        let subscriptions = vec![
            cx.observe(&import, |this, _, cx| this.load(cx)),
            cx.observe(&player, |_, _, cx| cx.notify()),
        ];
        let mut this = Self {
            job_id,
            items: Rc::default(),
            skipped: HashSet::new(),
            list: ListState::new(0, ListAlignment::Top, px(300.)),
            _subscriptions: subscriptions,
        };
        this.load(cx);
        this
    }

    fn job_matches(&self, import: &Import) -> bool {
        import.job.as_ref().is_some_and(|job| job.id == self.job_id)
    }

    /// Takes the review items of the job, each once.
    fn load(&mut self, cx: &mut Context<Self>) {
        let import = Import::global(cx).read(cx);
        let mut seen = HashSet::new();
        let items: Vec<ImportReview> = if self.job_matches(import) {
            import
                .review_items
                .iter()
                .filter(|item| seen.insert(item.id.clone()))
                .cloned()
                .collect()
        } else {
            Vec::new()
        };
        if *self.items != items {
            self.skipped = items
                .iter()
                .filter(|item| item.proposed_track.is_none() || !item.likely)
                .map(|item| item.id.clone())
                .collect();
            self.list.reset(items.len());
            self.items = Rc::new(items);
        }
        cx.notify();
    }

    fn approved(&self) -> Vec<(usize, Track)> {
        self.items
            .iter()
            .filter(|item| !self.skipped.contains(&item.id))
            .filter_map(|item| Some((item.position, item.proposed_track.clone()?)))
            .collect()
    }

    fn finish(&mut self, decided: Vec<(usize, Track)>, cx: &mut Context<Self>) {
        let import = Import::global(cx);
        if self.job_matches(import.read(cx)) {
            import.update(cx, |import, cx| import.finalize(decided, cx));
        }
        close(cx);
    }

    fn select(&mut self, approve: bool, cx: &mut Context<Self>) {
        self.skipped = self
            .items
            .iter()
            .filter(|item| !approve || item.proposed_track.is_none())
            .map(|item| item.id.clone())
            .collect();
        cx.notify();
    }

    fn toggle_play(track: &Track, cx: &mut Context<Self>) {
        let player = Player::global(cx);
        let current = player
            .read(cx)
            .current_track()
            .is_some_and(|now| now.id == track.id);
        let track = track.clone();
        player.update(cx, |player, cx| {
            if current {
                player.toggle_play_pause(cx);
            } else {
                let cover = Some(SharedString::from(track.cover_url().to_owned()));
                let queue = vec![track.clone()];
                player.play_track(track, queue, Some(t("import.review_title")), cover, cx);
            }
        });
    }

    fn card(&mut self, ix: usize, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(item) = self.items.get(ix).cloned() else {
            return div().into_any_element();
        };
        let colors = cx.colors().clone();
        let approved = !self.skipped.contains(&item.id);
        let last = ix + 1 == self.items.len();
        let missing = item.proposed_track.is_none();
        let header = div()
            .flex()
            .items_start()
            .justify_between()
            .gap(px(10.))
            .h(px(33.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .text_size(text::BODY)
                            .line_height(px(17.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(SharedString::from(item.source_title.clone())),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(text::CAPTION)
                            .line_height(px(16.))
                            .text_color(colors.text_tertiary)
                            .child(SharedString::from(item.source_artists.clone())),
                    ),
            )
            .when(missing, |header| {
                header.child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(px(4.))
                        .px(px(8.))
                        .py(px(3.))
                        .rounded(crate::theme::radius::CONTROL)
                        .bg(colors.fill)
                        .text_size(px(12.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors.text_secondary)
                        .child(
                            svg()
                                .path("icons/mingcute/information-line.svg")
                                .size(px(12.))
                                .text_color(colors.text_secondary),
                        )
                        .child(t("import.reason_no_catalog_candidates")),
                )
            });
        let body = match &item.proposed_track {
            Some(track) => self.candidate(ix, &item.id, track, approved, cx),
            None => div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.))
                .p(px(8.))
                .h(px(34.))
                .rounded(radius::CONTROL)
                .bg(colors.fill_subtle)
                .text_size(text::CAPTION)
                .text_color(colors.text_tertiary)
                .child(t("import.no_candidate_found"))
                .child(
                    div()
                        .px(px(8.))
                        .rounded(crate::theme::radius::CONTROL)
                        .bg(colors.fill)
                        .text_size(px(12.))
                        .child(t("import.skipped")),
                )
                .into_any_element(),
        };
        div()
            .w_full()
            .px(px(8.))
            .when(!last, |d| d.pb(px(GAP)))
            .child(
                div()
                    .id(("review", ix))
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .p(px(12.))
                    .rounded(radius::ITEM)
                    .bg(colors.fill)
                    .when(!approved, |card| card.opacity(0.6).hover(|s| s.opacity(1.)))
                    .child(header)
                    .child(body),
            )
            .into_any_element()
    }

    fn candidate(
        &self,
        ix: usize,
        item_id: &str,
        track: &Track,
        approved: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colors = cx.colors().clone();
        let state = Player::global(cx).read(cx);
        let current = state.current_track().is_some_and(|now| now.id == track.id);
        let playing = current && state.state().status == PlayerStatus::Playing;
        let played = track.clone();
        let cover = div()
            .id(("review-cover", ix))
            .group("review-cover")
            .relative()
            .flex_none()
            .size(px(38.))
            .rounded(radius::CONTROL)
            .bg(colors.fill)
            .cursor_pointer()
            .on_click(cx.listener(move |_, _, _, cx| Self::toggle_play(&played, cx)))
            .child(
                CoverImage::new(track.cover_url().to_owned())
                    .size(px(38.))
                    .radius(radius::CONTROL)
                    .fallback_icon("icons/mingcute/playlist-fill.svg"),
            )
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(radius::CONTROL)
                    .bg(cx.colors().bg_canvas.opacity(0.8))
                    .when(!current, |d| {
                        d.opacity(0.).group_hover("review-cover", |s| s.opacity(1.))
                    })
                    .child(
                        svg()
                            .path(if playing {
                                "icons/mingcute/pause-fill.svg"
                            } else {
                                "icons/mingcute/play-fill.svg"
                            })
                            .size(px(18.))
                            .text_color(cx.colors().text_primary),
                    ),
            );
        let decision = |approve: bool, icon: &'static str, label: &str, cx: &mut Context<Self>| {
            let active = approve == approved;
            let color = if active {
                colors.text_primary
            } else {
                colors.text_tertiary
            };
            let id = item_id.to_owned();
            div()
                .id((if approve { "approve" } else { "deny" }, ix))
                .flex()
                .items_center()
                .h_full()
                .gap(px(4.))
                .px(px(10.))
                .rounded(radius::CONTROL)
                .cursor_pointer()
                .text_size(text::CAPTION)
                .font_weight(FontWeight::MEDIUM)
                .text_color(color)
                .when(active, |d| d.bg(colors.fill_hover))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if approve {
                        this.skipped.remove(&id);
                    } else {
                        this.skipped.insert(id.clone());
                    }
                    cx.notify();
                }))
                .child(svg().path(icon).size(px(14.)).text_color(color))
                .child(t(label))
        };
        let approve = decision(true, "icons/mingcute/check-line.svg", "import.approve", cx);
        let deny = decision(false, "icons/mingcute/close-line.svg", "import.deny", cx);
        let time = (track.duration_ms > 0).then(|| format::duration(track.duration_ms));
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .p(px(8.))
            .h(px(48.))
            .rounded(radius::CONTROL)
            .bg(colors.fill_subtle)
            .child(
                div()
                    .flex()
                    .items_center()
                    .flex_1()
                    .min_w_0()
                    .gap(px(10.))
                    .child(cover)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .text_size(text::BODY)
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(SharedString::from(track.title.clone())),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.))
                                    .text_size(px(12.))
                                    .text_color(colors.text_tertiary)
                                    .child(div().truncate().child(track.artists_line()))
                                    .children(time.map(|time| {
                                        div()
                                            .flex()
                                            .flex_none()
                                            .items_center()
                                            .gap(px(2.))
                                            .child(
                                                svg()
                                                    .path("icons/mingcute/time-line.svg")
                                                    .size(px(10.))
                                                    .text_color(colors.text_tertiary),
                                            )
                                            .child(time)
                                    })),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .h(px(30.))
                    .p(px(3.))
                    .rounded(radius::ITEM)
                    .bg(colors.fill)
                    .child(approve)
                    .child(deny),
            )
            .into_any_element()
    }
}

impl Render for ImportReviewDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.colors().clone();
        let import = Import::global(cx).read(cx);
        let matches = self.job_matches(import);
        let loading = matches && import.is_polling();
        let matched = if matches {
            import.approved_tracks.len()
        } else {
            0
        };
        let count = self.items.len();
        let approved = self.approved().len();
        let skipped = count - approved;
        let empty = count == 0;

        let link = |id: &'static str, key: &str, approve: bool, cx: &mut Context<Self>| {
            div()
                .id(id)
                .px(px(8.))
                .py(px(4.))
                .rounded(radius::CONTROL)
                .cursor_pointer()
                .text_size(text::CAPTION)
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors.text_secondary)
                .hover(|s| s.bg(colors.fill).text_color(colors.text_primary))
                .on_click(cx.listener(move |this, _, _, cx| this.select(approve, cx)))
                .child(t(key))
        };
        let selection = (!empty && !loading).then(|| {
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(6.))
                .pt(px(2.))
                .child(link("select-all", "import.select_all", true, cx))
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(colors.text_tertiary)
                        .child("•"),
                )
                .child(link("deselect-all", "import.deselect_all", false, cx))
        });
        let header = div()
            .flex()
            .items_start()
            .justify_between()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(4.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .text_size(text::HEADING)
                            .font_weight(FontWeight::MEDIUM)
                            .child(t("import.review_title"))
                            .when(!empty, |title| {
                                title.child(
                                    div()
                                        .px(px(8.))
                                        .py(px(2.))
                                        .rounded(crate::theme::radius::CONTROL)
                                        .bg(colors.fill)
                                        .text_size(text::CAPTION)
                                        .font_weight(FontWeight::NORMAL)
                                        .text_color(colors.text_secondary)
                                        .child(count.to_string()),
                                )
                            }),
                    )
                    .child(
                        div()
                            .text_size(text::BODY)
                            .text_color(colors.text_tertiary)
                            .child(t("import.review_description")),
                    ),
            )
            .children(selection);

        let overview = (!empty && !loading).then(|| {
            let add = matched + approved;
            let segment = |key: &'static str, value: usize, color, label: &str| UsageSegment {
                key: key.into(),
                value: value as f64,
                color,
                label: Some(t_with(label, &[("count", &value.to_string())])),
            };
            UsageOverview::new(
                "review-overview",
                add.to_string(),
                vec![
                    segment(
                        "matched",
                        matched,
                        colors.text_primary,
                        "import.overview_matched",
                    ),
                    segment(
                        "added",
                        approved,
                        colors.text_secondary,
                        "import.overview_added",
                    ),
                    segment(
                        "skipped",
                        skipped,
                        colors.text_tertiary.opacity(0.4),
                        "import.overview_skipped",
                    ),
                ],
            )
            .unit(counted("import.overview_unit", add))
            .meta(
                div()
                    .text_size(text::BODY)
                    .text_color(colors.text_tertiary)
                    .child(t_with(
                        "import.overview_review",
                        &[("count", &count.to_string())],
                    )),
            )
        });

        let content = if loading {
            div()
                .flex()
                .flex_col()
                .gap(px(GAP))
                .children((0..3usize).map(|i| {
                    Skeleton::new()
                        .id(("review-skeleton", i))
                        .w_full()
                        .h(px(CARD))
                        .rounded(radius::ITEM)
                }))
                .into_any_element()
        } else if empty {
            div()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .py(px(48.))
                .gap(px(10.))
                .text_color(colors.text_tertiary)
                .child(
                    svg()
                        .path("icons/mingcute/playlist-fill.svg")
                        .size(px(28.))
                        .text_color(colors.text_tertiary.opacity(0.7)),
                )
                .child(div().text_size(text::BODY).child(t("common.no_results")))
                .into_any_element()
        } else {
            let total: f32 = self
                .items
                .iter()
                .map(|item| {
                    GAP + if item.proposed_track.is_some() {
                        CARD
                    } else {
                        EMPTY_CARD
                    }
                })
                .sum::<f32>()
                - GAP;
            // what the window leaves beside the header, the summary and the buttons
            let room = f32::from(window.viewport_size().height) * 0.85 - 270.;
            let height = total.min(460.).min(room.max(140.));
            div()
                .mx(px(-8.))
                .child(
                    list(self.list.clone(), cx.processor(Self::card))
                        .w_full()
                        .h(px(height)),
                )
                .into_any_element()
        };

        let apply = format!("{} ({approved})", t("import.apply_decisions"));
        Dialog::new("import-review")
            .open(true)
            .max_width(px(540.))
            .on_close(|_, cx| close(cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .px(px(20.))
                    .pb(px(20.))
                    .child(header)
                    .children(overview)
                    .child(div().min_h(px(140.)).child(content))
                    .child(
                        DialogActions::new()
                            .mt(px(4.))
                            .child(
                                DialogButton::new("close")
                                    .label(t("common.close"))
                                    .on_click(|_, _, cx| close(cx)),
                            )
                            .child(
                                DialogButton::new("skip-all")
                                    .label(t("import.skip_all"))
                                    .disabled(loading || empty)
                                    .on_click(
                                        cx.listener(|this, _, _, cx| this.finish(Vec::new(), cx)),
                                    ),
                            )
                            .child(
                                DialogButton::new("apply")
                                    .primary()
                                    .label(apply)
                                    .disabled(loading || empty)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let decided = this.approved();
                                        this.finish(decided, cx)
                                    })),
                            ),
                    ),
            )
    }
}
