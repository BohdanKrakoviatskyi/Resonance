//! `StorageSizeAction.tsx`: a size that turns into its own removal.

use gpui::{App, IntoElement, RenderOnce, SharedString, Window};

use super::format;
use crate::{i18n::t_with, ui::ConfirmPill};

type Handler = Box<dyn Fn(&mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct StorageSizeAction {
    id: &'static str,
    bytes: u64,
    action_label: SharedString,
    confirm_key: &'static str,
    disabled: bool,
    on_confirm: Handler,
}

impl StorageSizeAction {
    /// `confirm_key` is a text with a `{size}` placeholder.
    pub fn new(
        id: &'static str,
        bytes: u64,
        action_label: SharedString,
        confirm_key: &'static str,
        on_confirm: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id,
            bytes,
            action_label,
            confirm_key,
            disabled: false,
            on_confirm: Box::new(on_confirm),
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl RenderOnce for StorageSizeAction {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let shown = format::bytes(format::tweened((self.id, 1u64), self.bytes, window, cx));
        let confirm = t_with(self.confirm_key, &[("size", &format::bytes(self.bytes))]);
        let on_confirm = self.on_confirm;
        ConfirmPill::new(self.id, shown, self.action_label, confirm)
            .disabled(self.disabled)
            .on_confirm(on_confirm)
    }
}
