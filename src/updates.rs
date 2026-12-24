//! Updates from the GitHub releases of this repository.
//!
//! The repository also holds Resonance on Tauri (`v*`) and its phone app (`mobile-v*`), so the
//! releases of this player are told apart by their tag, `resonance-v<version>`. An update is one
//! executable. It replaces the running one only when its minisign signature is good and names
//! exactly that file, so neither another version nor the installer of another app can pass for it.

use std::{
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
    sync::LazyLock,
    time::Duration,
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use minisign_verify::{PublicKey, Signature};
use reqwest::{Client, Response};
use semver::Version;
use serde::Deserialize;

/// The release this build came from: the workflow stamps preview builds with the tag's version, so
/// a preview compares itself with the one after it. A build from the source tree has only the
/// package version.
pub const VERSION: &str = match option_env!("RESONANCE_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};
const REPOSITORY: &str = "BohdanKrakoviatskyi/Resonance";
const TAG_PREFIX: &str = "resonance-v";
const LEGACY_TAG_PREFIX: &str = "liner-v";
/// The other half is the `TAURI_SIGNING_PRIVATE_KEY` secret of the repository, which signs the
/// updates of Resonance on Tauri as well.
const PUBLIC_KEY: &str = "RWTZpf+GOrYqAvzznorxZ9+j8d8T2xOcWb+hqu21/xTM70+YguDyfv8s";
const ANSWER_TIMEOUT: Duration = Duration::from_secs(20);
/// The longest silence in the middle of a download.
const READ_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_SIZE: u64 = 512 * 1024 * 1024;

static HTTP: LazyLock<Client> = LazyLock::new(|| {
    Client::builder()
        .user_agent(concat!("resonance-gpui/", env!("CARGO_PKG_VERSION")))
        .https_only(true)
        .connect_timeout(Duration::from_secs(8))
        .read_timeout(READ_TIMEOUT)
        .build()
        .unwrap_or_default()
});

#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    #[error("the update server did not answer: {0}")]
    Network(#[from] reqwest::Error),
    #[error("the update is not genuine: {0}")]
    Untrusted(&'static str),
    #[error("the app folder is not writable: {0}")]
    Folder(io::Error),
    #[error("there are no releases for this system")]
    Unsupported,
    #[error("the update could not be put in place: {0}")]
    Install(io::Error),
}

impl UpdateError {
    /// The i18n key of the text shown to the listener.
    pub fn message_key(&self) -> &'static str {
        match self {
            Self::Network(_) => "updater.error_network",
            Self::Untrusted(_) => "updater.error_untrusted",
            Self::Folder(_) => "updater.error_folder",
            Self::Unsupported => "updater.error_unsupported",
            Self::Install(_) => "updater.error_install",
        }
    }
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

/// A newer release with a file for this system.
#[derive(Clone, Debug, PartialEq)]
pub struct Update {
    pub version: String,
    pub notes: Option<String>,
    file: String,
    url: String,
    signature_url: String,
}

#[cfg(test)]
impl Update {
    pub fn sample(version: &str) -> Self {
        let file = windows_file_name(version);
        Self {
            version: version.to_owned(),
            notes: None,
            url: format!("https://example.com/{file}"),
            signature_url: format!("https://example.com/{file}.sig"),
            file,
        }
    }
}

/// The page of a release.
pub fn release_url(version: &str) -> String {
    format!("https://github.com/{REPOSITORY}/releases/tag/{TAG_PREFIX}{version}")
}

/// What the release workflow calls the file of this system; `None` where it builds nothing.
fn file_name(version: &str) -> Option<String> {
    if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        Some(windows_file_name(version))
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        Some(format!("Resonance_{version}_macos-arm64.dmg"))
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Some(format!("Resonance_{version}_linux_x64.AppImage"))
    } else {
        None
    }
}

fn windows_file_name(version: &str) -> String {
    format!("Resonance_{version}_x64.exe")
}

fn legacy_windows_file_name(version: &str) -> String {
    format!("Liner_{version}_x64.exe")
}

fn release_version(tag: &str) -> Option<Version> {
    let rest = tag
        .strip_prefix(TAG_PREFIX)
        .or_else(|| tag.strip_prefix(LEGACY_TAG_PREFIX))?;
    Version::parse(rest).ok()
}

/// The newest release above `current` that holds both the file and its signature.
fn newest(
    releases: Vec<Release>,
    current: &Version,
    file_name: impl Fn(&str) -> String,
    legacy_file_name: impl Fn(&str) -> String,
) -> Option<Update> {
    releases
        .into_iter()
        .filter(|release| !release.draft)
        .filter_map(|release| {
            let version = release_version(&release.tag_name)?;
            if version <= *current {
                return None;
            }
            let find = |name: &str| {
                release
                    .assets
                    .iter()
                    .find(|asset| asset.name == name)
                    .map(|asset| asset.browser_download_url.clone())
            };
            let version_text = version.to_string();
            let file = file_name(&version_text);
            let (file, url) = match find(&file) {
                Some(url) => (file, url),
                None => {
                    let legacy = legacy_file_name(&version_text);
                    let url = find(&legacy)?;
                    (legacy, url)
                }
            };
            let signature_url = find(&format!("{file}.sig"))?;
            let update = Update {
                version: version_text,
                url,
                signature_url,
                notes: release.body.filter(|body| !body.trim().is_empty()),
                file,
            };
            Some((version, update))
        })
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, update)| update)
}

