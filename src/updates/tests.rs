use super::*;

/// A throwaway key; the signature is by `tauri signer sign`, over `new version`.
const KEY: &str = "RWSG43mF4YiKLP81qQImFdju+Zn5Pb7uiOAsJrjA0csdVlJtEmalDyqD";
const FILE: &str = "Resonance_2.3.0_x64.exe";
const SIGNATURE: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVTRzQzbUY0WWlLTEMzcVMzaW9GNlRTRmhiTUdvbXprdEpnRlhrdU0xOTEvVzUyd21DYTBTQ0tIUERPN2prU1hZRUl6UW5MRWszVUxMVWVEQXB4eVRGWGUyOVhBa3I0UGcwPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4MDI3NjEzCWZpbGU6UmVzb25hbmNlXzIuMy4wX3g2NC5leGUKb1ZwWW5nM3hheGhxdFM0ckQ1b21Jb0Q3VGt3RW5zNjdIWEpTSjM3QXZVN2hTY3haTEZQc0s4UGE0eWtZcnVQOTU4RUNsL2RpaDRDaFdSWWxqU08wQ3c9PQo=";

fn release(tag: &str, files: &[&str]) -> Release {
    Release {
        tag_name: tag.to_owned(),
        body: Some("Notes".to_owned()),
        draft: false,
        assets: files
            .iter()
            .map(|name| Asset {
                name: (*name).to_owned(),
                browser_download_url: format!("https://example.com/{tag}/{name}"),
            })
            .collect(),
    }
}

/// A complete release of this player.
fn resonance(version: &str) -> Release {
    let file = windows_file_name(version);
    release(&format!("resonance-v{version}"), &[&file, &format!("{file}.sig")])
}

/// A complete release published before the rename.
fn legacy(version: &str) -> Release {
    let file = legacy_windows_file_name(version);
    release(&format!("liner-v{version}"), &[&file, &format!("{file}.sig")])
}

fn find(releases: Vec<Release>) -> Option<Update> {
    newest(
        releases,
        &Version::new(2, 2, 0),
        windows_file_name,
        legacy_windows_file_name,
    )
}

#[test]
fn takes_the_newest_release_of_this_player() {
    let update = find(vec![resonance("2.3.0"), resonance("2.10.0"), resonance("2.9.1")]).unwrap();
    assert_eq!(update.version, "2.10.0");
    assert_eq!(update.url, "https://example.com/resonance-v2.10.0/Resonance_2.10.0_x64.exe");
    assert!(update.signature_url.ends_with("/Resonance_2.10.0_x64.exe.sig"));
}

#[test]
fn reads_legacy_preview_releases() {
    let update = find(vec![legacy("2.3.0")]).unwrap();
    assert_eq!(update.version, "2.3.0");
    assert_eq!(
        update.url,
        "https://example.com/liner-v2.3.0/Liner_2.3.0_x64.exe"
    );
    assert!(update.signature_url.ends_with("/Liner_2.3.0_x64.exe.sig"));
}

#[test]
fn prefers_a_newer_resonance_release_over_a_legacy_one() {
    let update = find(vec![legacy("2.4.0"), resonance("2.5.0")]).unwrap();
    assert_eq!(update.version, "2.5.0");
    assert_eq!(
        update.url,
        "https://example.com/resonance-v2.5.0/Resonance_2.5.0_x64.exe"
    );
}

#[test]
fn ignores_other_apps_and_old_versions() {
    let files = ["Resonance_9.0.0_x64.exe", "Resonance_9.0.0_x64.exe.sig"];
    assert_eq!(
        find(vec![
            release("v9.0.0", &files),
            release("mobile-v9.0.0", &files),
            release("resonance-vnext", &files),
            resonance("2.2.0"),
            resonance("2.1.9"),
        ]),
        None
    );
}

#[test]
fn ignores_drafts_and_unfinished_releases() {
    let mut draft = resonance("3.0.0");
    draft.draft = true;
    let unsigned = release("resonance-v2.9.0", &["Resonance_2.9.0_x64.exe"]);
    assert_eq!(find(vec![draft, unsigned]), None);
}

#[test]
fn accepts_a_genuine_file() {
    verify(KEY, FILE, SIGNATURE, b"new version").unwrap();
}

