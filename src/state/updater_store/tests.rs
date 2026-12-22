use gpui::{AppContext as _, Entity, TestAppContext};

use super::*;

fn updater(cx: &mut TestAppContext) -> Entity<Updater> {
    crate::state::test_data_dir();
    cx.new(|_| Updater::default())
}

fn offer(updater: &Entity<Updater>, version: &str, asked: bool, cx: &mut TestAppContext) -> bool {
    updater.update(cx, |this, cx| {
        this.checked(Ok(Some(Update::sample(version))), asked, cx);
        this.is_dialog_open
    })
}

#[gpui::test]
fn a_skipped_version_is_offered_only_when_asked(cx: &mut TestAppContext) {
    let updater = updater(cx);
    assert!(offer(&updater, "2.3.0", false, cx));
    updater.update(cx, |this, cx| this.skip_update(cx));
    assert!(!offer(&updater, "2.3.0", false, cx));
    assert!(offer(&updater, "2.4.0", false, cx));
    updater.update(cx, |this, cx| this.skip_update(cx));
    assert!(offer(&updater, "2.4.0", true, cx));
}

#[gpui::test]
fn only_a_check_by_hand_reports_a_failure(cx: &mut TestAppContext) {
    let updater = updater(cx);
    let status = |asked, cx: &mut TestAppContext| {
        updater.update(cx, |this, cx| {
            this.checked(Err(UpdateError::Unsupported), asked, cx);
            (this.status, this.error.is_some())
        })
    };
    assert_eq!(status(false, cx), (UpdaterStatus::Idle, false));
    assert_eq!(status(true, cx), (UpdaterStatus::Error, true));
}

#[test]
fn progress_counts_whole_percents() {
    assert_eq!(DownloadProgress::new(1, 3).percent, 33);
    assert_eq!(DownloadProgress::new(5, 0).percent, 0);
    assert_eq!(DownloadProgress::new(9, 8).percent, 100);
}
