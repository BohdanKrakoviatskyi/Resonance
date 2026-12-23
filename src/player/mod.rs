//! Playback: port of `src/features/player/{store,engine}`.
#![allow(unused_imports)]

pub mod audio;
pub mod analysis;
mod commands;
pub mod equalizer;
mod hooks;
pub mod overrides;
// the module name matches the feature it ports; renaming it would churn every `player::player` path
#[allow(clippy::module_inception)]
mod player;
mod queue;
pub mod radio;
mod session;
mod settings;
pub mod shuffle;
mod state;
mod stats;
mod stream;
pub mod volume;

#[cfg(test)]
mod playback_tests;

pub use audio::output::OutputDevice;
pub use hooks::{set_cache_resolver, set_cache_writer, set_hidden_filter, set_local_resolver};
pub use player::{Player, PlayerEvent};
pub use queue::Failure;
pub use state::{
    AudioQuality, DoubleClick, MiniPlayerStyle, PlayerState, PlayerStatus, Repeat,
    SYSTEM_DEFAULT_DEVICE_ID,
};
pub use stats::NerdStats;
pub use stream::StreamSource;
