//! Port of `youtube-auth/store/youtubeSignInStore.ts` and `youtubePreferences.ts`.

use std::sync::Arc;

use gpui::{App, Context, EventEmitter, SharedString, Task};
use serde::{Deserialize, Serialize};

use crate::{
    innertube::{self, account::AccountInfo, auth, auth::DeviceCode},
    runtime, storage,
};

const PREFERENCES_KEY: &str = "liner_youtube_preferences";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct YoutubePreferences {
    pub account_playback: bool,
    pub prompt_sign_in: bool,
    pub sync_library: bool,
    pub sign_out_with_liner: bool,
}

impl Default for YoutubePreferences {
    fn default() -> Self {
        Self {
            account_playback: true,
            prompt_sign_in: true,
            sync_library: true,
            sign_out_with_liner: false,
        }
    }
}

#[derive(Clone, Default)]
pub enum YoutubeStatus {
    #[default]
    SignedOut,
    Pending(DeviceCode),
    SignedIn(Arc<AccountInfo>),
}

/// Why the sign-in dialog opened.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SignInReason {
    #[default]
    Playback,
    Manual,
}

/// For the player: retry the track it could not play.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum YoutubeAuthEvent {
    Connected(SignInReason),
    /// The dialog was dismissed during playback.
    Declined,
}

/// The YouTube account and its sign-in dialog.
#[derive(Default)]
pub struct YoutubeAuth {
    pub status: YoutubeStatus,
    /// The dialog is open.
    pub open: bool,
    pub reason: SignInReason,
    /// Waiting for a device code.
    pub requesting: bool,
    /// The i18n key of what went wrong.
    pub error: Option<SharedString>,
    preferences: YoutubePreferences,
    declined: bool,
    task: Option<Task<()>>,
}

global_store!(YoutubeAuth);

impl EventEmitter<YoutubeAuthEvent> for YoutubeAuth {}

async fn io<T: Send + 'static>(
    future: impl Future<Output = innertube::Result<T>> + Send + 'static,
) -> innertube::Result<T> {
    runtime::io(future).await?
}

pub(super) fn init(cx: &mut App) {
    let store = YoutubeAuth {
        preferences: storage::load(PREFERENCES_KEY).unwrap_or_default(),
        ..Default::default()
    };
    super::install(store, cx).update(cx, |this, cx| this.refresh_account(cx));
}

impl YoutubeAuth {
    pub fn preferences(&self) -> YoutubePreferences {
        self.preferences
    }

    pub fn set_preferences(&mut self, preferences: YoutubePreferences, cx: &mut Context<Self>) {
        self.preferences = preferences;
        storage::save(PREFERENCES_KEY, &preferences);
        cx.notify();
    }

    pub fn is_signed_in(&self) -> bool {
        matches!(self.status, YoutubeStatus::SignedIn(_))
    }

    /// Reads the account of a stored sign-in.
    pub fn refresh_account(&mut self, cx: &mut Context<Self>) {
        self.task = Some(cx.spawn(async move |this, cx| {
            let answer = io(async { innertube::account::info().await }).await;
            let _ = this.update(cx, |this, cx| {
                match answer {
                    Ok(info) => this.status = YoutubeStatus::SignedIn(Arc::new(info)),
                    Err(innertube::Error::SignInRequired) => {
                        this.status = YoutubeStatus::SignedOut;
                    }
                    Err(error) => log::warn!("youtube account: {error}"),
                }
                cx.notify();
            });
        }));
    }

    /// Opens the dialog and asks for a code.
    pub fn show(&mut self, reason: SignInReason, cx: &mut Context<Self>) {
        let suppressed =
            reason == SignInReason::Playback && (self.declined || !self.preferences.prompt_sign_in);
        if self.open || self.is_signed_in() || suppressed {
            return;
        }
        self.open = true;
        self.reason = reason;
        self.start_sign_in(cx);
    }

    /// Runs the device flow; also the dialog's retry.
    pub fn start_sign_in(&mut self, cx: &mut Context<Self>) {
        self.requesting = true;
        self.error = None;
        self.status = YoutubeStatus::SignedOut;
        cx.notify();
        self.task = Some(cx.spawn(async move |this, cx| {
            let result = async {
                loop {
                    let code = io(async { auth::start().await }).await?;
                    let shown = code.clone();
                    let _ = this.update(cx, |this, cx| {
                        this.requesting = false;
                        this.status = YoutubeStatus::Pending(shown);
                        cx.notify();
                    });
                    match io(async move { auth::poll(&code).await }).await {
                        Ok(_) => break,
                        // a timed-out code is replaced by a fresh one
                        Err(innertube::Error::Unplayable(reason))
                            if reason == auth::CODE_EXPIRED => {}
                        Err(error) => return Err(error),
                    }
                }
                io(async { innertube::account::info().await }).await
            }
            .await;
            let _ = this.update(cx, |this, cx| {
                this.requesting = false;
                match result {
                    Ok(info) => {
                        this.status = YoutubeStatus::SignedIn(Arc::new(info));
                        this.open = false;
                        this.declined = false;
                        cx.emit(YoutubeAuthEvent::Connected(this.reason));
                    }
                    Err(error) => {
                        this.status = YoutubeStatus::SignedOut;
                        this.error = Some(error.message_key().into());
                    }
                }
                cx.notify();
            });
        }));
    }

    /// Closes the dialog and cancels the flow.
    pub fn dismiss(&mut self, cx: &mut Context<Self>) {
        self.open = false;
        self.requesting = false;
        self.error = None;
        if !self.is_signed_in() {
            self.task = None;
            self.status = YoutubeStatus::SignedOut;
            if self.reason == SignInReason::Playback {
                self.declined = true;
                cx.emit(YoutubeAuthEvent::Declined);
            }
        }
        cx.notify();
    }

    pub fn sign_out(&mut self, cx: &mut Context<Self>) {
        self.status = YoutubeStatus::SignedOut;
        self.task = Some(cx.spawn(async move |_, _| {
            if let Err(error) = io(async { auth::sign_out().await }).await {
                log::warn!("youtube sign-out: {error}");
            }
        }));
        cx.notify();
    }
}
