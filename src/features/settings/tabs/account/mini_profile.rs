//! `AccountMiniProfile.tsx`: the picture and name of the local profile.

use gpui::{App, Entity, FontWeight, IntoElement, Window, div, prelude::*, px, rgb};

use super::{super::youtube::session::YoutubeSession, tiles::roll};
use crate::{
    state::Profile,
    theme::{self, ActiveTheme as _},
    ui::UserAvatar,
};

const AVATAR_SIZE: f32 = 64.;

/// The big avatar with the green dot, the name and the handles under it.
pub fn mini_profile(
    session: &Entity<YoutubeSession>,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let account = session.read(cx).account().cloned();
    let account = account.as_ref();
    let profile = Profile::global(cx).read(cx);
    let name = [
        Some(profile.display_name.clone()),
        Some(profile.username.clone()),
        account.map(|account| account.name.clone()),
    ]
    .into_iter()
    .flatten()
    .find(|name| !name.is_empty())
    .unwrap_or_else(|| "Liner".into());
    let avatar = profile
        .avatar_path
        .as_ref()
        .map(|path| format!("file://{}", path.display()))
        .or_else(|| account.and_then(|account| account.avatar_url.clone()));
    let details = [
        (!profile.username.is_empty()).then(|| format!("@{}", profile.username)),
        account.and_then(|account| account.email.clone()),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ");
    let colors = cx.colors();
    let (primary, secondary, panel) = (colors.text_primary, colors.text_secondary, colors.bg_panel);
    // the dialog's page card, which the cut-out around the dot shows
    let page = if cx.theme().is_dark {
        colors.bg_elevated
    } else {
        colors.bg_surface
    };
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(14.))
        .px(px(2.))
        .py(px(4.))
        .child(
            div()
                .relative()
                .flex_none()
                .child(
                    UserAvatar::new()
                        .name(name.clone())
                        .url(avatar)
                        .size(px(AVATAR_SIZE))
                        .borderless()
                        .background(panel),
                )
                .child(
                    div()
                        .absolute()
                        .right(px(-7.))
                        .bottom(px(-7.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(22.))
                        .rounded_full()
                        .bg(page)
                        .child(
                            div()
                                .size(px(14.))
                                .rounded_full()
                                .bg(cx.colors().text_primary),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .gap(px(2.))
                .child(
                    div()
                        .truncate()
                        .pb(px(2.))
                        .font_family(theme::font::DISPLAY)
                        .text_size(px(36.))
                        .line_height(px(36.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(primary)
                        .child(name),
                )
                .children((!details.is_empty()).then(|| {
                    div()
                        .flex()
                        .flex_col()
                        .text_size(theme::text::BODY)
                        .line_height(px(19.5))
                        .text_color(secondary)
                        .child(roll("mini-profile-details", details.into(), window, cx))
                })),
        )
}
