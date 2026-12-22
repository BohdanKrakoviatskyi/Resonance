//! Port of `updater/store/updaterStore.ts`. There is no update feed: it stays idle and never
//! touches the network.

use super::Notify;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UpdaterStatus {
    #[default]
    Idle,
    Checking,
    Available,
    Downloading,
    Downloaded,
    Error,
}

#[derive(Clone, Debug, PartialEq)]
pub struct UpdateInfo {
    pub version: String,
    pub release_notes: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DownloadProgress {
    pub percent: f32,
    pub transferred: u64,
    pub total: u64,
    pub bytes_per_second: u64,
}

/// The app updater.
#[derive(Default)]
pub struct Updater {
    pub status: UpdaterStatus,
    pub update_info: Option<UpdateInfo>,
    pub is_dialog_open: bool,
    pub download_progress: Option<DownloadProgress>,
    pub error: Option<String>,
    pub dismissed_version: Option<String>,
}

global_store!(Updater);

impl Updater {
    /// Finds nothing: there is no update feed.
    pub fn check_for_updates(&mut self, cx: &mut impl Notify) {
        self.status = UpdaterStatus::Idle;
        self.error = None;
        cx.changed();
    }

    pub fn skip_update(&mut self, cx: &mut impl Notify) {
        self.dismissed_version = self.update_info.as_ref().map(|info| info.version.clone());
        self.is_dialog_open = false;
        cx.changed();
    }

    pub fn open_dialog(&mut self, cx: &mut impl Notify) {
        self.is_dialog_open = self.update_info.is_some();
        cx.changed();
    }

    pub fn reset(&mut self, cx: &mut impl Notify) {
        *self = Self {
            dismissed_version: self.dismissed_version.take(),
            ..Default::default()
        };
        cx.changed();
    }
}
