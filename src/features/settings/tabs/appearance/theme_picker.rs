//! `ThemePicker.tsx`: three little windows of the app, each in its own theme.

use gpui::{
    App, Bounds, Div, FontWeight, IntoElement, Pixels, RenderOnce, SharedString, Window, canvas,
    div, fill, point, prelude::*, px, relative, size,
};

use crate::{
    i18n::t,
    state,
    theme::{ActiveTheme, Colors, ThemeMode, dial, radius},
    ui::paint_glass,
};

const GAP: f32 = 14.;
const FRAME: f32 = 6.;

/// The app's window, roughly: the labelled sidebar, the page panel and the player with its dial.
/// The colors are those of the previewed theme, whatever the app is in.
fn mockup(dark: bool, picked: bool, width: Pixels) -> Div {
    let c = if dark {
        Colors::dark()
    } else {
        Colors::light()
    };
    let ink = c.text_primary;
    let row = |on: bool| {
        div()
            .flex_shrink_0()
            .h(px(7.))
            .w_full()
            .rounded(radius::XS)
            .bg(ink.opacity(if on { 0.45 } else { 0.16 }))
    };
    let scale = canvas(
        |_, _, _| (),
        |bounds, (), window, _| {
            paint_glass(bounds, radius::XS, window);
            let (left, bottom) = (bounds.left() + px(5.), bounds.bottom() - px(2.));
            let room = bounds.size.width - px(10.);
            for mark in 0..=20 {
                let tall = if mark % 5 == 0 { px(5.) } else { px(3.) };
                let x = left + room * (mark as f32 / 20.);
                window.paint_quad(fill(
                    Bounds::new(point(x, bottom - tall), size(px(1.), tall)),
                    dial::mark().opacity(0.7),
                ));
            }
            window.paint_quad(fill(
                Bounds::new(
                    point(left + room * 0.4, bounds.top() + px(1.)),
                    size(px(1.5), bounds.size.height - px(2.)),
                ),
                dial::needle(),
            ));
        },
    )
    .flex_shrink_0()
    .h(px(11.))
    .w_full();
    div()
        .absolute()
        .top_0()
        .bottom_0()
        .w(width)
        .flex()
        .flex_col()
        .gap(px(4.))
        .p(px(5.))
        .rounded(radius::CONTROL)
        .bg(c.bg_canvas)
        .child(
            div()
                .flex()
                .flex_1()
                .min_h_0()
                .gap(px(5.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_shrink_0()
                        .gap(px(4.))
                        .pt(px(4.))
                        .w(relative(0.2))
                        .child(row(picked))
                        .children((0..3).map(|_| row(false))),
                )
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .min_w_0()
                        .gap(px(5.))
                        .p(px(6.))
                        .rounded(radius::XS)
                        .bg(c.bg_primary)
                        .children(
                            (0..3)
                                .map(|_| div().flex_1().rounded(radius::XS).bg(ink.opacity(0.12))),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .flex_shrink_0()
                .items_center()
                .gap(px(3.))
                .p(px(3.))
                .rounded(radius::XS)
                .bg(c.bg_primary)
                .child(scale)
                .child(
                    div()
                        .h(px(6.))
                        .w(relative(0.24))
                        .rounded(radius::XS)
                        .bg(c.btn_primary_bg),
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
                            .rounded(crate::theme::radius::XL2)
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