/// Asks GitHub for a newer version.
pub async fn check() -> Result<Option<Update>, UpdateError> {
    if file_name(VERSION).is_none() {
        return Err(UpdateError::Unsupported);
    }
    let releases = HTTP
        .get(format!(
            "https://api.github.com/repos/{REPOSITORY}/releases?per_page=50"
        ))
        .header("Accept", "application/vnd.github+json")
        .timeout(ANSWER_TIMEOUT)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let current = Version::parse(VERSION).expect("the package version is a semantic version");
    Ok(newest_for_this_system(releases, &current))
}

/// The newest release holding the file this system installs, not the one of another system.
fn newest_for_this_system(releases: Vec<Release>, current: &Version) -> Option<Update> {
    newest(
        releases,
        current,
        |version| file_name(version).unwrap_or_default(),
        legacy_windows_file_name,
    )
}

/// Downloads an update, checks it and puts it beside the running executable.
/// `progress` hears the bytes so far and the whole size (0 when unknown).
pub async fn download(
    update: &Update,
    executable: &Path,
    progress: impl FnMut(u64, u64),
) -> Result<PathBuf, UpdateError> {
    let signature = HTTP
        .get(&update.signature_url)
        .timeout(ANSWER_TIMEOUT)
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
    let answer = HTTP.get(&update.url).send().await?.error_for_status()?;
    let bytes = read(answer, progress).await?;
    let (file, target) = (update.file.clone(), download_path(executable, &update.file));
    // hashing and writing tens of megabytes would hold up the network threads
    tokio::task::spawn_blocking(move || {
        verify(PUBLIC_KEY, &file, &signature, &bytes)?;
        if let Some(folder) = target.parent() {
            fs::create_dir_all(folder).map_err(UpdateError::Folder)?;
        }
        fs::write(&target, &bytes).map_err(UpdateError::Folder)?;
        make_executable(&target).map_err(UpdateError::Folder)?;
        Ok(target)
    })
    .await
    .map_err(|error| UpdateError::Install(io::Error::other(error)))?
}

/// Where the downloaded file waits. Windows renames it over the running executable, so it goes
/// beside it; an app bundle must not be written into, so the others unpack from the data folder.
fn download_path(executable: &Path, file: &str) -> PathBuf {
    if cfg!(windows) {
        beside(executable, "new")
    } else {
        crate::storage::data_dir().join("updates").join(file)
    }
}

async fn read(
    mut answer: Response,
    mut progress: impl FnMut(u64, u64),
) -> Result<Vec<u8>, UpdateError> {
    let total = answer.content_length().unwrap_or(0);
    let mut bytes = Vec::new();
    progress(0, total);
    while let Some(chunk) = answer.chunk().await? {
        bytes.extend_from_slice(&chunk);
        if bytes.len() as u64 > MAX_SIZE {
            return Err(UpdateError::Untrusted("it is too large"));
        }
        progress(bytes.len() as u64, total);
    }
    Ok(bytes)
}

