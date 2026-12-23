use std::{sync::Arc, time::Duration};

use gpui::AppContext as _;

use super::{AccountTab, Provider};
use crate::{
    soundcloud::session,
    state::{Profile, SoundCloudAuth, SoundCloudStatus, YoutubeAuth, YoutubeStatus},
    theme::ThemeMode,
};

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
        shot.update(|_, cx| {
            SoundCloudAuth::global(cx).update(cx, |auth, cx| {
                auth.status = SoundCloudStatus::SignedIn(Arc::new(session::Profile {
                    id: 1,
                    username: "Snapshot Listener".into(),
                    avatar_url: None,
                }));
                cx.notify();
            })
        });
        shot.settle(Duration::from_secs(1));
        shot.save(&format!("{name}-soundcloud"));
        shot.update(|_, cx| {
            crate::state::YoutubeAuth::global(cx).update(cx, |auth, cx| {
                auth.status = crate::state::YoutubeStatus::SignedIn(Arc::default());
                cx.notify();
            })
        });
        shot.settle(Duration::from_secs(1));
        shot.save(&format!("{name}-services"));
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

#[test]
#[ignore = "starts the app"]
fn switching_the_youtube_account_off_asks_and_signs_out() {
    let mut built = None;
    let mut shot = crate::snapshot::Snapshot::open(660., 440., ThemeMode::Dark, |window, cx| {
        let view = cx.new(|cx| AccountTab::new(window, cx));
        built = Some(view.clone());
        view
    });
    let tab = built.expect("the tab is built");
    shot.update(|_, cx| {
        YoutubeAuth::global(cx).update(cx, |auth, cx| {
            auth.status = YoutubeStatus::SignedIn(Arc::default());
            cx.notify();
        });
    });
    shot.settle(Duration::from_millis(300));
    shot.update(|_, cx| {
        tab.update(cx, |tab, cx| {
            tab.ask(Provider::Youtube, cx);
            assert!(tab.confirm_disconnect, "the switch asks before it signs out");
        });
    });
    shot.update(|_, cx| tab.update(cx, |tab, cx| tab.disconnect(cx)));
    shot.update(|_, cx| {
        assert!(matches!(
            YoutubeAuth::global(cx).read(cx).status,
            YoutubeStatus::SignedOut
        ));
    });
}
