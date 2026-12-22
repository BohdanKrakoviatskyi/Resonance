//! InnerTube answers to [`crate::models`] (`packages/ytmusic/src/mappers`).

pub mod artist;
pub mod audio_variant;
pub mod card;
pub mod collection;
pub mod monthly_listeners;
pub mod plays;
pub mod queue;
pub mod search;
pub mod shelf;
pub mod text;
pub mod thumbnail;
pub mod track;

use regex::Regex;

/// Compiles a constant pattern; `None` only for a broken one, which the tests rule out.
pub(crate) fn pattern(source: &str) -> Option<Regex> {
    Regex::new(source).ok()
}

#[cfg(test)]
pub(crate) mod tests;
