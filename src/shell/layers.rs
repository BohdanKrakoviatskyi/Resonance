//! Every overlay of the window, mounted once; each draws nothing while it is closed.

use gpui::{AnyView, AppContext as _, Context, Entity, Window};

use super::{PageBackdropLayer, RightDrawer};
use crate::{
    features::{
        connectivity::ConnectivityBanner,
        friends::FriendsModal,
        home::WaveSettingsModal,
        library::{local::LocalDropZone, modals::LibraryModals},
        lyrics::{LyricsSearchDialog, ReportLyricsDialog},
        player::{FullscreenPlayer, MiniPlayer, StatsModal},
        profile::ProfileModal,
        search::SearchPanel,
        settings::SettingsModal,
        share::ShareModal,
        updater::UpdateDialog,
        youtube_auth::YoutubeAuthDialog,
    },
    ui::ToastLayer,
};

/// The entities the frame places around the page.
pub(super) struct Layers {
    pub backdrop: AnyView,
    pub mini_player: AnyView,
    pub drawer: Entity<RightDrawer>,
    pub fullscreen: AnyView,
    /// Search and the dialogs, bottom to top.
    pub overlays: Vec<AnyView>,
}

impl Layers {
    pub fn new<T: 'static>(window: &mut Window, cx: &mut Context<T>) -> Self {
        Self {
            backdrop: cx.new(|cx| PageBackdropLayer::new(window, cx)).into(),
            mini_player: cx.new(|cx| MiniPlayer::new(window, cx)).into(),
            drawer: cx.new(|cx| RightDrawer::new(window, cx)),
            fullscreen: cx.new(|cx| FullscreenPlayer::new(window, cx)).into(),
            overlays: vec![
                cx.new(|cx| SearchPanel::new(window, cx)).into(),
                cx.new(|cx| SettingsModal::new(window, cx)).into(),
                cx.new(|cx| ProfileModal::new(window, cx)).into(),
                cx.new(|cx| FriendsModal::new(window, cx)).into(),
                cx.new(|cx| ShareModal::new(window, cx)).into(),
                cx.new(|cx| LibraryModals::new(window, cx)).into(),
                cx.new(|cx| WaveSettingsModal::new(window, cx)).into(),
                cx.new(|cx| StatsModal::new(window, cx)).into(),
                cx.new(|cx| LyricsSearchDialog::new(window, cx)).into(),
                cx.new(|cx| ReportLyricsDialog::new(window, cx)).into(),
                cx.new(|cx| YoutubeAuthDialog::new(window, cx)).into(),
                cx.new(|cx| UpdateDialog::new(window, cx)).into(),
                cx.new(|cx| ConnectivityBanner::new(window, cx)).into(),
                // audio files dropped anywhere are imported
                cx.new(|cx| LocalDropZone::new(window, cx)).into(),
                cx.new(ToastLayer::new).into(),
            ],
        }
    }
}
