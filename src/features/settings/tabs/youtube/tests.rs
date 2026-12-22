use std::time::Duration;

use gpui::AppContext as _;

use super::YoutubeTab;
use crate::{innertube::account::AccountInfo, theme::ThemeMode};

fn account(name: &str, selected: bool) -> AccountInfo {
    AccountInfo {
        name: name.into(),
        handle: Some("@snapshot".into()),
        avatar_url: None,
        email: Some("snapshot@example.com".into()),
        page_id: (!selected).then(|| "brand".into()),
        has_channel: true,
        is_selected: selected,
    }
}

#[test]
#[ignore = "draws pictures"]
fn snapshot_settings_youtube() {
    for (mode, name) in [
        (ThemeMode::Dark, "youtube-dark"),
        (ThemeMode::Light, "youtube-light"),
    ] {
        let mut tab = None;
        let mut shot = crate::snapshot::Snapshot::open(660., 440., mode, |window, cx| {
            let view = cx.new(|cx| YoutubeTab::new(window, cx));
            tab = Some(view.clone());
            view
        });
        let tab = tab.expect("the tab is built");
        shot.settle(Duration::from_secs(1));
        shot.save(name);
        shot.update(|_, cx| {
            let session = tab.read(cx).session.clone();
            session.update(cx, |session, cx| {
                session.pretend(
                    vec![account("First Channel", true), account("Brand", false)],
                    cx,
                )
            });
        });
        shot.settle(Duration::from_secs(1));
        shot.save(&format!("{name}-signed-in"));
    }
}