#[test]
fn refuses_anything_else() {
    let refused = |key, file, signature, bytes: &[u8]| {
        matches!(
            verify(key, file, signature, bytes),
            Err(UpdateError::Untrusted(_))
        )
    };
    assert!(refused(KEY, FILE, SIGNATURE, b"evil version"));
    // a good signature, but of another release
    assert!(refused(KEY, "Resonance_2.4.0_x64.exe", SIGNATURE, b"new version"));
    assert!(refused(PUBLIC_KEY, FILE, SIGNATURE, b"new version"));
    assert!(refused(KEY, FILE, "", b"new version"));
}

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("resonance-updates-{name}-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn replaces_the_executable_and_keeps_the_old_one_aside() {
    let dir = folder("install");
    let executable = dir.join("resonance.exe");
    let downloaded = beside(&executable, "new");
    let previous = beside(&executable, "old");
    fs::write(&executable, "current").unwrap();
    fs::write(&downloaded, "next").unwrap();
    fs::write(&previous, "older").unwrap();

    install_file(&downloaded, &executable).unwrap();

    assert_eq!(fs::read_to_string(&executable).unwrap(), "next");
    assert_eq!(fs::read_to_string(&previous).unwrap(), "current");
    assert!(!downloaded.exists());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_missing_update_leaves_the_executable_alone() {
    let dir = folder("missing");
    let executable = dir.join("resonance.exe");
    fs::write(&executable, "current").unwrap();

    assert!(install_file(&beside(&executable, "new"), &executable).is_err());

    assert_eq!(fs::read_to_string(&executable).unwrap(), "current");
    fs::remove_dir_all(dir).unwrap();
}

/// The installer of Resonance on Tauri carries a signature by the real key.
fn published(file: &str) -> Update {
    let url = format!(
        "https://github.com/{REPOSITORY}/releases/download/v0.17.1/Resonance_0.17.1_x64-setup.exe"
    );
    Update {
        version: "0.17.1".to_owned(),
        notes: None,
        file: file.to_owned(),
        signature_url: format!("{url}.sig"),
        url,
    }
}

#[tokio::test]
#[ignore = "network"]
async fn downloads_a_file_signed_by_the_release_key() {
    let dir = folder("download");
    let executable = dir.join("resonance.exe");
    let mut last = (0, 0);
    let update = published("Resonance_0.17.1_x64-setup.exe");
    let path = download(&update, &executable, |done, total| last = (done, total))
        .await
        .unwrap();
    assert_eq!(path, download_path(&executable, &update.file));
    let size = fs::metadata(&path).unwrap().len();
    assert_eq!(last, (size, size));
    fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
#[ignore = "network"]
async fn writes_nothing_when_the_signature_is_for_another_file() {
    let dir = folder("refused");
    let executable = dir.join("resonance.exe");
    let update = published("Resonance_0.17.1_x64.exe");
    let answer = download(&update, &executable, |_, _| {}).await;
    assert!(matches!(answer, Err(UpdateError::Untrusted(_))));
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
    fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
#[ignore = "network"]
async fn github_lists_the_releases() {
    let releases: Vec<Release> = HTTP
        .get(format!("https://api.github.com/repos/{REPOSITORY}/releases?per_page=50"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(releases.iter().any(|release| release.tag_name == "v0.17.1"));
}

#[test]
fn names_the_file_of_this_system() {
    let name = file_name("2.0.0-preview.4").expect("this system has a release file");
    if cfg!(target_os = "windows") {
        assert_eq!(name, "Resonance_2.0.0-preview.4_x64.exe");
    } else if cfg!(target_os = "macos") {
        assert_eq!(name, "Resonance_2.0.0-preview.4_macos-arm64.dmg");
    } else {
        assert_eq!(name, "Resonance_2.0.0-preview.4_linux_x64.AppImage");
    }
}

#[test]
fn offers_the_file_of_this_system_and_no_other() {
    // every system's file in one release: the installer must take the one it can unpack
    let assets: Vec<String> = [
        "Resonance_2.1.0_macos-arm64.dmg",
        "Resonance_2.1.0_x64.exe",
        "Resonance_2.1.0_linux_x64.AppImage",
    ]
    .iter()
    .flat_map(|file| [(*file).to_owned(), format!("{file}.sig")])
    .collect();
    let assets: Vec<&str> = assets.iter().map(String::as_str).collect();

    let update =
        newest_for_this_system(vec![release("resonance-v2.1.0", &assets)], &Version::new(2, 0, 0))
            .expect("a newer release of this system");

    let own = file_name("2.1.0").expect("this system has a release file");
    assert_eq!(update.file, own);
    assert!(update.url.ends_with(&format!("/{own}")));
}

#[test]
fn a_newer_preview_is_offered_and_the_same_one_is_not() {
    let current = Version::parse("2.0.0-preview.3").unwrap();
    let newest_release = || vec![resonance("2.0.0-preview.4"), resonance("2.0.0-preview.3")];
    let found = newest(
        newest_release(),
        &current,
        windows_file_name,
        legacy_windows_file_name,
    )
    .expect("a newer preview");
    assert_eq!(found.version, "2.0.0-preview.4");
    let same = Version::parse("2.0.0-preview.4").unwrap();
    assert_eq!(
        newest(newest_release(), &same, windows_file_name, legacy_windows_file_name),
        None
    );
}

#[cfg(target_os = "macos")]
#[test]
fn finds_the_app_bundle_of_the_executable() {
    let executable = PathBuf::from("/Applications/Resonance.app/Contents/MacOS/resonance");
    assert_eq!(
        app_bundle(&executable).unwrap(),
        PathBuf::from("/Applications/Resonance.app")
    );
    assert!(app_bundle(Path::new("/tmp/target/debug/resonance")).is_err());
}

#[cfg(target_os = "macos")]
#[test]
fn restarts_the_app_bundle_and_not_the_bare_executable() {
    let executable = PathBuf::from("/Applications/Resonance.app/Contents/MacOS/resonance");
    assert_eq!(
        restart_path(&executable),
        PathBuf::from("/Applications/Resonance.app")
    );
    assert_eq!(
        restart_path(Path::new("/tmp/target/debug/resonance")),
        PathBuf::from("/tmp/target/debug/resonance")
    );
}

#[cfg(target_os = "macos")]
#[test]
fn leaves_the_terminal_only_when_started_in_one_without_arguments() {
    assert!(detach_wanted(true, false, true));
    assert!(!detach_wanted(false, false, true));
    assert!(!detach_wanted(true, true, true));
    assert!(!detach_wanted(true, false, false));
}

#[cfg(target_os = "macos")]
#[test]
fn unpacks_the_app_out_of_the_image_and_swaps_it_in() {
    let dir = folder("image");
    let current = dir.join("Resonance.app");
    fs::create_dir_all(current.join("Contents/MacOS")).unwrap();
    fs::write(current.join("Contents/MacOS/resonance"), "current").unwrap();
    fs::write(current.join("Contents/Info.plist"), "current plist").unwrap();

    let payload = dir.join("payload/Resonance.app");
    fs::create_dir_all(payload.join("Contents/MacOS")).unwrap();
    fs::write(payload.join("Contents/MacOS/resonance"), "next").unwrap();
    fs::write(payload.join("Contents/Info.plist"), "next plist").unwrap();
    let image = dir.join("Resonance_2.1.0_macos-arm64.dmg");
    let created = std::process::Command::new("hdiutil")
        .args(["create", "-quiet", "-volname", "Resonance", "-srcfolder"])
        .arg(dir.join("payload"))
        .arg(&image)
        .arg("-format")
        .arg("UDZO")
        .status()
        .unwrap();
    assert!(created.success());

    let staged = dir.join("staged.app");
    unpack_image(&image, &staged).unwrap();
    assert_eq!(
        fs::read_to_string(staged.join("Contents/MacOS/resonance")).unwrap(),
        "next"
    );
    replace_bundle(&staged, &current).unwrap();

    assert_eq!(
        fs::read_to_string(current.join("Contents/MacOS/resonance")).unwrap(),
        "next"
    );
    assert_eq!(
        fs::read_to_string(current.join("Contents/Info.plist")).unwrap(),
        "next plist"
    );
    // the app it replaced waits for the next start
    assert_eq!(
        fs::read_to_string(beside(&current, "old").join("Contents/MacOS/resonance")).unwrap(),
        "current"
    );
    fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
#[ignore = "network"]
async fn finds_the_preview_after_the_one_installed() {
    let releases: Vec<Release> = HTTP
        .get(format!("https://api.github.com/repos/{REPOSITORY}/releases?per_page=50"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let current = Version::parse("2.0.0-preview.2").unwrap();
    let found = newest_for_this_system(releases, &current).expect("the preview after this one");
    assert_eq!(found.version, "2.0.0-preview.3");
    assert_eq!(found.file, file_name("2.0.0-preview.3").unwrap());
}
