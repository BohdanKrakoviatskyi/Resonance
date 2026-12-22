//! What the liked songs show while an account's likes are read, or cannot be.

use gpui::{Context, IntoElement as _, ParentElement as _, Styled as _, div, px};

use super::PlaylistPage;
use crate::{
    features::library::modals::sign_in_to,
    i18n::t,
    innertube::Error,
    state::{AccountLikes, Services},
    theme::ActiveTheme as _,
    ui::{Button, Spinner},
};

impl PlaylistPage {
    /// Has the likes of the shown service read.
    pub(super) fn ensure_likes(&self, cx: &mut Context<Self>) {
        if self.is_likes() {
            let service = Services::global(cx).read(cx).current(cx);
            AccountLikes::global(cx).update(cx, |likes, cx| likes.ensure(service, cx));
        }
    }

    /// What stands in for an empty list of an account: a spinner, or why it could not be read.
    pub(super) fn likes_notice(&self, cx: &mut Context<Self>) -> Option<gpui::Div> {
        if !self.is_likes() {
            return None;
        }
        let source = Services::global(cx).read(cx).current(cx);
        source.account(cx)?;
        let likes = AccountLikes::global(cx);
        let likes = likes.read(cx).of(source);
        let column = div().flex().flex_col().items_center().gap(px(12.));
        if likes.is_loading() {
            return Some(column.child(Spinner::new().size(px(28.))));
        }
        let error = likes.error.clone();
        let colors = cx.colors();
        let Some(error) = error else {
            return Some(
                column.child(
                    div()
                        .text_color(colors.text_secondary)
                        .child(t("playlist.likes_empty")),
                ),
            );
        };
        let ended = matches!(
            error,
            Error::SignInRequired | Error::SoundCloudSignInRequired
        );
        Some(
            column
                .child(
                    div()
                        .text_color(colors.text_primary)
                        .child(t("playlist.likes_load_failed")),
                )
                .child(
                    div()
                        .text_color(colors.text_tertiary)
                        .child(t(error.message_key())),
                )
                .child(
                    Button::new("likes-retry")
                        .secondary()
                        .label(if ended {
                            t("settings.youtube.sign_in")
                        } else {
                            t("connectivity.retry")
                        })
                        .on_click(move |_, _, cx| {
                            if ended {
                                sign_in_to(source, cx);
                            }
                            AccountLikes::global(cx).update(cx, |likes, cx| {
                                if !ended {
                                    likes.reload(source, cx);
                                }
                            });
                        })
                        .into_any_element(),
                ),
        )
    }
}
