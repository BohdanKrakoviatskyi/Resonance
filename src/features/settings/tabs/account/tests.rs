use std::time::Duration;

use gpui::AppContext as _;

use super::AccountTab;
use crate::{state::Profile, theme::ThemeMode};

#[test]
#[ignore = "draws pictures"]
fn snapshot_settings_account() {
    for (mode, name) in [
        (ThemeMode::Dark, "account-dark"),
        (ThemeMode::Light, "account-light"),
    ] {
        let mut tab = None;
        let mut shot = crate::snapshot::Snapshot::open(660., 440., mode, |window, cx| {
            let view = cx.new(|cx| AccountTab::new(window, cx));
            tab = Some(view.clone());
            view
        });
        let tab = tab.expect("the tab is built");
        shot.update(|_, cx| {
            Profile::global(cx).update(cx, |profile, cx| {
                profile.display_name = "Snapshot Person".into();
                profile.username = "snapshot".into();
                cx.notify();
            })
        });
        shot.settle(Duration::from_secs(1));
        shot.save(name);
        if mode == ThemeMode::Dark {
            shot.update(|_, cx| {
                tab.update(cx, |tab, cx| {
                    tab.confirm_disconnect = true;
                    cx.notify();
                })
            });
            shot.settle(Duration::from_secs(1));
            shot.save("account-disconnect");
        }
    }
}
