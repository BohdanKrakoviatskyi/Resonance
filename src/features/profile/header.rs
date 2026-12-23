//! `ProfileIdentity.tsx`, `ProfileActions.tsx` and `ProfileBioModal.tsx`.

use gpui::{
    AnyElement, App, Context, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, canvas, div,
    prelude::FluentBuilder as _, px, rgb, svg,
};

use super::{
    data::Identity,
    modal::{ProfileModal, card_surface},
};
use crate::{
    i18n::t,
    state::{Connectivity, Profile, Services, YoutubeLibrary},
    theme::{self, ActiveTheme as _, font, radius, text},
    ui::{CoverImage, Dialog, IconBadge, ScrollableText, UserAvatar},
};

/// Where the account behind the profile lives.
const ACCOUNT_URL: &str = "https://music.youtube.com";

/// The words beside the account badge.
const ACCOUNT_NAME: &str = "YouTube Music";

/// The name fonts a profile can use: stored key and family.
pub(super) const NAME_FONTS: [(&str, &str); 5] = [
    ("pixelify", font::PIXELIFY),
    ("playfair", font::PLAYFAIR),
    ("barcode", font::BARCODE),
    ("broken_fax", font::BROKEN_FAX),
    ("comic", font::COMIC),
];

/// The family of a stored name font; the default for none or an unknown one.
pub(super) fn name_family(stored: Option<&str>) -> &'static str {
    NAME_FONTS
        .iter()
        .find(|(key, _)| Some(*key) == stored)
        .map_or(font::DISPLAY, |(_, family)| family)
}

/// What the header shows: the saved profile, or the editor's draft over it.
pub(super) struct Shown {
    pub name: String,
    pub username: String,
    pub bio: String,
    pub avatar: Option<SharedString>,
    pub banner: Option<SharedString>,
    pub font: &'static str,
    /// The name, handle and picture are the signed-in YouTube Music account's.
    pub on_youtube: bool,
}

/// `file://` address of a picture on disk.
pub(super) fn file_url(path: &std::path::Path) -> SharedString {
    format!("file://{}", path.display()).into()
}

impl ProfileModal {
    pub(super) fn shown(&self, cx: &App) -> Shown {
        let profile = Profile::global(cx).read(cx);
        let youtube = YoutubeLibrary::global(cx).read(cx);
        let service = Services::global(cx).read(cx).current(cx);
        let identity = Identity::resolve(super::data::account(&youtube, service), profile);
        let mut shown = Shown {
            name: identity.name,
            username: identity.username,
            bio: profile.bio.clone(),
            avatar: identity.avatar.map(Into::into),
            banner: profile.banner_path.as_deref().map(file_url),
            font: name_family(profile.name_font.as_deref()),
            on_youtube: identity.on_youtube,
        };
        if let Some(editor) = &self.editor {
            editor.preview(&mut shown, cx);
        }
        shown
    }

