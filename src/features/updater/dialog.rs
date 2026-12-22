//! Port of `UpdateModal.tsx` and `UpdateToastBridge.tsx`.

use gpui::{
    Context, FontWeight, IntoElement, Render, SharedString, Subscription, Window, div, prelude::*,
    px, rgb, svg,
};

use crate::{
    i18n,
    state::{Modals, Updater, modal_store::Modal, updater_store::UpdaterStatus},
    theme::{self, ActiveTheme as _, radius},
    ui::{self, Dialog, DialogActions, DialogButton, ToastAction, ToastOptions, ToastVariant},
    updates::release_url,
};

const TOAST_ID: &str = "app-update-card";
const LINK_BLUE: u32 = 0x2383e2;

fn megabytes(bytes: u64) -> String {
    format!("{:.1}", bytes as f64 / (1024. * 1024.))
}

/// The update dialog; the shell mounts it once. It also posts the download toasts.
pub struct UpdateDialog {
    _subscriptions: [Subscription; 2],
}

impl UpdateDialog {
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        let updater = Updater::global(cx);
        let modals = Modals::global(cx);
        let subscriptions = [
            cx.observe(&updater, |_, _, cx| {
                sync_toast(cx);
                cx.notify();
            }),
            cx.observe(&modals, |_, _, cx| cx.notify()),
        ];
        Self {
            _subscriptions: subscriptions,
        }
    }
}

/// Runs what a button of the dialog does and closes it, whichever way it was opened.
fn answer(cx: &mut gpui::App, act: impl FnOnce(&mut Updater, &mut Context<Updater>)) {
    Updater::global(cx).update(cx, act);
    let modals = Modals::global(cx);
    if modals.read(cx).open == Some(Modal::Update) {
        modals.update(cx, |modals, cx| modals.close(cx));
    }
}

fn reset(cx: &mut gpui::App) {
    Updater::global(cx).update(cx, |updater, cx| updater.reset(cx));
}

/// Closing the toast of a downloaded update drops the update. The "Install" button closes the
/// toast as well, but by then the update is no longer waiting.
fn drop_downloaded(cx: &mut gpui::App) {
    if Updater::global(cx).read(cx).status == UpdaterStatus::Downloaded {
        reset(cx);
    }
}

fn sync_toast(cx: &mut gpui::App) {
    let updater = Updater::global(cx).read(cx);
    let version = updater
        .update_info
        .as_ref()
        .map_or_else(String::new, |info| info.version.clone());
    match updater.status {
        UpdaterStatus::Downloading => {
            let mut description = if version.is_empty() {
                String::new()
            } else {
                format!("v{version}")
            };
            if let Some(progress) = updater.download_progress.filter(|p| p.total > 0) {
                if !description.is_empty() {
                    description.push_str(" · ");
                }
                description.push_str(&format!(
                    "{}% ({} / {} MB)",
                    progress.percent,
                    megabytes(progress.transferred),
                    megabytes(progress.total)
                ));
            }
            ui::show(
                cx,
                i18n::t("updater.downloading_title"),
                ToastVariant::Loader,
                ToastOptions::default()
                    .id(TOAST_ID)
                    .description(description)
                    .persistent()
                    .on_dismiss(reset),
            );
        }
        UpdaterStatus::Downloaded => {
            ui::show(
                cx,
                i18n::t("updater.downloaded_title"),
                ToastVariant::Checkmark,
                ToastOptions::default()
                    .id(TOAST_ID)
                    .description(i18n::t_with(
                        "updater.downloaded_desc",
                        &[("version", &version)],
                    ))
                    .persistent()
                    .action(ToastAction::new(
                        i18n::t("updater.install_button"),
                        // deferred: the toast closes after this handler, and an error must stay
                        |_, cx| {
                            cx.defer(|cx| {
                                Updater::global(cx).update(cx, |updater, cx| updater.install(cx));
                            });
                        },
                    ))
                    .on_dismiss(drop_downloaded),
            );
        }
        UpdaterStatus::Error => {
            if let Some(error) = updater.error.clone() {
                ui::show(
                    cx,
                    i18n::t("updater.error_title"),
                    ToastVariant::Error,
                    ToastOptions::default()
                        .id(TOAST_ID)
                        .description(error)
                        .duration(std::time::Duration::from_secs(6))
                        .on_dismiss(reset),
                );
            }
        }
        UpdaterStatus::Idle | UpdaterStatus::Checking | UpdaterStatus::Available => {
            ui::dismiss(cx, TOAST_ID);
        }
    }
}

impl Render for UpdateDialog {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let updater = Updater::global(cx).read(cx);
        let version = updater
            .update_info
            .as_ref()
            .map(|info| info.version.clone());
        let open = version.is_some()
            && (updater.is_dialog_open || Modals::global(cx).read(cx).open == Some(Modal::Update));
        let version = version.unwrap_or_default();
        let url = release_url(&version);
        let colors = cx.colors();
        let link: gpui::Hsla = rgb(LINK_BLUE).into();
        let link_hover = link.opacity(if cx.theme().is_dark { 0.15 } else { 0.1 });

        // word by word, so that the link can sit inline after the sentence
        let sentence = i18n::t_with("updater.modal_desc", &[("version", &version)]);
        let words = sentence.split_whitespace().map(|word| {
            div()
                .child(SharedString::from(word.to_owned()))
                .into_any_element()
        });
        let changelog = {
            div()
                .id("update-changelog")
                .flex()
                .items_center()
                .gap(px(3.))
                .px(px(5.))
                .mx(px(-3.))
                .rounded(radius::CONTROL)
                .text_color(link)
                .font_weight(FontWeight::MEDIUM)
                .cursor_pointer()
                .hover(move |style| style.bg(link_hover))
                .on_click(move |_, _, cx| cx.open_url(&url))
                .child(i18n::t("updater.view_changelog"))
                .child(
                    svg()
                        .path("icons/mingcute/link-line.svg")
                        .size(px(12.))
                        .text_color(link.opacity(0.8)),
                )
        };

        Dialog::new("update-dialog")
            .open(open)
            .max_width(px(360.))
            .on_close(|_, cx| answer(cx, |updater, cx| updater.close_dialog(cx)))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .px(px(20.))
                    .pb(px(20.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(
                                div()
                                    .text_size(theme::text::HEADING)
                                    .line_height(px(21.6))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(colors.text_primary)
                                    .child(i18n::t("updater.modal_title")),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .gap_x(px(3.3))
                                    .text_size(theme::text::BODY)
                                    .line_height(px(18.85))
                                    .text_color(colors.text_tertiary)
                                    .children(words)
                                    .child(changelog),
                            ),
                    )
                    .child(
                        DialogActions::new()
                            .child(
                                DialogButton::new("update-skip")
                                    .label(i18n::t("updater.skip_button"))
                                    .on_click(|_, _, cx| {
                                        answer(cx, |updater, cx| updater.skip_update(cx));
                                    }),
                            )
                            .child(
                                DialogButton::new("update-now")
                                    .primary()
                                    .label(i18n::t("updater.update_button"))
                                    .on_click(|_, _, cx| {
                                        answer(cx, |updater, cx| updater.download(cx));
                                    }),
                            ),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::megabytes;

    #[test]
    fn formats_sizes() {
        assert_eq!(megabytes(1_572_864), "1.5");
    }
}
