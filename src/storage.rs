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

/// The copy with the Tuner look keeps its own data, apart from the original player.
/// `~/Library/Application Support/liner-tuner` on macOS. `LINER_DATA_DIR` overrides it.
pub fn data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("LINER_DATA_DIR") {
        return PathBuf::from(dir);
    }
    // tests must not touch the listener's own library
    if cfg!(test) {
        return std::env::temp_dir().join(format!("liner-gpui-test-{}", std::process::id()));
    }
    dirs::data_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("liner-tuner")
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

/// The stored value, or `None` when missing or unreadable.
pub fn load<T: DeserializeOwned>(key: &str) -> Option<T> {
    let storage = storage();
    let pending = storage.pending.lock().get(key).cloned();
    let raw = pending.or_else(|| fs::read_to_string(file(&storage.dir, key)).ok())?;
    serde_json::from_str(&raw)
        .inspect_err(|error| log::warn!("stored {key} is unreadable: {error}"))
        .ok()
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

pub fn remove(key: &str) {
    let storage = storage();
    storage.pending.lock().remove(key);
    if let Err(error) = fs::remove_file(file(&storage.dir, key))
        && error.kind() != std::io::ErrorKind::NotFound
    {
        log::warn!("cannot remove {key}: {error}");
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
    let mut pending = storage.pending.lock();
    let Some(raw) = pending.remove(key) else {
        return;
    };
    let path = file(&storage.dir, key);
    let temporary = path.with_extension("tmp");
    if let Err(error) = fs::write(&temporary, raw).and_then(|()| fs::rename(&temporary, &path)) {
        log::error!("cannot write {key}: {error}");
    }
}
