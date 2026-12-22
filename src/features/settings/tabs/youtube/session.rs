//! The YouTube sign-in as the account and YouTube tabs see it (`useYoutubeAccount`).

use std::sync::Arc;

use gpui::{Context, Entity, SharedString, Subscription, Task};

use crate::{
    innertube::{self, account::AccountInfo, auth},
    runtime,
    state::{YoutubeAuth, YoutubeStatus},
};

/// The account list of the signed-in session.
pub enum Accounts {
    Loading,
    Loaded(Arc<Vec<AccountInfo>>),
    /// The i18n key of what went wrong.
    Failed(SharedString),
}

/// Whether this computer is signed in to YouTube, and as whom.
pub struct YoutubeSession {
    signed_in: bool,
    pub accounts: Accounts,
    task: Option<Task<()>>,
    seen: Option<Arc<AccountInfo>>,
    _auth: Subscription,
}

impl YoutubeSession {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let auth = YoutubeAuth::global(cx);
        let subscription = cx.observe(&auth, Self::follow);
        let mut this = Self {
            signed_in: auth::is_signed_in(),
            accounts: Accounts::Loading,
            task: None,
            seen: None,
            _auth: subscription,
        };
        this.follow(auth, cx);
        if this.signed_in && this.task.is_none() {
            this.load(cx);
        }
        this
    }

    /// Keeps up with a sign-in or sign-out made anywhere.
    fn follow(&mut self, auth: Entity<YoutubeAuth>, cx: &mut Context<Self>) {
        match &auth.read(cx).status {
            YoutubeStatus::SignedIn(info) => {
                let changed = self.seen.as_ref().is_none_or(|seen| seen != info);
                self.seen = Some(info.clone());
                self.signed_in = true;
                if changed {
                    self.load(cx);
                }
            }
            YoutubeStatus::Window | YoutubeStatus::Pending(_) => self.forget(),
            YoutubeStatus::SignedOut => {
                if self.seen.is_some() {
                    self.forget();
                }
            }
        }
        cx.notify();
    }

    fn forget(&mut self) {
        self.seen = None;
        self.signed_in = false;
        self.task = None;
        self.accounts = Accounts::Loading;
    }

    /// Reads the accounts of the session; also the retry.
    pub fn load(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.accounts, Accounts::Loaded(_)) {
            self.accounts = Accounts::Loading;
        }
        self.task = Some(cx.spawn(async move |this, cx| {
            let answer = runtime::io(async { innertube::account::accounts().await })
                .await
                .map_err(innertube::Error::from)
                .and_then(|answer| answer);
            let _ = this.update(cx, |this, cx| {
                this.accounts = match answer {
                    Ok(accounts) => Accounts::Loaded(Arc::new(accounts)),
                    Err(innertube::Error::SignInRequired) => {
                        this.signed_in = false;
                        Accounts::Loading
                    }
                    Err(error) => Accounts::Failed(error.message_key().into()),
                };
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// A signed-in session without a sign-in, for pictures.
    #[cfg(test)]
    pub fn pretend(&mut self, accounts: Vec<AccountInfo>, cx: &mut Context<Self>) {
        self.signed_in = true;
        self.accounts = Accounts::Loaded(Arc::new(accounts));
        cx.notify();
    }

    pub fn signed_in(&self) -> bool {
        self.signed_in
    }

    /// The identity in use, once known.
    pub fn account(&self) -> Option<&AccountInfo> {
        if !self.signed_in {
            return None;
        }
        match &self.accounts {
            Accounts::Loaded(accounts) => accounts
                .iter()
                .find(|account| account.is_selected)
                .or_else(|| accounts.first()),
            _ => self.seen.as_deref(),
        }
    }

    pub fn sign_out(&mut self, cx: &mut Context<Self>) {
        self.forget();
        YoutubeAuth::global(cx).update(cx, |auth, cx| auth.sign_out(cx));
        cx.notify();
    }

    /// Acts as another brand account.
    pub fn select(&mut self, page_id: Option<String>, cx: &mut Context<Self>) {
        auth::select_page_id(page_id.clone());
        if let Accounts::Loaded(accounts) = &self.accounts {
            let mut accounts = accounts.as_ref().clone();
            for account in &mut accounts {
                account.is_selected = account.page_id == page_id;
            }
            self.accounts = Accounts::Loaded(Arc::new(accounts));
        }
        YoutubeAuth::global(cx).update(cx, |auth, cx| auth.refresh_account(cx));
        cx.notify();
    }
}
