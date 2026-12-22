use std::time::Duration;

use gpui::AppContext as _;

use super::OverlayTab;
use crate::{state::OverlaySettings, theme::ThemeMode};

#[test]
#[ignore = "draws pictures"]
fn snapshot_settings_overlay() {
    for (mode, name) in [
        (ThemeMode::Dark, "overlay-dark"),
        (ThemeMode::Light, "overlay-light"),
    ] {
        let mut shot = crate::snapshot::Snapshot::open(660., 700., mode, |window, cx| {
            cx.new(|cx| OverlayTab::new(window, cx))
        });
        shot.update(|_, cx| {
            OverlaySettings::global(cx).update(cx, |settings, cx| {
                settings.update_values(
                    |values| {
                        values.enabled = true;
                        values.mascot_unlocked = true;
                        values.shortcut = "Control+Shift+L".into();
                    },
                    cx,
                )
            })
        });
        shot.settle(Duration::from_secs(1));
        shot.save(name);
        if mode == ThemeMode::Dark {
            shot.update(|_, cx| {
                OverlaySettings::global(cx).update(cx, |settings, cx| {
                    settings.update_values(|values| values.enabled = false, cx)
                })
            });
            shot.settle(Duration::from_secs(1));
            shot.save("overlay-off");
        }
    }
}
