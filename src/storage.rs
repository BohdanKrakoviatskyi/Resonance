//! Key/value json files in the app data directory: the port of `localStorage` plus `debouncedStorage`.

use std::{
    collections::HashMap,
    fs,
    io::Write as _,
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
    time::Duration,
};

use parking_lot::Mutex;
use serde::{Serialize, de::DeserializeOwned};

const SAVE_DEBOUNCE: Duration = Duration::from_millis(300);
const KEY_PREFIX: &str = "resonance_";
const LEGACY_KEY_PREFIX: &str = "liner_";
const LEGACY_DATA_DIR: &str = "liner-gpui";

struct Storage {
    dir: PathBuf,
    pending: Mutex<HashMap<String, String>>,
}

static STORAGE: OnceLock<Arc<Storage>> = OnceLock::new();

fn storage() -> &'static Arc<Storage> {
    STORAGE.get_or_init(|| {
        let dir = data_dir().join("storage");
        if let Err(error) = fs::create_dir_all(&dir) {
            log::error!("storage directory: {error}");
        }
        Arc::new(Storage {
            dir,
            pending: Mutex::default(),
        })
    })
}

/// `~/Library/Application Support/resonance-gpui` on macOS. `RESONANCE_DATA_DIR` overrides it.
pub fn data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("RESONANCE_DATA_DIR") {
        return PathBuf::from(dir);
    }
    // tests must not touch the listener's own library
    if cfg!(test) {
        return std::env::temp_dir().join(format!("resonance-gpui-test-{}", std::process::id()));
    }
    let base = dirs::data_dir().unwrap_or_else(std::env::temp_dir);
    let current = base.join("resonance-gpui");
    let legacy = base.join(LEGACY_DATA_DIR);
    if legacy.is_dir() && !current.exists()
        && let Err(error) = migrate_legacy_data_dir(&legacy, &current)
    {
        log::warn!("cannot migrate the previous data directory: {error}");
        return legacy;
    }
    current
}

pub(crate) fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

fn migrate_legacy_data_dir(legacy: &Path, current: &Path) -> std::io::Result<()> {
    if current.exists() || !legacy.is_dir() {
        return Ok(());
    }
    if fs::rename(legacy, current).is_ok() {
        return Ok(());
    }
    if current.exists() {
        return Ok(());
    }
    match copy_dir(legacy, current) {
        Ok(()) => {
            if let Err(error) = fs::remove_dir_all(legacy) {
                log::warn!("the previous data directory stays on disk: {error}");
            }
            Ok(())
        }
        Err(error) => {
            let _ = fs::remove_dir_all(current);
            Err(error)
        }
    }
}

fn legacy_key(key: &str) -> Option<String> {
    key.strip_prefix(KEY_PREFIX)
        .map(|rest| format!("{LEGACY_KEY_PREFIX}{rest}"))
}

fn app_data_root_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    if let Some(appdata) = std::env::var_os("APPDATA") {
        return PathBuf::from(appdata).join("Resonance");
    }
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home).join(".resonance");
    }
    std::env::temp_dir().join("Resonance")
}

fn user_app_support_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("BSC_DATA_DIR") {
        return PathBuf::from(dir);
    }
    #[cfg(target_os = "windows")]
    if let Some(appdata) = std::env::var_os("APPDATA") {
        return PathBuf::from(appdata).join("Resonance");
    }
    #[cfg(target_os = "macos")]
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home)
            .join("Library")
            .join("Application Support")
            .join("Resonance");
    }
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
        return PathBuf::from(xdg).join("Resonance");
    }
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home).join(".config").join("Resonance");
    }
    app_data_root_dir()
}

fn legacy_auth_paths() -> Vec<PathBuf> {
    let mut paths = vec![
        user_app_support_dir().join("ytmusic-auth.json"),
        app_data_root_dir().join("ytmusic-auth.json"),
    ];
    if let Some(home) = std::env::var_os("HOME") {
        let home = PathBuf::from(home);
        paths.push(home.join("Library/Application Support/Resonance/ytmusic-auth.json"));
        paths.push(home.join(".config/Resonance/ytmusic-auth.json"));
    }
    paths
}