    pub(super) fn header(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let shown = self.shown(cx);
        let colors = cx.colors().clone();
        let has_bio = !shown.bio.trim().is_empty();
        let banner = shown.banner.clone().map(|url| {
            div().h(px(banner_height(self.card_width))).child(
                CoverImage::new(url)
                    .wide()
                    .display_size(px(self.card_width))
                    .radius(radius::ITEM),
            )
        });

        let avatar = div()
            .relative()
            .flex_none()
            .child(
                UserAvatar::new()
                    .name(shown.name.clone())
                    .url(shown.avatar.clone())
                    .size(px(72.))
                    .borderless()
                    .background(colors.bg_panel),
            )
            .when(self.editor.is_some(), |avatar| {
                avatar.child(super::editor::camera_overlay("header-avatar", 22., cx))
            })
            // the person at this computer is online while the network is
            .when(Connectivity::global(cx).read(cx).is_online(), |avatar| {
                avatar.child(
                    div()
                        .absolute()
                        .right(px(-7.5))
                        .bottom(px(-6.5))
                        .size(px(22.))
                        .p(px(3.5))
                        .rounded_full()
                        .bg(card_surface(cx))
                        .child(div().size_full().rounded_full().bg(rgb(0x34c759))),
                )
            });

        let display_name = if shown.name.is_empty() {
            shown.username.clone()
        } else {
            shown.name.clone()
        };
        let name = div()
            .text_size(px(38.))
            .line_height(px(40.))
            .font_family(shown.font)
            .font_weight(FontWeight::SEMIBOLD);
        let name = if display_name.is_empty() {
            name.text_color(colors.text_tertiary)
                .truncate()
                .child(t("profile.no_name"))
        } else {
            name.child(
                ScrollableText::new("profile-name", display_name)
                    .text_color(colors.text_primary)
                    .fade_color(card_surface(cx))
                    .pb(px(2.)),
            )
        };
        let identity = div()
            .flex()
            .items_center()
            .gap(px(16.))
            .max_w(px(400.))
            .min_w_0()
            .child(avatar)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(name)
                    .when(!shown.username.is_empty() || shown.on_youtube, |column| {
                        column.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .min_w_0()
                                .when(!shown.username.is_empty(), |row| {
                                    row.child(
                                        ScrollableText::new(
                                            "profile-handle",
                                            format!("@{}", shown.username),
                                        )
                                        .text_size(text::TITLE)
                                        .line_height(px(18.))
                                        .text_color(colors.text_secondary)
                                        .fade_color(card_surface(cx)),
                                    )
                                })
                                .when(shown.on_youtube, |row| {
                                    row.child(
                                        div()
                                            .flex()
                                            .flex_none()
                                            .items_center()
                                            .gap(px(5.))
                                            .child(IconBadge::new(
                                                "icons/mingcute/youtube-fill.svg",
                                                ACCOUNT_NAME,
                                            ))
                                            .child(
                                                div()
                                                    .text_size(text::CAPTION)
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(colors.text_tertiary)
                                                    .child(ACCOUNT_NAME),
                                            ),
                                    )
                                }),
                        )
                    }),
            );
        let about = has_bio.then(|| self.about(shown.bio.trim().to_owned().into(), window, cx));

        let row = div()
            .flex()
            .gap(px(24.))
            .when(has_bio, |row| row.items_start())
            .when(!has_bio, |row| row.items_center())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(12.))
                    .child(identity)
                    .children(about),
            )
            .child(self.actions(&shown, cx));
        div()
            .flex()
            .flex_col()
            .gap(px(20.))
            .children(banner)
            .child(row)
            .into_any_element()
    }

    /// Two lines of the bio, with "more" when there is more.
    fn about(
        &mut self,
        bio: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colors = cx.colors().clone();
        let width = self.bio_width.clone();
        let known = width.get();
        let lines = if known > 0. {
            let mut style = window.text_style();
            style.font_family = font::SANS.into();
            style.font_weight = FontWeight::MEDIUM;
            window
                .text_system()
                .shape_text(
                    bio.clone(),
                    text::BODY,
                    &[style.to_run(bio.len())],
                    Some(px(known)),
                    None,
                )
                .map_or(0, |lines| {
                    lines
                        .iter()
                        .map(|line| line.wrap_boundaries().len() + 1)
                        .sum::<usize>()
                })
        } else {
            0
        };
        let view = cx.weak_entity();
        let measure = canvas(
            move |bounds, _, cx| {
                let measured = f32::from(bounds.size.width);
                if (measured - width.get()).abs() > 0.5 {
                    width.set(measured);
                    view.update(cx, |_, cx| cx.notify()).ok();
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();
        div()
            .relative()
            .min_w_0()
            .child(measure)
            .child(
                div()
                    .text_size(text::BODY)
                    .line_height(px(18.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(colors.text_secondary)
                    .line_clamp(2)
                    .child(bio),
            )
            .when(lines > 2, |about| {
                about.child(
                    div()
                        .id("bio-more")
                        .group("bio-more")
                        .absolute()
                        .right(px(0.))
                        .bottom(px(0.))
                        .h(px(18.))
                        .flex()
                        .pl(px(8.))
                        .gap(px(3.))
                        .bg(card_surface(cx))
                        .cursor_pointer()
                        .text_size(text::BODY)
                        .line_height(px(18.))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.bio_open = true;
                            cx.notify();
                        }))
                        .child(div().text_color(colors.text_tertiary).child("…"))
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(colors.text_secondary)
                                .group_hover("bio-more", |s| s.text_color(colors.text_primary))
                                .child(t("profile.bio_more")),
                        ),
                )
            })
            .into_any_element()
    }

    /// The account behind the profile and Edit; a profile that exists only here has no link to
    /// share and no page to open.
    fn actions(&mut self, shown: &Shown, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.colors().clone();
        let action = |id: &'static str, icon: &'static str, label: SharedString| {
            div()
                .id(id)
                .flex()
                .flex_none()
                .items_center()
                .gap(px(8.))
                .h(px(32.))
                .px(px(12.))
                .rounded_full()
                .bg(colors.fill)
                .text_size(text::LABEL)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.text_primary)
                .child(
                    svg()
                        .path(icon)
                        .flex_none()
                        .size(px(15.))
                        .text_color(colors.text_primary),
                )
                .child(label)
        };
        div()
            .flex()
            .flex_col()
            .flex_none()
            .items_end()
            .gap(px(8.))
            .child(if shown.on_youtube {
                action(
                    "profile-account",
                    "icons/mingcute/youtube-fill.svg",
                    t("profile.open_on_youtube"),
                )
                .cursor_pointer()
                .hover(|s| s.bg(colors.fill_strong))
                .on_click(|_, _, cx| cx.open_url(ACCOUNT_URL))
                .into_any_element()
            } else {
                action(
                    "profile-share",
                    "icons/mingcute/share-forward-fill.svg",
                    t("profile.share"),
                )
                .opacity(0.4)
                .into_any_element()
            })
            .when(self.editor.is_none(), |column| {
                column.child(
                    action(
                        "profile-edit",
                        "icons/mingcute/edit2-fill.svg",
                        t("profile.edit_profile"),
                    )
                    .cursor_pointer()
                    .hover(|s| s.bg(colors.fill_strong))
                    .on_click(cx.listener(|this, _, window, cx| this.start_edit(window, cx))),
                )
            })
            .into_any_element()
    }

    pub(super) fn bio_dialog(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let view = cx.weak_entity();
        let dismiss = move |cx: &mut App| {
            view.update(cx, |this, cx| {
                this.bio_open = false;
                cx.notify();
            })
            .ok();
        };
        let dialog = Dialog::new("profile-bio")
            .open(self.bio_open)
            .max_width(px(440.))
            .priority(260)
            .backdrop(theme::black(0.4))
            .bg(crate::features::friends::card_surface(cx));
        let close = dismiss.clone();
        let dialog = dialog.on_close(move |_, cx| dismiss(cx));
        if !self.bio_open {
            return dialog.into_any_element();
        }
        let shown = self.shown(cx);
        let colors = cx.colors().clone();
        let name: SharedString = if shown.name.is_empty() {
            t("profile.no_name")
        } else {
            shown.name.clone().into()
        };
        dialog
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(14.))
                    .px(px(20.))
                    .pb(px(20.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .pr(px(24.))
                            .child(
                                UserAvatar::new()
                                    .name(shown.name.clone())
                                    .url(shown.avatar.clone())
                                    .size(px(44.))
                                    .borderless()
                                    .background(colors.bg_panel),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(px(19.))
                                            .line_height(px(23.))
                                            .font_family(shown.font)
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(colors.text_primary)
                                            .child(name),
                                    )
                                    .when(!shown.username.is_empty(), |column| {
                                        column.child(
                                            div()
                                                .truncate()
                                                .text_size(text::CAPTION)
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(colors.text_tertiary)
                                                .child(format!("@{}", shown.username)),
                                        )
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .id("bio-close")
                            .absolute()
                            .top(px(-10.))
                            .right(px(10.))
                            .size(px(30.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(9.))
                            .cursor_pointer()
                            .hover(|s| s.bg(colors.fill))
                            .on_click(move |_, _, cx| close(cx))
                            .child(
                                svg()
                                    .path("icons/mingcute/close-line.svg")
                                    .size(px(17.))
                                    .text_color(colors.text_tertiary),
                            ),
                    )
                    .child(
                        div()
                            .id("bio-text")
                            .max_h(px(320.))
                            .overflow_y_scroll()
                            .rounded(radius::ITEM)
                            .bg(colors.fill_subtle)
                            .px(px(14.))
                            .py(px(12.))
                            .text_size(text::BODY)
                            .line_height(px(20.8))
                            .text_color(colors.text_secondary)
                            .child(shown.bio.trim().to_owned()),
                    ),
            )
            .into_any_element()
    }
}

/// The banner keeps the 4:1 of the saved picture.
fn banner_height(card_width: f32) -> f32 {
    (card_width - 40.) / 4.
}
