//! `PlaylistPickerDialog.tsx`, `AlbumPickerDialog.tsx` and `pickerParts.tsx`. Playlists of this
//! library are not published anywhere, so there is no "make public" step.

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, div, prelude::FluentBuilder as _, px, svg,
};

use super::{
    data::{self, PlaylistTile},
    modal::ProfileModal,
};
use crate::{
    i18n::{t, t_with},
    state::{
        Library, Profile,
        library::SavedKind,
        profile::{MAX_PINNED_PLAYLISTS, MAX_SAVED_ALBUMS},
    },
    theme::{self, ActiveTheme as _, radius, text},
    ui::{
        CoverImage, Dialog, DialogActions, DialogButton, DialogHeader, TextInput, TextInputEvent,
    },
    util::cover,
};

const MIN_PINNED: usize = 2;
const MIN_ALBUMS: usize = 1;
/// A search shows once there are more rows than this.
const SEARCH_FROM: usize = 8;

/// An open picker of the pinned playlists or of the saved releases.
pub(super) struct Picker {
    key: String,
    picked: Vec<String>,
    search: Entity<TextInput>,
    _changes: Subscription,
}

/// One choice of a picker.
struct Choice {
    id: String,
    title: SharedString,
    subtitle: SharedString,
    cover_url: String,
    /// An empty playlist cannot be pinned.
    empty: bool,
}

/// Whether this many picks can be saved: 2 or 4 playlists, 1 to 4 releases.
fn valid_count(playlists: bool, count: usize) -> bool {
    if playlists {
        count == MIN_PINNED || count == MAX_PINNED_PLAYLISTS
    } else {
        (MIN_ALBUMS..=MAX_SAVED_ALBUMS).contains(&count)
    }
}

fn choices(playlists: bool, cx: &App) -> Vec<Choice> {
    let library = Library::global(cx).read(cx);
    if playlists {
        library
            .playlists()
            .iter()
            .map(|playlist| {
                let tile = PlaylistTile::of(playlist);
                let form = if tile.tracks == 1 { "one" } else { "other" };
                let subtitle = if tile.tracks == 0 {
                    t("profile.picker.playlist_empty")
                } else {
                    t_with(
                        &format!("profile.tracks_{form}"),
                        &[("count", &tile.tracks.to_string())],
                    )
                };
                Choice {
                    empty: tile.tracks == 0,
                    id: tile.id,
                    title: tile.title,
                    subtitle,
                    cover_url: tile.cover_url,
                }
            })
            .collect()
    } else {
        library
            .saved(SavedKind::Album)
            .iter()
            .map(|album| Choice {
                id: album.id.clone(),
                title: album.title.clone().into(),
                subtitle: album.subtitle.clone().unwrap_or_default().into(),
                cover_url: album.cover_url.clone(),
                empty: false,
            })
            .collect()
    }
}

impl ProfileModal {
    pub(super) fn open_picker(&mut self, key: &str, cx: &mut Context<Self>) {
        let playlists = key == data::PINNED;
        let known = choices(playlists, cx);
        let profile = Profile::global(cx).read(cx);
        let selected = if playlists {
            &profile.pinned_playlist_ids
        } else {
            &profile.saved_album_ids
        };
        // what was deleted since it was picked is dropped
        let picked = selected
            .iter()
            .filter(|id| known.iter().any(|choice| choice.id == **id))
            .cloned()
            .collect();
        let search = cx.new(|cx| TextInput::new(cx).placeholder(t("common.search")).bare());
        let changes = cx.subscribe(&search, |_, _, _: &TextInputEvent, cx| cx.notify());
        self.card_menu = None;
        self.picker = Some(Picker {
            key: key.to_owned(),
            picked,
            search,
            _changes: changes,
        });
        cx.notify();
    }

    /// A module still waiting for its pick goes back where it was.
    fn close_picker(&mut self, cx: &mut Context<Self>) {
        self.picker = None;
        if self.awaiting.take().is_some() {
            self.shown_layout = None;
        }
        cx.notify();
    }

