//! The recognition models: which there are, which are on disk, and downloading them.

use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

use tokio::io::AsyncWriteExt as _;

use crate::{
    innertube::{self, Error, Result},
    storage,
};

const BASE_URL: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/";
/// Anything smaller is a broken download.
const SMALLEST_BYTES: u64 = 10 << 20;

/// Quantized models: much smaller, nearly the same accuracy.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Model {
    Base,
    #[default]
    Small,
    Medium,
}

impl Model {
    pub const ALL: [Self; 3] = [Self::Base, Self::Small, Self::Medium];

    pub fn name(self) -> &'static str {
        match self {
            Self::Base => "Base",
            Self::Small => "Small",
            Self::Medium => "Medium",
        }
    }

    /// The approximate size of the download.
    pub fn megabytes(self) -> u32 {
        match self {
            Self::Base => 60,
            Self::Small => 190,
            Self::Medium => 539,
        }
    }

    fn file(self) -> &'static str {
        match self {
            Self::Base => "ggml-base-q5_1.bin",
            Self::Small => "ggml-small-q5_1.bin",
            Self::Medium => "ggml-medium-q5_0.bin",
        }
    }

    pub fn path(self) -> PathBuf {
        storage::data_dir().join("whisper-models").join(self.file())
    }

    pub fn is_installed(self) -> bool {
        self.path()
            .metadata()
            .is_ok_and(|file| file.len() > SMALLEST_BYTES)
    }

    pub fn delete(self) -> std::io::Result<()> {
        match std::fs::remove_file(self.path()) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }
}

/// Bytes of a running download.
#[derive(Debug, Default)]
pub struct Received {
    bytes: AtomicU64,
    total: AtomicU64,
}

impl Received {
    /// `None` until the size is known.
    pub fn percent(&self) -> Option<u64> {
        let total = self.total.load(Ordering::Relaxed);
        (self.bytes.load(Ordering::Relaxed) * 100).checked_div(total)
    }
}

/// Leaves no half of a model behind; after the move there is nothing to remove.
struct Part(PathBuf);

impl Drop for Part {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Downloads a model beside its place and moves it there once it is whole. Dropping the future
/// stops it. Runs inside [`crate::runtime::io`].
pub async fn download(model: Model, received: Arc<Received>) -> Result<()> {
    let disk =
        |error: std::io::Error| Error::Unplayable(format!("the model is not saved: {error}"));
    let target = model.path();
    let part = Part(target.with_extension("part"));
    if let Some(folder) = target.parent() {
        tokio::fs::create_dir_all(folder).await.map_err(disk)?;
    }
    let mut response = innertube::http()
        .get(format!("{BASE_URL}{}", model.file()))
        .send()
        .await?;
    if !response.status().is_success() {
        return Err(Error::http("huggingface.co", response.status().as_u16()));
    }
    let total = response.content_length().unwrap_or(0);
    received.total.store(total, Ordering::Relaxed);
    let mut file = tokio::fs::File::create(&part.0).await.map_err(disk)?;
    let mut bytes = 0;
    while let Some(chunk) = response.chunk().await? {
        file.write_all(&chunk).await.map_err(disk)?;
        bytes += chunk.len() as u64;
        received.bytes.store(bytes, Ordering::Relaxed);
    }
    file.flush().await.map_err(disk)?;
    drop(file);
    if bytes < SMALLEST_BYTES || (total > 0 && bytes != total) {
        return Err(Error::Network("the download is incomplete".into()));
    }
    tokio::fs::rename(&part.0, &target).await.map_err(disk)
}
