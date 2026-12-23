//! `ThemePicker.tsx`: three little windows of the app, each in its own theme.

use gpui::{
    App, Div, FontWeight, IntoElement, Pixels, RenderOnce, SharedString, Window, div, prelude::*,
    px, relative,
};

use crate::{
    i18n::t,
    inks::{Inks, Print},
    state,
    theme::{ActiveTheme, Colors, ThemeMode, radius},
};

const GAP: f32 = 14.;
const FRAME: f32 = 4.;

/// The app's window, roughly: the sleeve with its cover, the page with its name and wall, and the
/// covers along the right edge, in the inks of the previewed theme.
fn mockup(inks: Inks, width: Pixels) -> Div {
    let c = Colors::printed(inks);
    let ink = c.text_primary;
    let sleeve = width * 0.3;
    let line = |share: f32, height: f32| div().h(px(height)).w(relative(share)).bg(ink);
    div()
        .absolute()
        .top_0()
        .bottom_0()
        .w(width)
        .flex()
        .bg(c.bg_primary)
        .child(
            div()
                .flex()
                .flex_col()
                .flex_none()
                .w(sleeve)
                .child(house_cover_in(inks, sleeve))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(5.))
                        .p(px(6.))
                        .child(line(0.8, 6.))
                        .child(line(0.5, 2.))
                        .child(div().mt(px(3.)).size(px(10.)).rounded(radius::FULL).bg(ink)),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(7.))
                .p(px(9.))
                .child(line(0.55, 9.))
                .children((0..2).map(|_| {
                    div()
                        .flex()
                        .gap(px(4.))
                        .children((0..4).map(|_| div().flex_1().h(width * 0.12).bg(c.fill_strong)))
                })),
        )
}

/// The house sleeve in inks other than the window's.
fn house_cover_in(inks: Inks, side: Pixels) -> Div {
    let (ground, ink) = (inks.ground.color(), inks.ink.color());
    div().relative().size(side).overflow_hidden().bg(ink).child(
        div()
            .absolute()
            .left(side * 0.25)
            .top(side * 0.25)
            .size(side * 1.5)
            .rounded(radius::FULL)
            .bg(ground),
    )
}

fn preview(mode: ThemeMode, print: Print, width: Pixels) -> Div {
    let area = div().relative().w(width).h((width * 9. / 16.).round());
    match mode {
        ThemeMode::Light => area.child(mockup(print.light, width).left_0()),
        ThemeMode::Dark => area.child(mockup(print.dark, width).left_0()),
        // light on the left, dark on the right, cut on a whole pixel
        ThemeMode::System => {
            let cut = (width / 2.).round();
            let half = || div().absolute().top_0().bottom_0().overflow_hidden();
            area.child(
                half()
                    .left_0()
                    .w(cut)
                    .child(mockup(print.light, width).left_0()),
            )
            .child(
                half()
                    .left(cut)
                    .right_0()
                    .child(mockup(print.dark, width).left(-cut)),
            )
        }
    }
}

/// The radio group of theme cards, `width` wide altogether.
#[derive(IntoElement)]
pub struct ThemePicker {
    value: ThemeMode,
    width: Pixels,
}

impl ThemePicker {
    pub fn new(value: ThemeMode, width: Pixels) -> Self {
        Self { value, width }
    }
}

impl RenderOnce for ThemePicker {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let print = cx.theme().print;
        let colors = cx.colors();
        let (primary, secondary, tertiary) = (
            colors.text_primary,
            colors.text_secondary,
            colors.text_tertiary,
        );
        let column = (self.width - px(2. * GAP)) / 3.;
        let inner = column - px(2. * FRAME);
        let options = [
            (ThemeMode::System, "settings.theme.system"),
            (ThemeMode::Light, "settings.theme.light"),
            (ThemeMode::Dark, "settings.theme.dark"),
        ];
        div()
            .flex()
            .gap(px(GAP))
            .children(options.into_iter().enumerate().map(|(ix, (mode, key))| {
                let picked = mode == self.value;
                let group: SharedString = format!("theme-{ix}").into();
                let label_group = group.clone();
                div()
                    .id(("theme-card", ix))
                    .group(group.clone())
                    .flex()
                    .flex_col()
                    .w(column)
                    .gap(px(10.))
                    .cursor_pointer()
                    .child(
                        div()
                            .w_full()
                            .rounded(crate::theme::radius::XL2)
                            .p(px(FRAME))
                            .bg(primary.opacity(if picked { 1. } else { 0.09 }))
                            .when(!picked, |frame| {
                                frame.group_hover(group, move |style| {
                                    style.bg(primary.opacity(0.22))
                                })
                            })
                            .child(preview(mode, print, inner)),
                    )
                    .child(
                        div()
                            .pl(px(4.))
                            .text_size(px(14.))
                            .font_weight(if picked {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .text_color(if picked { primary } else { tertiary })
                            .when(!picked, |label| {
                                label.group_hover(label_group, move |style| {
                                    style.text_color(secondary)
                                })
                            })
                            .child(t(key)),
                    )
                    .on_click(move |_, window, cx| {
                        state::set_theme_mode(mode, window.appearance(), cx)
                    })
            }))
    }
}