/// Checks a signature made by `tauri signer sign` (a minisign signature in base64). The signed
/// comment holds the name of the file, which must be the one asked for.
fn verify(key: &str, file: &str, signature: &str, bytes: &[u8]) -> Result<(), UpdateError> {
    let key = PublicKey::from_base64(key)
        .map_err(|_| UpdateError::Untrusted("the public key is unreadable"))?;
    let signature = STANDARD
        .decode(signature.trim())
        .ok()
        .and_then(|raw| String::from_utf8(raw).ok())
        .and_then(|text| Signature::decode(&text).ok())
        .ok_or(UpdateError::Untrusted("the signature is unreadable"))?;
    key.verify(bytes, &signature, false)
        .map_err(|_| UpdateError::Untrusted("the signature does not match"))?;
    let signed = signature
        .trusted_comment()
        .split('\t')
        .find_map(|part| part.strip_prefix("file:"));
    if signed != Some(file) {
        return Err(UpdateError::Untrusted("the signature is for another file"));
    }
    Ok(())
}

#[cfg(unix)]
fn make_executable(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755))
}

#[cfg(not(unix))]
fn make_executable(_: &Path) -> io::Result<()> {
    Ok(())
}

/// `resonance.exe` → `resonance.exe.<suffix>`, in the same folder so that a rename is enough.
fn beside(executable: &Path, suffix: &str) -> PathBuf {
    let mut name = OsString::from(executable);
    name.push(".");
    name.push(suffix);
    name.into()
}

/// Puts a downloaded update in place of the running app.
pub fn install(downloaded: &Path, executable: &Path) -> Result<(), UpdateError> {
    // checked first: a missing update must not move the working app
    fs::metadata(downloaded).map_err(UpdateError::Install)?;
    #[cfg(target_os = "macos")]
    {
        install_app(downloaded, executable)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let target = running_file(executable);
        install_file(downloaded, &target)
    }
}

/// The path that starts the app again: the `.app` bundle on macOS so that it opens as an app and
/// not as a bare executable in a terminal, the running file elsewhere.
pub fn restart_path(executable: &Path) -> PathBuf {
    #[cfg(target_os = "macos")]
    {
        app_bundle(executable).unwrap_or_else(|_| executable.to_path_buf())
    }
    #[cfg(not(target_os = "macos"))]
    {
        running_file(executable)
    }
}

/// The file a restart would run: the AppImage when there is one, the executable otherwise.
#[cfg(not(target_os = "macos"))]
fn running_file(executable: &Path) -> PathBuf {
    std::env::var_os("APPIMAGE")
        .map(PathBuf::from)
        .unwrap_or_else(|| executable.to_path_buf())
}

/// Windows cannot overwrite a running program but can rename it, so the old one steps aside
/// until the next start. A Linux AppImage is replaced the same way.
fn install_file(downloaded: &Path, executable: &Path) -> Result<(), UpdateError> {
    let previous = beside(executable, "old");
    remove(&previous).map_err(UpdateError::Install)?;
    fs::rename(executable, &previous).map_err(UpdateError::Install)?;
    fs::rename(downloaded, executable)
        .and_then(|()| make_executable(executable))
        .map_err(|error| {
            if let Err(error) = fs::rename(&previous, executable) {
                log::error!("cannot put the previous version back: {error}");
            }
            UpdateError::Install(error)
        })
}

#[cfg(target_os = "macos")]
fn detach_wanted(started_from_shell: bool, has_arguments: bool, release: bool) -> bool {
    release && started_from_shell && !has_arguments
}

/// An update installed by a version that reopened the bare executable can start the app inside a
/// terminal window, and closing that window would close the player. Starts the app bundle on its
/// own and leaves the terminal behind; `true` means this process should exit.
#[cfg(target_os = "macos")]
pub fn leave_terminal() -> bool {
    use std::io::IsTerminal as _;

    let started_from_shell = std::io::stdin().is_terminal() || std::io::stdout().is_terminal();
    if !detach_wanted(
        started_from_shell,
        std::env::args_os().len() > 1,
        !cfg!(debug_assertions),
    ) {
        return false;
    }
    let Ok(executable) = std::env::current_exe() else {
        return false;
    };
    let Ok(bundle) = app_bundle(&executable) else {
        return false;
    };
    match std::process::Command::new("/usr/bin/open")
        .arg("-n")
        .arg(&bundle)
        .status()
    {
        Ok(status) if status.success() => true,
        Ok(status) => {
            log::warn!("cannot leave the terminal: open exited with {status}");
            false
        }
        Err(error) => {
            log::warn!("cannot leave the terminal: {error}");
            false
        }
    }
}

