//! `AccountConfirmDialog.tsx`: a yes-or-no question before something is undone.

use std::rc::Rc;

use gpui::{App, FontWeight, IntoElement, RenderOnce, SharedString, Window, div, prelude::*, px};

use crate::{
    i18n::t,
    theme::ActiveTheme as _,
    ui::{Dialog, DialogActions, DialogButton},
};

type Handler = Rc<dyn Fn(&mut Window, &mut App)>;

/// Above the settings window, which sits on the default layer.
pub(super) const PRIORITY: usize = 260;
const _: () = assert!(PRIORITY > crate::ui::DIALOG_PRIORITY);

#[derive(IntoElement)]
pub struct AccountConfirmDialog {
    open: bool,
    title: SharedString,
    description: SharedString,
    confirm_label: SharedString,
    on_close: Option<Handler>,
    on_confirm: Option<Handler>,
}

impl AccountConfirmDialog {
    pub fn new(
        open: bool,
        title: SharedString,
        description: SharedString,
        confirm_label: SharedString,
    ) -> Self {
        Self {
            open,
            title,
            description,
            confirm_label,
            on_close: None,
            on_confirm: None,
        }
    }

    pub fn on_close(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_close = Some(Rc::new(handler));
        self
    }

    pub fn on_confirm(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_confirm = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for AccountConfirmDialog {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.colors();
        let (primary, tertiary) = (colors.text_primary, colors.text_tertiary);
        let close = self.on_close;
        let confirm = self.on_confirm;
        let dismiss = close.clone();
        Dialog::new("account-confirm")
            .open(self.open)
            .max_width(px(400.))
            .priority(PRIORITY)
            .on_close(move |window, cx| {
                if let Some(close) = &dismiss {
                    close(window, cx);
                }
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .px(px(20.))
                    .pb(px(20.))
                    .child(
                        div()
                            .text_size(px(17.))
                            .line_height(px(21.25))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(primary)
                            .child(self.title),
                    )
                    .child(
                        div()
                            .mt(px(6.))
                            .text_size(px(13.))
                            .line_height(px(18.85))
                            .text_color(tertiary)
                            .child(self.description),
                    )
                    .child(
                        DialogActions::new()
                            .mt(px(20.))
                            .flex_nowrap()
                            .child(
                                DialogButton::new("account-confirm-cancel")
                                    .label(t("common.cancel"))
                                    .on_click(move |_, window, cx| {
                                        if let Some(close) = &close {
                                            close(window, cx);
                                        }
                                    }),
                            )
                            .child(
                                DialogButton::new("account-confirm-yes")
                                    .danger()
                                    .label(self.confirm_label)
                                    .on_click(move |_, window, cx| {
                                        if let Some(confirm) = &confirm {
                                            confirm(window, cx);
                                        }
                                    }),
                            ),
                    ),
            )
    }
}
