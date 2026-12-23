//! Port of `connectivity/store/{connectivityStore,connectionStatusStore}.ts`: whether YouTube
//! is reachable, from a probe.

use std::time::{Duration, Instant};

use gpui::{App, Context, Task};

use crate::{innertube, runtime};

const YOUTUBE_PROBE: &str = "https://music.youtube.com/generate_204";
const INTERNET_PROBE: &str = "https://www.gstatic.com/generate_204";
const PROBE_TIMEOUT: Duration = Duration::from_secs(6);
const PROBE_EVERY: Duration = Duration::from_secs(30);
pub const TRIP_COUNT: usize = 2;
pub const TRIP_WINDOW: Duration = Duration::from_secs(60);

/// What is wrong; there is no backend server, so only these two can happen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectionIssue {
    Offline,
    YoutubeBlocked,
}

/// The state of the connection.
#[derive(Default)]
pub struct Connectivity {
    pub active_issue: Option<ConnectionIssue>,
    pub modal_open: bool,
    pub checking: bool,
    /// Unix milliseconds of the last probe.
    pub checked_at: Option<i64>,
    failures: Vec<Instant>,
    shown: Vec<ConnectionIssue>,
    probe: Option<Task<()>>,
    _timer: Option<Task<()>>,
}

global_store!(Connectivity);

async fn reachable(url: &str) -> bool {
    innertube::http()
        .head(url)
        .timeout(PROBE_TIMEOUT)
        .send()
        .await
        .is_ok()
}

async fn probe() -> Option<ConnectionIssue> {
    if reachable(YOUTUBE_PROBE).await {
        None
    } else if reachable(INTERNET_PROBE).await {
        Some(ConnectionIssue::YoutubeBlocked)
    } else {
        Some(ConnectionIssue::Offline)
    }
}

pub(super) fn init(cx: &mut App) {
    super::install(Connectivity::default(), cx).update(cx, |this, cx| {
        this._timer = Some(cx.spawn(async move |this, cx| {
            loop {
                if this.update(cx, |this, cx| this.check(cx)).is_err() {
                    return;
                }
                cx.background_executor().timer(PROBE_EVERY).await;
            }
        }));
    });
}

impl Connectivity {
    pub fn is_online(&self) -> bool {
        self.active_issue != Some(ConnectionIssue::Offline)
    }

    pub fn youtube_reachable(&self) -> bool {
        self.active_issue.is_none()
    }

    /// Probes now, unless a probe is running.
    pub fn check(&mut self, cx: &mut Context<Self>) {
        if self.checking {
            return;
        }
        self.checking = true;
        cx.notify();
        self.probe = Some(cx.spawn(async move |this, cx| {
            let answer = runtime::io(probe()).await;
            let _ = this.update(cx, |this, cx| {
                this.checking = false;
                if let Ok(issue) = answer {
                    this.checked_at = Some(chrono::Utc::now().timestamp_millis());
                    this.present(issue);
                }
                cx.notify();
            });
        }));
    }

    /// The dialog opens by itself once per kind of issue.
    fn present(&mut self, issue: Option<ConnectionIssue>) {
        self.active_issue = issue;
        match issue {
            Some(issue) if !self.shown.contains(&issue) => {
                self.shown.push(issue);
                self.modal_open = true;
            }
            Some(_) => {}
            None => {
                self.modal_open = false;
                self.failures.clear();
            }
        }
    }

    /// A request failed on the network: two within a minute trigger a probe.
    pub fn record_failure(&mut self, cx: &mut Context<Self>) {
        let now = Instant::now();
        self.failures.retain(|at| now - *at <= TRIP_WINDOW);
        self.failures.push(now);
        if self.failures.len() >= TRIP_COUNT {
            self.check(cx);
        }
    }

    pub fn open_modal(&mut self, cx: &mut Context<Self>) {
        self.modal_open = self.active_issue.is_some();
        cx.notify();
    }

    pub fn close_modal(&mut self, cx: &mut Context<Self>) {
        self.modal_open = false;
        cx.notify();
    }
}
