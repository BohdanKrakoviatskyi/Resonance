//! Port of `DailyMixesSection.tsx`, `DailyMixCard.tsx` and `useDailyMixActions.tsx`; without local
//! mixes the same cards show public playlists.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, AnyElement, App, Context, InteractiveElement as _, IntoElement,
    MouseButton, MouseDownEvent, ParentElement as _, Pixels, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

use super::{
    daily_mix_cover::DailyMixCover,
    daily_mixes::DailyMix,
    feed::Card,
    page::{HomePage, MenuTarget},
    section_heading::section_heading,
};
use crate::{
    features::collection::fetch_collection,
    i18n::t,
    innertube,
    models::Track,
    player::Player,
    router::{self, CollectionKind, Preview, Route},
    runtime,
    theme::{self, ActiveTheme as _, layout},
    ui::{ScrollableRow, ScrollableText, ToastOptions, ToastVariant, show_toast},
    util::ease,
};

/// A card of the row: a mix built here or a public playlist.
#[derive(Clone)]
pub enum Mix {
    Daily(DailyMix),
    Playlist(Card),
}

impl Mix {
    fn id(&self) -> &str {
        match self {
            Self::Daily(mix) => &mix.id,
            Self::Playlist(card) => &card.id,
        }
    }

    fn title(&self) -> &str {
        match self {
            Self::Daily(mix) => &mix.title,
            Self::Playlist(card) => &card.title,
        }
    }

    fn subtitle(&self) -> String {
        match self {
            Self::Daily(mix) => mix.artists.join(", "),
            Self::Playlist(card) => card.author.clone(),
        }
    }

    fn cover_url(&self) -> &str {
        match self {
            Self::Daily(mix) => mix.cover_url(),
            Self::Playlist(card) => &card.cover_url,
        }
    }
}

fn play(tracks: Vec<Track>, context: &str, cover: &str, cx: &mut App) {
    if tracks.is_empty() {
        return;
    }
    let context = SharedString::from(context.to_owned());
    let cover = SharedString::from(cover.to_owned());
    Player::global(cx).update(cx, |player, cx| {
        player.play_queue(tracks, 0, Some(context), Some(cover), cx)
    });
}

fn enqueue(tracks: Vec<Track>, title: &str, cx: &mut App) {
    if tracks.is_empty() {
        return;
    }
    let description = format!("{title} ({} {})", tracks.len(), t("library.tracks"));
    Player::global(cx).update(cx, |player, cx| {
        for track in tracks {
            player.add_to_queue(track, cx);
        }
    });
    show_toast(
        cx,
        t("common.added_to_queue"),
        ToastVariant::Checkmark,
        ToastOptions::default().description(description),
    );
}

impl HomePage {
    /// The menu actions; a playlist's tracks are asked for first.
    pub(super) fn run_mix(&mut self, mix: Mix, queue: bool, cx: &mut Context<Self>) {
        let apply = move |tracks: Vec<Track>, mix: &Mix, cx: &mut App| {
            if queue {
                enqueue(tracks, mix.title(), cx);
            } else {
                play(tracks, mix.title(), mix.cover_url(), cx);
            }
        };
        match &mix {
            Mix::Daily(daily) => apply(daily.tracks.clone(), &mix, cx),
            Mix::Playlist(card) => {
                let id = card.id.clone();
                self.playlist_task = Some(cx.spawn(async move |_, cx| {
                    let answer = runtime::io(fetch_collection(CollectionKind::Playlist, id)).await;
                    cx.update(
                        |cx| match answer.map_err(innertube::Error::from).and_then(|r| r) {
                            Ok(details) => {
                                let tracks = details
                                    .tracks
                                    .iter()
                                    .filter(|t| !t.unavailable)
                                    .cloned()
                                    .collect();
                                apply(tracks, &mix, cx);
                            }
                            Err(error) => {
                                show_toast(
                                    cx,
                                    t(error.message_key()),
                                    ToastVariant::Error,
                                    ToastOptions::default(),
                                );
                            }
                        },
                    );
                }));
            }
        }
    }

    fn mix_card(&self, index: usize, mix: Mix, side: Pixels, cx: &mut Context<Self>) -> AnyElement {
        let group = SharedString::from(format!("home-mix-{index}"));
        let hovered = self.hovered_mix == Some(index);
        let menu_mix = mix.clone();
        let title = SharedString::from(mix.title().to_owned());
        let subtitle = mix.subtitle();
        div()
            .id(group.clone())
            .group(group.clone())
            .flex_none()
            .w(side)
            .cursor_pointer()
            .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                this.hovered_mix = over.then_some(index);
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.open_menu(MenuTarget::Mix(menu_mix.clone()), event.position, cx);
                }),
            )
            .child(DailyMixCover::new(
                mix.cover_url().to_owned(),
                (index + 1).to_string(),
                side,
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .mt(px(8.))
                    .child(
                        div()
                            .truncate()
                            .text_size(theme::text::LABEL)
                            .line_height(px(20.))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(cx.colors().text_primary)
                            .child(title.clone()),
                    )
                    .child(
                        ScrollableText::new(
                            SharedString::from(format!("{group}-artists")),
                            subtitle.clone(),
                        )
                        .parent_hovered(hovered)
                        .h(px(19.5))
                        .text_size(theme::text::BODY)
                        .line_height(px(19.5))
                        .text_color(cx.colors().text_tertiary),
                    ),
            )
            .on_click(cx.listener(move |_, _, _, cx| {
                router::navigate(
                    Route::Collection {
                        kind: CollectionKind::Playlist,
                        id: mix.id().to_owned().into(),
                        preview: Preview {
                            title: Some(title.clone()),
                            subtitle: Some(subtitle.clone().into()),
                            cover_url: Some(mix.cover_url().to_owned().into()),
                        },
                    },
                    cx,
                );
            }))
            .into_any_element()
    }

    pub(super) fn mixes_section(
        &self,
        mixes: Vec<Mix>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if mixes.is_empty() {
            return None;
        }
        let (_, side) = layout::cards(window.viewport_size());
        let cards: Vec<AnyElement> = mixes
            .into_iter()
            .enumerate()
            .map(|(index, mix)| self.mix_card(index, mix, side, cx))
            .collect();
        Some(
            div()
                .relative()
                .flex()
                .flex_col()
                .child(section_heading(t("home.dailyMixes"), 30., cx))
                .child(
                    ScrollableRow::new("home-mixes")
                        .gap(layout::CARD_GAP)
                        .px(layout::PAGE_EDGE)
                        .mt(px(12.))
                        .children(cards),
                )
                .with_animation(
                    "home-mixes-enter",
                    Animation::new(Duration::from_millis(200)).with_easing(ease::out_quint_ui()),
                    |section, delta| section.opacity(delta).top(px(6. * (1. - delta))),
                )
                .into_any_element(),
        )
    }
}
