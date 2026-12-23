//! The banner of the playlist page: cover, name, facts and actions.

use std::{path::PathBuf, sync::LazyLock, time::Duration};

use gpui::{
    AnyElement, Context, ExternalPaths, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, div,
    prelude::FluentBuilder as _, px, relative, svg,
};

use super::{PlaylistPage, edit::Field, tracks::TrackSort};
use crate::{
    features::{
        library::{plural::count_text, search_field::search_field},
        lyrics::batch_button,
    },
    i18n::{t, t_with},
    player::Player,
    state::{Profile, SavedTracks, Services},
    storage,
    theme::{ActiveTheme as _, black, font, text, white},
    ui::{
        Button, CoverBanner, CoverCollage, CoverImage, DropdownMenu, HeroMeta, LibraryCover,
        LibraryCoverKind, MenuAlign, MenuItem, PlayIcon, Spinner, ToastOptions, ToastVariant,
        banner_title, hero_button, hero_glass, hero_glass_colors, hero_subtitle_line, show_toast,
    },
    util::format,
};

/// A swatch of the likes artwork: the banner takes its colors from a picture, and cannot read svg.
static LIKES_SWATCH: LazyLock<Option<SharedString>> = LazyLock::new(|| {
    let path: PathBuf = storage::data_dir().join("covers").join("likes-banner.png");
    let swatch = image::RgbImage::from_pixel(8, 8, image::Rgb([83, 77, 255]));
    std::fs::create_dir_all(path.parent()?)
        .and_then(|()| swatch.save(&path).map_err(std::io::Error::other))
        .inspect_err(|error| log::warn!("likes banner swatch: {error}"))
        .ok()?;
    Some(format!("file://{}", path.display()).into())
});

const ADDED_FOR: Duration = Duration::from_millis(1200);

