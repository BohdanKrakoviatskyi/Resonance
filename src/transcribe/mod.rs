//! Lyrics recognized from the song itself with whisper.cpp, for tracks no source has a text of.
//! Port of `transcribe.rs` of the Tauri app.

mod lines;
pub mod models;
mod worker;

pub use worker::{Job, run, unload};

/// How much of the processor recognition may take.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Load {
    #[default]
    Low,
    Medium,
    High,
}

impl Load {
    /// Leaves a wide margin, so that playback and the window never starve.
    pub fn threads(self, cores: usize) -> usize {
        let cores = cores.max(1);
        match self {
            Self::Low => cores.min(2),
            Self::Medium => (cores / 4).max(2),
            Self::High => (cores / 2).max(2),
        }
    }
}

pub fn cores() -> usize {
    std::thread::available_parallelism().map_or(4, usize::from)
}
