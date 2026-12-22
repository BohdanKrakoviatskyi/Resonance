use std::time::Duration;

use gpui::AppContext as _;

use super::DiscordTab;
use crate::theme::ThemeMode;

#[test]
#[ignore = "draws pictures"]
fn snapshot_settings_discord() {
    for (mode, name) in [
        (ThemeMode::Dark, "discord-dark"),
        (ThemeMode::Light, "discord-light"),
    ] {
        let mut shot = crate::snapshot::Snapshot::open(660., 720., mode, |window, cx| {
            cx.new(|cx| DiscordTab::new(window, cx))
        });
        shot.settle(Duration::from_secs(1));
        shot.save(name);
    }
}
