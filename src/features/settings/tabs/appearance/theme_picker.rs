//! `ThemePicker.tsx`: three little windows of the app, each in its own theme.

use gpui::{
    App, Div, FontWeight, IntoElement, Pixels, RenderOnce, SharedString, Window, div, prelude::*,
    px, relative, rgb,
};

use crate::{
    i18n::t,
    state,
    theme::{ActiveTheme, ThemeMode},
};

const GAP: f32 = 14.;
const FRAME: f32 = 6.;

/// Fixed colors, so a preview shows its own theme whatever the app is in.
struct Palette {
    window: u32,
    panel: u32,
    item: u32,
    dot: u32,
    lead: u32,
}

fn palette(dark: bool, picked: bool) -> Palette {
    let [window, panel, item, dot, lead] = match (dark, picked) {
        (true, false) => [0x0f0f10, 0x171718, 0x252527, 0x2c2c2f, 0x5a5a5e],
        (true, true) => [0x0b0b0c, 0x1a1a1b, 0x36363a, 0x404044, 0xededef],
        (false, false) => [0xf4f4f5, 0xffffff, 0xececee, 0xe0e0e3, 0xc2c2c7],
        (false, true) => [0xeeeef0, 0xffffff, 0xdcdce0, 0xcfcfd4, 0x3f3f46],
    };
    Palette {
        window,
        panel,
        item,
        dot,
        lead,
    }
}

/// The app's window, roughly: the narrow sidebar, the page panel and the mini player under it.
fn mockup(dark: bool, picked: bool, width: Pixels) -> Div {
    let c = palette(dark, picked);
    let dot = |color: u32| {
        div()
            .flex_shrink_0()
            .size(px(7.))
            .rounded_full()
            .bg(rgb(color))
    };
    div()
        .absolute()
        .top_0()
        .bottom_0()
        .w(width)
        .flex()
        .gap(px(5.))
        .p(px(5.))
        .rounded(px(10.))
        .bg(rgb(c.window))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_shrink_0()
                .items_center()
                .gap(px(8.))
                .py(px(6.))
                .w(relative(0.09))
                .child(dot(c.lead))
                .child(dot(c.dot))
                .child(dot(c.dot))
                .child(dot(c.dot).mt_auto()),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(5.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_h_0()
                        .gap(px(7.))
                        .rounded(px(7.))
                        .p(px(8.))
                        .bg(rgb(c.panel))
                        .child(
                            div()
                                .flex_shrink_0()
                                .h(px(7.))
                                .w(relative(0.4))
                                .rounded_full()
                                .bg(rgb(if picked { c.lead } else { c.dot })),
                        )
                        .child(div().flex().flex_1().gap(px(6.)).children(
                            (0..3).map(|_| div().flex_1().rounded(px(5.)).bg(rgb(c.item))),
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_shrink_0()
                        .items_center()
                        .gap(px(6.))
                        .h(px(20.))
                        .px(px(5.))
                        .rounded(px(6.))
                        .bg(rgb(c.panel))
                        .child(
                            div()
                                .flex_shrink_0()
                                .size(px(11.))
                                .rounded(px(3.))
                                .bg(rgb(c.item)),
                        )
                        .child(div().flex_1().h(px(5.)).rounded_full().bg(rgb(c.dot))),
                ),
        )
}

fn preview(mode: ThemeMode, picked: bool, width: Pixels) -> Div {
    let area = div().relative().w(width).h((width * 9. / 16.).round());
    match mode {
        ThemeMode::Light => area.child(mockup(false, picked, width).left_0()),
        ThemeMode::Dark => area.child(mockup(true, picked, width).left_0()),
        // light on the left, dark on the right, cut on a whole pixel
        ThemeMode::System => {
            let cut = (width / 2.).round();
            let half = || div().absolute().top_0().bottom_0().overflow_hidden();
            area.child(
                half()
                    .left_0()
                    .w(cut)
                    .child(mockup(false, picked, width).left_0()),
            )
            .child(
                half()
                    .left(cut)
                    .right_0()
                    .child(mockup(true, picked, width).left(-cut)),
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
                            .rounded(px(16.))
                            .p(px(FRAME))
                            .bg(primary.opacity(if picked { 0.11 } else { 0.05 }))
                            .when(!picked, |frame| {
                                frame.group_hover(group, move |style| {
                                    style.bg(primary.opacity(0.08))
                                })
                            })
                            .child(preview(mode, picked, inner)),
                    )
                    .child(
                        div()
                            .pl(px(4.))
                            .text_size(px(13.))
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
