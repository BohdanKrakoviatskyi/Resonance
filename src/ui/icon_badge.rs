//! `IconBadge.tsx`: a small grey tile with an icon.

use gpui::{
    App, AppContext as _, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    Pixels, RenderOnce, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    px, svg,
};

use crate::{theme::ActiveTheme as _, ui::badge::TextTooltip};

#[derive(IntoElement)]
pub struct IconBadge {
    icon: SharedString,
    label: SharedString,
    medium: bool,
    glyph: Option<Pixels>,
}

impl IconBadge {
    /// `icon` is an asset path; `label` shows as the tooltip.
    pub fn new(icon: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            icon: icon.into(),
            label: label.into(),
            medium: false,
            glyph: None,
        }
    }

    /// The 15px variant.
    pub fn md(mut self) -> Self {
        self.medium = true;
        self
    }

    /// Side of the icon.
    pub fn glyph(mut self, size: Pixels) -> Self {
        self.glyph = Some(size);
        self
    }
}

impl RenderOnce for IconBadge {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let side = if self.medium { px(15.) } else { px(13.) };
        let glyph = self
            .glyph
            .unwrap_or(if self.medium { px(11.) } else { px(9.) });
        let label = self.label;
        div()
            .id(ElementId::from(SharedString::from(format!(
                "icon-badge-{label}"
            ))))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .size(side)
            .rounded(crate::theme::radius::XS)
            .bg(cx.colors().fill_strong)
            .child(
                svg()
                    .path(self.icon)
                    .size(glyph)
                    .text_color(cx.colors().text_secondary),
            )
            .tooltip(move |_, cx| cx.new(|_| TextTooltip(label.clone())).into())
    }
}
