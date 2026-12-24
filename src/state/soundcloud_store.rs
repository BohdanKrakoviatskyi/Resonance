//! The SoundCloud account as the interface sees it.

use std::sync::Arc;

use gpui::{App, Context, SharedString, Task};

use crate::{
    i18n::t_with,
    runtime,
    sign_in_window::{Service, WindowError},
    soundcloud::session::{self, Profile, SignInError},
};

/// The title of a service's sign-in window.
pub(super) fn window_title(service: Service) -> String {
    t_with("sign_in_window.title", &[("service", service.name())]).to_string()
}

#[derive(Clone, Default)]
pub enum SoundCloudStatus {
    #[default]
    SignedOut,
    /// The sign-in window is open.
    Waiting,
    SignedIn(Arc<Profile>),
}

/// The SoundCloud account and its sign-in.
#[derive(Default)]
pub struct SoundCloudAuth {
    pub status: SoundCloudStatus,
    /// SoundCloud ended the session: the listener has to sign in again.
    pub expired: bool,
    /// The i18n key of what went wrong.
    pub error: Option<SharedString>,
    task: Option<Task<()>>,
}

global_store!(SoundCloudAuth);

pub(super) fn init(cx: &mut App) {
    super::install(SoundCloudAuth::default(), cx).update(cx, |this, cx| {
        this.show_stored();
        if this.is_signed_in() {
            this.refresh(cx);
        }
    });
}

fn message_key(error: &SignInError) -> Option<&'static str> {
    match error {
        SignInError::Window(WindowError::Closed) => None,
        SignInError::Window(_) => Some("sign_in_window.unavailable"),
        SignInError::Service(error) => Some(error.message_key()),
    }
}

impl SoundCloudAuth {
    pub fn is_signed_in(&self) -> bool {
        matches!(self.status, SoundCloudStatus::SignedIn(_))
    }

    pub fn is_waiting(&self) -> bool {
        matches!(self.status, SoundCloudStatus::Waiting)
    }

    pub fn is_expired(&self) -> bool {
        self.expired || session::is_rejected()
    }

    pub fn profile(&self) -> Option<&Arc<Profile>> {
        match &self.status {
            SoundCloudStatus::SignedIn(profile) => Some(profile),
            _ => None,
        }
    }

    fn show_stored(&mut self) {
        self.status = session::profile().map_or(SoundCloudStatus::SignedOut, |profile| {
            SoundCloudStatus::SignedIn(Arc::new(profile))
        });
        self.expired = session::is_rejected();
    }

    /// Checks the stored session, so that an ended one is renewed before a track needs it.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.task = Some(cx.spawn(async move |this, cx| {
            let answer = runtime::io(session::refresh()).await;
            let _ = this.update(cx, |this, cx| {
                if answer.is_ok() {
                    this.show_stored();
                    cx.notify();
                }
            });
        }));
    }

    /// Opens SoundCloud's sign-in window; also signs in again after the session ended.
    pub fn sign_in(&mut self, cx: &mut Context<Self>) {
        self.status = SoundCloudStatus::Waiting;
        self.error = None;
        let title = window_title(Service::SoundCloud);
        self.task = Some(cx.spawn(async move |this, cx| {
            let answer = runtime::io(session::sign_in(title)).await;
            let _ = this.update(cx, |this, cx| {
                this.show_stored();
                if let Ok(Err(error)) = answer {
                    log::info!("soundcloud sign-in: {error}");
                    this.error = message_key(&error).map(Into::into);
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// Closes the sign-in window.
    pub fn cancel(&mut self, cx: &mut Context<Self>) {
        if self.is_waiting() {
            self.task = None;
            self.show_stored();
            cx.notify();
        }
    }

    pub fn sign_out(&mut self, cx: &mut Context<Self>) {
        self.status = SoundCloudStatus::SignedOut;
        self.expired = false;
        self.error = None;
        // not kept in `task`: a sign-in right after must not cut it short
        cx.spawn(async move |_, _| {
            let _ = runtime::io(session::sign_out()).await;
        })
        .detach();
        self.task = None;
        cx.notify();
    }
}
