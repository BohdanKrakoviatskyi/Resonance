use super::*;

/// A throwaway key; the signature is by `tauri signer sign`, over `new version`.
const KEY: &str = "RWRHqjjAjxwNo7OEXxJBGZ06blScrTmF0izKwK/ZrTdACbfXvo3QqZ1v";
const FILE: &str = "Liner_2.3.0_x64.exe";
const SIGNATURE: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVSSHFqakFqeHdOb3lGZXl3Wk9kalk4KzlMb3BadGN4Zmxpa3FzR1pSVUljSWttNGNyeEYxSEV3MHVpelJna3FtVk5pa21pT1RDa3A5Ly9Uc1llY3BGSHFrcEQrSGl1YmdZPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk3OTgxNzY3CWZpbGU6TGluZXJfMi4zLjBfeDY0LmV4ZQpMWEQybmFyaTVYa3BPZ3lEV1Vzcm5qRnAxQ3RKM1doOURTVzB2bXEzYTZONjdSeEF1T3BsR2w4bkNHS0xMKzVnclU2KzVUZFhIa2QvYU9MQlJUV1ZDQT09Cg==";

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
fn liner(version: &str) -> Release {
    let file = windows_file_name(version);
    release(
        &format!("liner-notes-v{version}"),
        &[&file, &format!("{file}.sig")],
    )
}

fn find(releases: Vec<Release>) -> Option<Update> {
    newest(releases, &Version::new(2, 2, 0), windows_file_name)
}

#[test]
fn takes_the_newest_release_of_this_player() {
    let update = find(vec![liner("2.3.0"), liner("2.10.0"), liner("2.9.1")]).unwrap();
    assert_eq!(update.version, "2.10.0");
    assert_eq!(
        update.url,
        "https://example.com/liner-notes-v2.10.0/Liner_2.10.0_x64.exe"
    );
    assert!(update.signature_url.ends_with("/Liner_2.10.0_x64.exe.sig"));
}

#[test]
fn ignores_other_apps_and_old_versions() {
    let files = ["Liner_9.0.0_x64.exe", "Liner_9.0.0_x64.exe.sig"];
    assert_eq!(
        find(vec![
            release("v9.0.0", &files),
            release("mobile-v9.0.0", &files),
            release("liner-notes-vnext", &files),
            liner("2.2.0"),
            liner("2.1.9"),
        ]),
        None
    );
}

#[test]
fn ignores_drafts_and_unfinished_releases() {
    let mut draft = liner("3.0.0");
    draft.draft = true;
    let unsigned = release("liner-notes-v2.9.0", &["Liner_2.9.0_x64.exe"]);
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
    assert!(refused(
        KEY,
        "Liner_2.4.0_x64.exe",
        SIGNATURE,
        b"new version"
    ));
    assert!(refused(PUBLIC_KEY, FILE, SIGNATURE, b"new version"));
    assert!(refused(KEY, FILE, "", b"new version"));
}

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("liner-updates-{name}-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn replaces_the_executable_and_keeps_the_old_one_aside() {
    let dir = folder("install");
    let executable = dir.join("liner.exe");
    let downloaded = beside(&executable, "new");
    let previous = beside(&executable, "old");
    fs::write(&executable, "current").unwrap();
    fs::write(&downloaded, "next").unwrap();
    fs::write(&previous, "older").unwrap();

    install(&downloaded, &executable).unwrap();

    assert_eq!(fs::read_to_string(&executable).unwrap(), "next");
    assert_eq!(fs::read_to_string(&previous).unwrap(), "current");
    assert!(!downloaded.exists());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_missing_update_leaves_the_executable_alone() {
    let dir = folder("missing");
    let executable = dir.join("liner.exe");
    fs::write(&executable, "current").unwrap();

    assert!(install(&beside(&executable, "new"), &executable).is_err());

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
    let executable = dir.join("liner.exe");
    let mut last = (0, 0);
    let update = published("Resonance_0.17.1_x64-setup.exe");
    let path = download(&update, &executable, |done, total| last = (done, total))
        .await
        .unwrap();
    assert_eq!(path, dir.join("liner.exe.new"));
    let size = fs::metadata(&path).unwrap().len();
    assert_eq!(last, (size, size));
    fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
#[ignore = "network"]
async fn writes_nothing_when_the_signature_is_for_another_file() {
    let dir = folder("refused");
    let executable = dir.join("liner.exe");
    let update = published("Liner_0.17.1_x64.exe");
    let answer = download(&update, &executable, |_, _| {}).await;
    assert!(matches!(answer, Err(UpdateError::Untrusted(_))));
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
    fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
#[ignore = "network"]
async fn github_lists_the_releases() {
    let releases: Vec<Release> = HTTP
        .get(format!(
            "https://api.github.com/repos/{REPOSITORY}/releases?per_page=50"
        ))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(releases.iter().any(|release| release.tag_name == "v0.17.1"));
}
