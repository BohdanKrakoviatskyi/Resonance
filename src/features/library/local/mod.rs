//! Port of `library/local/**`, and the track page shared with cached and downloaded songs.

mod drop_zone;
mod page;
mod search;
pub(crate) mod text;
pub(crate) mod track_page;

pub use drop_zone::LocalDropZone;
pub use page::LocalTracksPage;

#[cfg(test)]
mod snapshots;