/// The current session file followed by the paths the Tauri app wrote it to.
pub fn auth_paths(current: PathBuf) -> Vec<PathBuf> {
    let mut paths = vec![current];
    // tests must not read the listener's own Tauri session
    if !cfg!(test) {
        paths.extend(legacy_auth_paths());
    }
    paths
}

fn file(dir: &Path, key: &str) -> PathBuf {
    let name: String = key
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    dir.join(format!("{name}.json"))
}

/// Renames a file that cannot be decoded, so a later save does not overwrite it.
pub(crate) fn quarantine(path: &Path) {
    let bad = path.with_extension("bad");
    match fs::rename(path, &bad) {
        Ok(()) => log::warn!("{} is unreadable; kept as {}", path.display(), bad.display()),
        Err(error) => log::warn!("cannot set aside {}: {error}", path.display()),
    }
}

/// The stored value, or `None` when missing or unreadable.
pub fn load<T: DeserializeOwned>(key: &str) -> Option<T> {
    let storage = storage();
    let pending = storage.pending.lock().get(key).cloned();
    let (raw, source) = match pending {
        Some(raw) => (raw, None),
        None => {
            let current = file(&storage.dir, key);
            match fs::read_to_string(&current) {
                Ok(raw) => (raw, Some(current)),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    let legacy = file(&storage.dir, &legacy_key(key)?);
                    let raw = fs::read_to_string(&legacy).ok()?;
                    (raw, Some(legacy))
                }
                Err(_) => return None,
            }
        }
    };
    match serde_json::from_str(&raw) {
        Ok(value) => Some(value),
        Err(error) => {
            log::warn!("stored {key} is unreadable: {error}");
            if let Some(path) = source {
                quarantine(&path);
            }
            None
        }
    }
}

/// Saves after a short pause, so a burst of changes writes once.
pub fn save<T: Serialize>(key: &str, value: &T) {
    let raw = match serde_json::to_string(value) {
        Ok(raw) => raw,
        Err(error) => return log::error!("cannot save {key}: {error}"),
    };
    let storage = storage().clone();
    let first = storage.pending.lock().insert(key.to_owned(), raw).is_none();
    if first {
        let key = key.to_owned();
        crate::runtime::detach(async move {
            tokio::time::sleep(SAVE_DEBOUNCE).await;
            write(&storage, &key);
        });
    }
}

/// The value of a private file, `None` when missing or unreadable.
pub fn read_private<T: DeserializeOwned>(path: &Path) -> Option<T> {
    let raw = fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw)
        .inspect_err(|error| log::warn!("{} is unreadable: {error}", path.display()))
        .ok()
}

/// Writes a session through a temporary file that only its owner can read (0600 on unix).
pub fn write_private<T: Serialize>(path: &Path, value: &T) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let temporary = path.with_extension("tmp");
    remove_private(&temporary)?;
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let raw = serde_json::to_vec(value)?;
    options.open(&temporary)?.write_all(&raw)?;
    fs::rename(&temporary, path)
}

/// Deletes a private file; a missing one is fine.
pub fn remove_private(path: &Path) -> std::io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

fn remove_file(dir: &Path, key: &str) {
    if let Err(error) = fs::remove_file(file(dir, key))
        && error.kind() != std::io::ErrorKind::NotFound
    {
        log::warn!("cannot remove {key}: {error}");
    }
}

pub fn remove(key: &str) {
    let storage = storage();
    storage.pending.lock().remove(key);
    remove_file(&storage.dir, key);
    if let Some(legacy) = legacy_key(key) {
        storage.pending.lock().remove(&legacy);
        remove_file(&storage.dir, &legacy);
    }
}

/// Writes everything still waiting. Call on quit.
pub fn flush() {
    let storage = storage();
    let keys: Vec<_> = storage.pending.lock().keys().cloned().collect();
    for key in keys {
        write(storage, &key);
    }
}

