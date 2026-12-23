//! The cover of a mix: its picture printed in the two inks, and the mix's number over it.

use gpui::{
    App, FontWeight, IntoElement, ParentElement as _, Pixels, RenderOnce, SharedString,
    Styled as _, Window, div, px,
};

use crate::{
    theme::{ActiveTheme as _, font},
    ui::InkPrint,
};

/// Side of the prepared picture, for screens of up to two pixels per point.
const PIXELS: u32 = 400;

/// The square of a mix card.
#[derive(IntoElement)]
pub struct DailyMixCover {
    url: SharedString,
    number: SharedString,
    side: Pixels,
}

impl DailyMixCover {
    pub fn new(
        url: impl Into<SharedString>,
        number: impl Into<SharedString>,
        side: Pixels,
    ) -> Self {
        Self {
            url: url.into(),
            number: number.into(),
            side,
        }
    }
}

impl RenderOnce for DailyMixCover {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.colors();
        let side = self.side;
        let id = format!("mix-print-{}", self.number);
        div()
            .relative()
            .flex_none()
            .size(side)
            .overflow_hidden()
            .child(InkPrint::new(id, self.url, PIXELS))
            .child(
                div()
                    .absolute()
                    .left_0()
                    .bottom_0()
                    .px(px(10.))
                    .pt(px(5.))
                    .pb(px(3.))
                    .bg(colors.btn_primary_bg)
                    .font_family(font::DISPLAY)
                    .font_weight(FontWeight::EXTRA_BOLD)
                    .text_size(side * 0.3)
                    .line_height(side * 0.27)
                    .text_color(colors.btn_primary_text)
                    .child(self.number),
            )
    }
}