/// The `.app` bundle the running executable belongs to.
#[cfg(target_os = "macos")]
fn app_bundle(executable: &Path) -> Result<PathBuf, UpdateError> {
    executable
        .ancestors()
        .find(|path| path.extension().is_some_and(|extension| extension == "app"))
        .map(Path::to_path_buf)
        .ok_or_else(|| {
            UpdateError::Install(io::Error::new(
                io::ErrorKind::NotFound,
                "this build does not run from an app bundle",
            ))
        })
}

/// Unpacks the app out of the disk image the release ships, then swaps it in.
#[cfg(target_os = "macos")]
fn install_app(downloaded: &Path, executable: &Path) -> Result<(), UpdateError> {
    let bundle = app_bundle(executable)?;
    let staged = crate::storage::data_dir()
        .join("updates")
        .join("Resonance.app");
    unpack_image(downloaded, &staged)?;
    replace_bundle(&staged, &bundle)
}

/// Mounts the image read only, copies the app inside it into the data folder and unmounts it.
#[cfg(target_os = "macos")]
fn unpack_image(image: &Path, staged: &Path) -> Result<(), UpdateError> {
    use std::process::Command;

    let mount = std::env::temp_dir().join(format!("resonance-update-{}", std::process::id()));
    let _ = fs::remove_dir_all(&mount);
    fs::create_dir_all(&mount).map_err(UpdateError::Install)?;
    let attached = Command::new("hdiutil")
        .args(["attach", "-nobrowse", "-readonly", "-mountpoint"])
        .arg(&mount)
        .arg(image)
        .output();
    let attached = match attached {
        Ok(output) if output.status.success() => Ok(()),
        Ok(output) => Err(io::Error::other(format!(
            "hdiutil attach: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ))),
        Err(error) => Err(error),
    };
    let unpacked = attached.and_then(|()| {
        let app = fs::read_dir(&mount)?
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .find(|path| path.extension().is_some_and(|extension| extension == "app"))
            .ok_or_else(|| io::Error::other("the image holds no app bundle"))?;
        remove_all(staged)?;
        crate::storage::copy_dir(&app, staged)
    });
    let _ = Command::new("hdiutil")
        .args(["detach", "-quiet"])
        .arg(&mount)
        .status();
    let _ = fs::remove_dir_all(&mount);
    unpacked.map_err(UpdateError::Install)
}

/// Puts `new` where `current` is, keeping the old one until the copy of the new one lands.
#[cfg(target_os = "macos")]
fn replace_bundle(new: &Path, current: &Path) -> Result<(), UpdateError> {
    let previous = beside(current, "old");
    remove_all(&previous).map_err(UpdateError::Install)?;
    fs::rename(current, &previous).map_err(UpdateError::Install)?;
    match crate::storage::copy_dir(new, current) {
        // the old app stays until the next start, in case the new one does not come up
        Ok(()) => Ok(()),
        Err(error) => {
            let _ = remove_all(current);
            if let Err(error) = fs::rename(&previous, current) {
                log::error!("cannot put the previous app back: {error}");
            }
            Err(UpdateError::Install(error))
        }
    }
}

#[cfg(target_os = "macos")]
fn remove_all(path: &Path) -> io::Result<()> {
    match fs::remove_dir_all(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// Deletes a file; a missing one is fine.
pub fn remove(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// Deletes the version that the last update replaced.
pub fn remove_previous() {
    let Ok(executable) = std::env::current_exe() else {
        return;
    };
    #[cfg(target_os = "macos")]
    let removed = app_bundle(&executable).and_then(|bundle| {
        remove_all(&beside(&bundle, "old")).map_err(UpdateError::Install)
    });
    #[cfg(not(target_os = "macos"))]
    let removed = remove(&beside(&running_file(&executable), "old")).map_err(UpdateError::Install);
    if let Err(error) = removed {
        log::warn!("the previous version stays on the disk: {error}");
    }
}

#[cfg(test)]
mod tests;