fn write(storage: &Storage, key: &str) {
    let raw = match storage.pending.lock().remove(key) {
        Some(raw) => raw,
        None => return,
    };
    let path = file(&storage.dir, key);
    let temporary = path.with_extension("tmp");
    if let Err(error) = fs::write(&temporary, &raw).and_then(|()| fs::rename(&temporary, &path)) {
        log::error!("cannot write {key}: {error}");
        storage.pending.lock().entry(key.to_owned()).or_insert(raw);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auth_paths_start_with_the_current_session() {
        let current = PathBuf::from("/current/ytmusic-auth.json");
        assert_eq!(auth_paths(current.clone()), vec![current]);
    }

    #[test]
    fn reads_legacy_keys_and_removes_both() {
        let key = "resonance_test_legacy_fallback";
        let legacy = "liner_test_legacy_fallback";
        let storage = storage();
        fs::create_dir_all(&storage.dir).unwrap();
        let _ = fs::remove_file(file(&storage.dir, key));
        let _ = fs::remove_file(file(&storage.dir, legacy));
        fs::write(file(&storage.dir, legacy), "\"old\"").unwrap();
        assert_eq!(load::<String>(key).as_deref(), Some("old"));
        save(key, &"new".to_string());
        write(storage, key);
        assert_eq!(load::<String>(key).as_deref(), Some("new"));
        remove(key);
        assert!(!file(&storage.dir, key).exists());
        assert!(!file(&storage.dir, legacy).exists());
    }

    #[test]
    fn a_corrupt_file_is_set_aside() {
        let key = "resonance_test_corrupt_file";
        let storage = storage();
        fs::create_dir_all(&storage.dir).unwrap();
        let path = file(&storage.dir, key);
        fs::write(&path, "{not json").unwrap();
        assert!(load::<String>(key).is_none());
        assert!(!path.exists());
        let bad = path.with_extension("bad");
        assert_eq!(fs::read_to_string(&bad).unwrap(), "{not json");
        fs::remove_file(bad).unwrap();
    }

    #[test]
    fn moves_a_legacy_data_directory_once() {
        let root = std::env::temp_dir().join(format!(
            "resonance-storage-test-{}",
            std::process::id()
        ));
        let legacy = root.join("liner-gpui");
        let current = root.join("resonance-gpui");
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(legacy.join("storage")).unwrap();
        fs::write(
            legacy.join("storage").join("resonance_locale.json"),
            "\"uk\"",
        )
        .unwrap();
        migrate_legacy_data_dir(&legacy, &current).unwrap();
        assert!(!legacy.exists());
        assert_eq!(
            fs::read_to_string(current.join("storage").join("resonance_locale.json")).unwrap(),
            "\"uk\""
        );
        migrate_legacy_data_dir(&legacy, &current).unwrap();
        assert_eq!(
            fs::read_to_string(current.join("storage").join("resonance_locale.json")).unwrap(),
            "\"uk\""
        );
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn copies_a_directory_tree_for_the_cross_device_fallback() {
        let root = std::env::temp_dir().join(format!(
            "resonance-storage-copy-test-{}",
            std::process::id()
        ));
        let from = root.join("from");
        let to = root.join("to");
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(from.join("nested")).unwrap();
        fs::write(from.join("nested").join("value.json"), "\"old\"").unwrap();
        copy_dir(&from, &to).unwrap();
        assert_eq!(
            fs::read_to_string(to.join("nested").join("value.json")).unwrap(),
            "\"old\""
        );
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn legacy_auth_paths_match_the_tauri_app_locations() {
        let paths = legacy_auth_paths();
        if let Some(home) = std::env::var_os("HOME") {
            let home = PathBuf::from(home);
            assert!(paths.contains(
                &home.join("Library/Application Support/Resonance/ytmusic-auth.json")
            ));
            assert!(paths.contains(&home.join(".resonance/ytmusic-auth.json")));
            assert!(paths.contains(&home.join(".config/Resonance/ytmusic-auth.json")));
        }
    }
}
