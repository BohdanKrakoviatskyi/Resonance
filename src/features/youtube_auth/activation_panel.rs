//! Port of `ActivationPanel.tsx`, `QrTile.tsx` and `ActivationCode.tsx`: the right column of the
//! sign-in card.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, App, ClickEvent, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _,
    Window, div, prelude::FluentBuilder as _, px, svg,
};

use crate::{
    i18n,
    innertube::auth::DeviceCode,
    state::YoutubeAuth,
    theme::{self, ActiveTheme as _},
    ui::{self, QrCode, Skeleton},
};

const ACTIVATE_URL: &str = "https://yt.be/activate";
const ACTIVATE_LABEL: &str = "yt.be/activate";
const QR_SIDE: f32 = 132.;

fn fade_in(id: impl Into<gpui::ElementId>, element: gpui::Div) -> impl IntoElement {
    element.with_animation(
        id,
        Animation::new(Duration::from_millis(350)).with_easing(gpui::ease_out_quint()),
        |element, delta| element.opacity(delta),
    )
}

fn qr_tile(code: Option<&DeviceCode>, cx: &App) -> impl IntoElement {
    let colors = cx.colors();
    div()
        .relative()
        .size(px(QR_SIDE))
        .flex_none()
        .child(
            div().absolute().inset_0().child(ui::pulse(
                "youtube-qr-pulse",
                div()
                    .size_full()
                    .rounded(crate::theme::radius::XL2)
                    .bg(colors.fill_hover),
            )),
        )
        .children(code.map(|code| {
            let url = SharedString::from(code.activation_url());
            fade_in(
                url.clone(),
                div()
                    .absolute()
                    .inset_0()
                    .rounded(crate::theme::radius::XL2)
                    .bg(theme::white(1.))
                    .p(px(10.))
                    .child(QrCode::new(url).color(theme::black(1.))),
            )
        }))
}

/// The one-time code; a click copies it.
fn activation_code(
    code: Option<&DeviceCode>,
    copied: bool,
    on_copy: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> impl IntoElement {
    let colors = cx.colors();
    let dark = cx.theme().is_dark;
    let (rest, hover) = if dark {
        (theme::black(0.45), theme::black(0.55))
    } else {
        (theme::black(0.12), theme::black(0.16))
    };
    let icon = if copied {
        "icons/mingcute/check-line.svg"
    } else {
        "icons/mingcute/copy-line.svg"
    };
    div()
        .id("youtube-copy-code")
        .flex()
        .w_full()
        .h(px(32.))
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .px(px(10.))
        .rounded(crate::theme::radius::CONTROL)
        .bg(rest)
        .text_size(px(13.5))
        .font_weight(FontWeight::BOLD)
        .text_color(colors.text_primary)
        .whitespace_nowrap()
        .map(|button| match code {
            Some(code) => button
                .cursor_pointer()
                .hover(move |s| s.bg(hover))
                .tooltip(ui::tooltip(i18n::t("youtube_auth.copy_code")))
                .on_click(on_copy)
                .child(SharedString::from(code.user_code.clone()))
                .child(
                    svg()
                        .path(icon)
                        .size(px(14.))
                        .flex_shrink_0()
                        .text_color(colors.text_primary.opacity(0.7)),
                ),
            None => button.child(Skeleton::new().h(px(10.)).w(px(86.)).rounded_full()),
        })
}

/// What stands in for the code while the sign-in window is used, with the way to a code.
pub fn window_panel(cx: &App) -> impl IntoElement {
    let colors = cx.colors();
    let underline = colors.text_primary;
    div()
        .relative()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .w(px(160.))
        .items_center()
        .justify_center()
        .gap(px(12.))
        .text_center()
        .child(
            div()
                .flex()
                .size(px(56.))
                .items_center()
                .justify_center()
                .rounded(crate::theme::radius::XL2)
                .bg(colors.fill_hover)
                .child(
                    svg()
                        .path("icons/mingcute/youtube-fill.svg")
                        .size(px(28.))
                        .text_color(colors.text_primary),
                ),
        )
        .child(
            div()
                .text_size(theme::text::CAPTION)
                .line_height(px(17.))
                .text_color(colors.text_secondary)
                .child(i18n::t("sign_in_window.hint")),
        )
        .child(
            div()
                .id("youtube-use-code")
                .text_size(theme::text::CAPTION)
                .line_height(px(17.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors.text_primary)
                .underline()
                .text_decoration_color(colors.text_tertiary)
                .cursor_pointer()
                .hover(move |s| s.text_decoration_color(underline))
                .on_click(|_, _, cx| {
                    YoutubeAuth::global(cx).update(cx, |auth, cx| auth.start_sign_in(cx));
                })
                .child(i18n::t("sign_in_window.use_code")),
        )
}

/// QR code, the address to type it at and the code itself.
pub fn activation_panel(
    code: Option<&DeviceCode>,
    copied: bool,
    on_copy: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> impl IntoElement {
    let colors = cx.colors();
    let underline = colors.text_primary;
    div()
        .relative()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .w(px(160.))
        .items_center()
        .justify_center()
        .child(qr_tile(code, cx))
        .child(
            div()
                .mt(px(14.))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(7.))
                .child(
                    div()
                        .text_size(theme::text::CAPTION)
                        .line_height(theme::text::CAPTION)
                        .text_color(colors.text_tertiary)
                        .child(i18n::t("youtube_auth.or_enter_code")),
                )
                .child(
                    div()
                        .id("youtube-activate-link")
                        .text_size(theme::text::BODY)
                        .line_height(px(14.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors.text_primary)
                        .underline()
                        .text_decoration_color(colors.text_tertiary)
                        .cursor_pointer()
                        .hover(move |s| s.text_decoration_color(underline))
                        .on_click(|_, _, cx| cx.open_url(ACTIVATE_URL))
                        .child(ACTIVATE_LABEL),
                ),
        )
        .child(
            div()
                .mt(px(14.))
                .w_full()
                .child(activation_code(code, copied, on_copy, cx)),
        )
}