    fn save_pick(&mut self, cx: &mut Context<Self>) {
        let Some(picker) = self.picker.take() else {
            return;
        };
        let playlists = picker.key == data::PINNED;
        if !valid_count(playlists, picker.picked.len()) {
            return;
        }
        Profile::global(cx).update(cx, |profile, cx| {
            if playlists {
                profile.set_pinned_playlists(picker.picked, cx);
            } else {
                profile.set_saved_albums(picker.picked, cx);
            }
        });
        if self.awaiting.take().is_some()
            && let Some(next) = self.shown_layout.take()
        {
            Profile::global(cx).update(cx, |profile, cx| profile.set_layout(next, cx));
        }
        cx.notify();
    }

    fn toggle_pick(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(picker) = self.picker.as_mut() else {
            return;
        };
        let max = if picker.key == data::PINNED {
            MAX_PINNED_PLAYLISTS
        } else {
            MAX_SAVED_ALBUMS
        };
        match picker.picked.iter().position(|picked| picked == id) {
            Some(ix) => {
                picker.picked.remove(ix);
            }
            None if picker.picked.len() < max => picker.picked.push(id.to_owned()),
            None => {}
        }
        cx.notify();
    }

    pub(super) fn picker_dialog(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let view = cx.weak_entity();
        let dialog = Dialog::new("profile-picker")
            .open(self.picker.is_some())
            .max_width(px(420.))
            .priority(260)
            .backdrop(theme::black(0.4))
            .bare()
            .bg(crate::features::friends::card_surface(cx))
            .on_close(move |_, cx| {
                view.update(cx, |this, cx| this.close_picker(cx)).ok();
            });
        let Some(picker) = self.picker.as_ref() else {
            return dialog.into_any_element();
        };
        let colors = cx.colors().clone();
        let playlists = picker.key == data::PINNED;
        let picked = picker.picked.clone();
        let search = picker.search.clone();
        let filter = search.read(cx).text().trim().to_lowercase();
        let all = choices(playlists, cx);
        let max = if playlists {
            MAX_PINNED_PLAYLISTS
        } else {
            MAX_SAVED_ALBUMS
        };
        let valid = valid_count(playlists, picked.len());
        let icon = if playlists {
            "icons/mingcute/playlist-line.svg"
        } else {
            "icons/mingcute/album2-line.svg"
        };
        let (title, hint, none) = if playlists {
            (
                "profile.picker.playlists_title",
                "profile.picker.playlists_hint",
                "profile.picker.playlists_none",
            )
        } else {
            (
                "profile.picker.albums_title",
                "profile.picker.albums_hint",
                "profile.picker.albums_none",
            )
        };
        let hint = t_with(
            hint,
            &[
                ("min", &MIN_ALBUMS.to_string()),
                ("count", &max.to_string()),
            ],
        );
        let shown: Vec<&Choice> = all
            .iter()
            .filter(|choice| {
                filter.is_empty()
                    || choice.title.to_lowercase().contains(&filter)
                    || (!playlists && choice.subtitle.to_lowercase().contains(&filter))
            })
            .collect();

        let note = |icon: &'static str, label: SharedString| {
            div()
                .m_auto()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(10.))
                .py(px(32.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(44.))
                        .rounded_full()
                        .bg(colors.fill)
                        .child(
                            svg()
                                .path(icon)
                                .size(px(18.))
                                .text_color(colors.text_tertiary),
                        ),
                )
                .child(
                    div()
                        .max_w(px(240.))
                        .text_center()
                        .text_size(text::BODY)
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors.text_tertiary)
                        .child(label),
                )
                .into_any_element()
        };
        let rows: Vec<AnyElement> = if all.is_empty() {
            vec![note(icon, t(none))]
        } else if shown.is_empty() {
            vec![note(
                "icons/mingcute/search-line.svg",
                t("common.no_results"),
            )]
        } else {
            shown
                .into_iter()
                .enumerate()
                .map(|(ix, choice)| {
                    let order = picked.iter().position(|id| *id == choice.id);
                    let disabled = order.is_none() && (picked.len() >= max || choice.empty);
                    self.picker_row(ix, choice, icon, order, disabled, cx)
                })
                .collect()
        };

        let count = div()
            .flex()
            .items_center()
            .h(px(28.))
            .px(px(10.))
            .rounded(radius::CONTROL)
            .text_size(text::BODY)
            .font_weight(FontWeight::SEMIBOLD)
            .when(valid, |count| {
                count
                    .bg(colors.btn_primary_bg)
                    .text_color(colors.btn_primary_text)
            })
            .when(!valid, |count| {
                count.bg(colors.fill).text_color(colors.text_tertiary)
            })
            .child(format!("{} / {max}", picked.len()));
        let search_field = (all.len() > SEARCH_FROM).then(|| {
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(8.))
                .h(px(40.))
                .px(px(12.))
                .rounded(radius::ITEM)
                .bg(colors.fill)
                .text_size(text::LABEL)
                .child(
                    svg()
                        .path("icons/mingcute/search-line.svg")
                        .flex_none()
                        .size(px(16.))
                        .text_color(colors.text_tertiary),
                )
                .child(div().flex_1().min_w_0().child(search))
        });
        let cancel = cx.weak_entity();
        let confirm = cx.weak_entity();
        dialog
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .p(px(16.))
                    .child(
                        DialogHeader::new(t(title))
                            .description(hint)
                            .trailing(count),
                    )
                    .children(search_field)
                    .child(
                        div()
                            .id("picker-list")
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .mx(px(-4.))
                            .px(px(4.))
                            .h(px(340.))
                            .overflow_y_scroll()
                            .children(rows),
                    )
                    .child(
                        DialogActions::new()
                            .child(
                                DialogButton::new("picker-cancel")
                                    .label(t("common.cancel"))
                                    .on_click(move |_, _, cx| {
                                        cancel.update(cx, |this, cx| this.close_picker(cx)).ok();
                                    }),
                            )
                            .child(
                                DialogButton::new("picker-save")
                                    .primary()
                                    .disabled(!valid)
                                    .label(t(if playlists {
                                        "profile.picker.pin"
                                    } else {
                                        "profile.picker.save_albums"
                                    }))
                                    .on_click(move |_, _, cx| {
                                        confirm.update(cx, |this, cx| this.save_pick(cx)).ok();
                                    }),
                            ),
                    ),
            )
            .into_any_element()
    }

    fn picker_row(
        &self,
        ix: usize,
        choice: &Choice,
        icon: &'static str,
        order: Option<usize>,
        disabled: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colors = cx.colors().clone();
        let id = choice.id.clone();
        let cover = div()
            .flex_none()
            .size(px(44.))
            .rounded(radius::CONTROL)
            .bg(colors.fill)
            .child(
                CoverImage::new(cover::sized(&choice.cover_url, 88))
                    .size(px(44.))
                    .radius(radius::CONTROL)
                    .fallback_icon(icon),
            );
        let marker = if choice.empty && order.is_none() {
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(24.))
                .child(
                    svg()
                        .path("icons/mingcute/lock-line.svg")
                        .size(px(16.))
                        .text_color(colors.text_tertiary),
                )
        } else if let Some(order) = order {
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(24.))
                .rounded_full()
                .bg(colors.btn_primary_bg)
                .text_size(text::CAPTION)
                .font_weight(FontWeight::BOLD)
                .text_color(colors.btn_primary_text)
                .child((order + 1).to_string())
        } else {
            div()
                .flex_none()
                .size(px(24.))
                .rounded_full()
                .border_2()
                .border_color(colors.border_alpha_33)
        };
        div()
            .id(("choice", ix))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(12.))
            .p(px(6.))
            .pr(px(12.))
            .rounded(radius::ITEM)
            .when(order.is_some(), |row| row.bg(colors.fill_strong))
            .when(disabled, |row| row.opacity(0.45))
            .when(!disabled, |row| {
                row.cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_pick(&id, cx)))
            })
            .when(!disabled && order.is_none(), |row| {
                row.hover(|s| s.bg(colors.fill))
            })
            .child(cover)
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
                            .text_size(text::LABEL)
                            .line_height(px(17.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(colors.text_primary)
                            .child(choice.title.clone()),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(text::CAPTION)
                            .line_height(px(15.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(colors.text_secondary)
                            .child(choice.subtitle.clone()),
                    ),
            )
            .child(marker)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::valid_count;

    #[test]
    fn counts_that_can_be_saved() {
        assert!(valid_count(true, 2) && valid_count(true, 4));
        assert!(!valid_count(true, 1) && !valid_count(true, 3));
        assert!(valid_count(false, 1) && valid_count(false, 4));
        assert!(!valid_count(false, 0) && !valid_count(false, 5));
    }
}