impl PlaylistPage {
    fn add_to_queue(&mut self, cx: &mut Context<Self>) {
        let Some(view) = &self.view else {
            return;
        };
        let title = view.title.clone();
        let tracks = self.sorted.clone();
        if tracks.is_empty() {
            return;
        }
        Player::global(cx).update(cx, |player, cx| {
            for track in tracks.iter() {
                player.add_to_queue(track.clone(), cx);
            }
        });
        show_toast(
            cx,
            t("playlist.added_to_queue"),
            ToastVariant::Info,
            ToastOptions::default().description(title),
        );
        self.added_to_queue = true;
        self.added_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(ADDED_FOR).await;
            let _ = this.update(cx, |this, cx| {
                this.added_to_queue = false;
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn artwork(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(view) = &self.view else {
            return div().into_any_element();
        };
        let corner = px(6.);
        let picture = if self.is_likes() {
            LibraryCover::new(LibraryCoverKind::Likes)
                .radius(corner)
                .into_any_element()
        } else {
            match view.covers.as_slice() {
                [] => div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        svg()
                            .path("icons/mingcute/playlist-fill.svg")
                            .size(px(48.))
                            .text_color(cx.colors().border_alpha_33),
                    )
                    .into_any_element(),
                [one] => CoverImage::new(one.clone())
                    .display_size(px(140.))
                    .radius(corner)
                    .into_any_element(),
                many => CoverCollage::new(many.to_vec())
                    .radius(corner)
                    .display_size(px(140.))
                    .into_any_element(),
            }
        };
        let frame = div().absolute().inset_0().child(picture);
        if self.is_likes() {
            return frame.into_any_element();
        }
        let busy = self.cover_busy;
        frame
            .id("playlist-cover")
            .on_drop::<ExternalPaths>(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                if let Some(path) = paths.paths().first() {
                    this.accept_cover(path.clone(), cx);
                }
            }))
            .child(
                div()
                    .id("playlist-cover-change")
                    .absolute()
                    .inset_0()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(8.))
                    .rounded(corner)
                    .bg(black(0.5))
                    .text_color(white(1.))
                    .cursor_pointer()
                    .opacity(if busy { 1. } else { 0. })
                    .hover(|s| s.opacity(1.))
                    .map(|overlay| {
                        if busy {
                            overlay.child(
                                Spinner::new()
                                    .size(px(22.))
                                    .thickness(px(2.))
                                    .color(white(1.)),
                            )
                        } else {
                            overlay
                                .child(
                                    svg()
                                        .path("icons/lu/lu-image-plus.svg")
                                        .size(px(24.))
                                        .text_color(white(1.)),
                                )
                                .child(
                                    div()
                                        .text_size(text::LABEL)
                                        .font_weight(FontWeight::MEDIUM)
                                        .child(t("playlist.cover.change")),
                                )
                        }
                    })
                    .on_click(cx.listener(|this, _, _, cx| this.pick_cover(cx))),
            )
            .into_any_element()
    }

    /// The field that replaces a text while it is edited.
    fn editor(&self, field: Field, cx: &Context<Self>) -> Option<gpui::Div> {
        let editing = self.editing.as_ref().filter(|e| e.field == field)?;
        Some(
            div()
                .flex()
                .items_center()
                .min_w_0()
                .ml(px(-4.))
                .px(px(4.))
                .rounded(crate::theme::radius::XS)
                .bg(cx.colors().border_alpha_14)
                .child(div().flex_1().min_w_0().child(editing.input.clone())),
        )
    }

    fn title(&self, cx: &mut Context<Self>) -> AnyElement {
        let title = self.view.as_ref().map(|view| view.title.clone());
        let title = title.unwrap_or_default();
        if let Some(editor) = self.editor(Field::Title, cx) {
            return editor
                .h(px(50.))
                .w(px(520.))
                .max_w_full()
                .font_family(font::DISPLAY)
                .font_weight(FontWeight::BOLD)
                .text_size(px(68.))
                .line_height(relative(1.))
                .text_color(cx.colors().text_primary)
                .into_any_element();
        }
        if self.is_likes() {
            return banner_title(title, cx).into_any_element();
        }
        banner_title(title, cx)
            .id("playlist-title")
            .cursor_text()
            .on_click(cx.listener(|this, _, window, cx| this.edit(Field::Title, window, cx)))
            .into_any_element()
    }

    fn subtitle(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.is_likes() {
            let name = Profile::global(cx).read(cx).display_name.clone();
            return (!name.is_empty()).then(|| hero_subtitle_line(name, cx).into_any_element());
        }
        if let Some(editor) = self.editor(Field::Description, cx) {
            return Some(
                editor
                    .w(px(420.))
                    .max_w_full()
                    .text_size(text::HEADING)
                    .line_height(relative(1.3))
                    .text_color(cx.colors().text_secondary)
                    .into_any_element(),
            );
        }
        let description = self.view.as_ref()?.description.clone();
        let edit = cx.listener(|this: &mut Self, _: &gpui::ClickEvent, window, cx| {
            this.edit(Field::Description, window, cx)
        });
        Some(if description.is_empty() {
            let primary = cx.colors().text_primary;
            div()
                .id("playlist-add-description")
                .cursor_pointer()
                .text_size(text::BODY)
                .text_color(cx.colors().text_tertiary)
                .hover(move |s| s.text_color(primary))
                .child(t("common.add_description"))
                .on_click(edit)
                .into_any_element()
        } else {
            hero_subtitle_line(description, cx)
                .id("playlist-description")
                .cursor_text()
                .on_click(edit)
                .into_any_element()
        })
    }

    fn meta(&self, cx: &Context<Self>) -> HeroMeta {
        let Some(view) = &self.view else {
            return HeroMeta::new();
        };
        let meta = HeroMeta::new()
            .text(count_text("common.tracks", view.tracks.len()))
            .text(format::total_duration(view.total_ms));
        let saved = SavedTracks::global(cx);
        let saved = saved.read(cx);
        if !self.is_likes() || !Services::global(cx).read(cx).offered(cx).is_empty() || !saved.enabled() || view.tracks.is_empty() {
            return meta;
        }
        let done = view
            .tracks
            .iter()
            .filter(|track| saved.is_saved(&track.id))
            .count();
        meta.text(t_with(
            "library.saved_count",
            &[
                ("saved", &done.to_string()),
                ("total", &view.tracks.len().to_string()),
            ],
        ))
    }

    fn sort_menu(&self, cx: &mut Context<Self>) -> DropdownMenu {
        let tracks = self.view.as_ref().map_or(&[][..], |view| &view.tracks);
        let page = cx.entity().downgrade();
        let items = TrackSort::options(tracks).into_iter().map(|option| {
            let page = page.clone();
            MenuItem::new(format!("sort-{option:?}"), option.label())
                .active(self.sort == option)
                .on_click(move |_, cx| {
                    let _ = page.update(cx, |this, cx| this.set_sort(option, cx));
                })
        });
        DropdownMenu::new("playlist-sort")
            .align(MenuAlign::End)
            .trigger(
                glass_square(
                    "playlist-sort-button",
                    "icons/lu/lu-arrow-up-narrow-wide.svg",
                    cx,
                )
                .disabled(tracks.len() < 2)
                .tooltip(t("track_sort.label")),
            )
            .items(items)
    }

    fn more_menu(&self, cx: &mut Context<Self>) -> DropdownMenu {
        let page = cx.entity().downgrade();
        let item = |id: &'static str,
                    icon: &'static str,
                    key: &str,
                    run: fn(&mut Self, &mut gpui::Window, &mut Context<Self>)| {
            let page = page.clone();
            MenuItem::new(id, t(key))
                .icon(icon)
                .on_click(move |window, cx| {
                    // after the menu gave the focus back
                    let page = page.clone();
                    window.defer(cx, move |window, cx| {
                        let _ = page.update(cx, |this, cx| run(this, window, cx));
                    });
                })
        };
        let mut items = vec![
            item(
                "rename",
                "icons/lu/lu-pencil.svg",
                "common.rename",
                |this, window, cx| this.edit(Field::Title, window, cx),
            ),
            item(
                "change-cover",
                "icons/lu/lu-image-plus.svg",
                "playlist.cover.change",
                |this, _, cx| this.pick_cover(cx),
            ),
        ];
        if self.view.as_ref().is_some_and(|view| view.custom_cover) {
            items.push(item(
                "remove-cover",
                "icons/lu/lu-image-off.svg",
                "playlist.cover.remove",
                |this, _, cx| this.remove_cover(cx),
            ));
        }
        items.push(item(
            "edit-description",
            "icons/lu/lu-text.svg",
            "common.edit_description",
            |this, window, cx| this.edit(Field::Description, window, cx),
        ));
        items.push(
            item(
                "delete",
                "icons/lu/lu-trash2.svg",
                "common.delete",
                |this, _, cx| this.confirm_delete(cx),
            )
            .danger(true),
        );
        DropdownMenu::new("playlist-more")
            .trigger(
                glass_square("playlist-more-button", "icons/mingcute/more1-fill.svg", cx)
                    .icon_size(px(20.))
                    .tooltip(t("common.more")),
            )
            .items(items)
    }

    pub(super) fn render_hero(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let colors = cx.colors().clone();
        let empty = self.sorted.is_empty();
        let color_source = if self.is_likes() {
            LIKES_SWATCH.clone()
        } else {
            self.cover_url()
        };
        let (rest, hover) = hero_glass_colors(cx);
        let play = hero_button(Button::new("playlist-play"))
            .px(px(22.))
            .disabled(empty)
            .child(PlayIcon::new().size(px(16.)).color(colors.btn_primary_text))
            .label(t("common.play_all"))
            .on_click(cx.listener(|this, _, _, cx| this.play_all(cx)));
        let shuffle = glass_square("playlist-shuffle", "icons/lu/lu-shuffle.svg", cx)
            .icon_size(px(18.))
            .disabled(empty)
            .tooltip(t("common.shuffle"))
            .on_click(cx.listener(|this, _, _, cx| this.shuffle_play(cx)));
        let count = (!self.query.is_empty()).then(|| {
            t_with(
                "track_search.count",
                &[
                    ("count", &self.visible.len().to_string()),
                    ("total", &self.sorted.len().to_string()),
                ],
            )
        });
        let page = cx.entity();
        let search = search_field(
            "playlist-search",
            &self.search,
            hero_glass(cx),
            count,
            ("icons/mingcute/close-circle-fill.svg", px(15.)),
            move |window, cx| {
                page.update(cx, |this, cx| {
                    this.clear_search(cx);
                    this.search.update(cx, |input, cx| input.focus(window, cx));
                });
            },
            cx,
        );
        let (mark, mark_color) = if self.added_to_queue {
            ("icons/mingcute/check-line.svg", colors.accent_brand_text)
        } else {
            ("icons/mingcute/add-line.svg", colors.text_primary)
        };
        let queue = hero_button(Button::new("playlist-add-to-queue"))
            .secondary()
            .bg(rest)
            .hover_bg(hover)
            .px(px(22.))
            .text_color(colors.text_primary)
            .icon(mark)
            .icon_color(mark_color)
            .label(t("playlist.add_to_queue"))
            .disabled(empty)
            .on_click(cx.listener(|this, _, _, cx| this.add_to_queue(cx)));
        let recognize = batch_button(
            self.sorted.clone(),
            glass_square("playlist-recognize", "icons/mingcute/mic-line.svg", cx),
            cx,
        );
        let mut banner = CoverBanner::new("playlist-banner")
            .color_source(color_source)
            .artwork(self.artwork(cx))
            .title(self.title(cx))
            .meta(self.meta(cx))
            .action(play)
            .action(shuffle)
            .trailing(search)
            .trailing(queue)
            .trailing(recognize)
            .trailing(self.sort_menu(cx));
        if let Some(subtitle) = self.subtitle(cx) {
            banner = banner.subtitle(subtitle);
        }
        if !self.is_likes() {
            banner = banner.trailing(self.more_menu(cx));
        }
        div().w_full().child(banner)
    }
}

/// The 52×32 glass button with only an icon.
fn glass_square(id: &'static str, icon: &'static str, cx: &Context<PlaylistPage>) -> Button {
    let (rest, hover) = hero_glass_colors(cx);
    hero_button(Button::new(id))
        .secondary()
        .bg(rest)
        .hover_bg(hover)
        .w(px(52.))
        .px(px(0.))
        .text_color(cx.colors().text_primary)
        .icon(icon)
}
