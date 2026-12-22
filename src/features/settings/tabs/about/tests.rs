use std::time::Duration;

use gpui::AppContext as _;

use super::AboutTab;
use crate::theme::ThemeMode;

#[test]
#[ignore = "draws pictures"]
fn snapshot_settings_about() {
    for (mode, name) in [
        (ThemeMode::Dark, "about-dark"),
        (ThemeMode::Light, "about-light"),
    ] {
        let mut shot = crate::snapshot::Snapshot::open(660., 400., mode, |window, cx| {
            cx.new(|cx| AboutTab::new(window, cx))
        });
        shot.settle(Duration::from_secs(1));
        shot.save(name);
    }
}
