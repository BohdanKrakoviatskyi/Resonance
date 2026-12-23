//! The YouTube Music catalog (`packages/ytmusic/src/catalog`): search, tracks, artists, albums,
//! playlists, radio, home and charts. Dropping a returned future cancels its requests.

pub mod artist_score;
pub mod artist_title;
pub mod artists;
// the module name matches the upstream `catalog` it ports; renaming it would churn every path
#[allow(clippy::module_inception)]
pub mod catalog;
pub mod channel_uploads;
pub mod collections;
pub mod continuation;
pub mod duration;
pub mod junk;
pub mod phonetic;
pub mod rank_candidate;
pub mod ranking;
pub mod same_recording;
pub mod search;
pub mod shelves;
pub mod similarity;
pub mod source_profile;
pub mod title_score;
pub mod transport;
pub mod version_tags;

#[allow(unused_imports)]
pub use catalog::{artist, artist_image, radio, radio_with, track, tracks};
#[allow(unused_imports)]
pub use collections::{
    album, browse_tracks, browse_tracks_with, is_album_playlist_id, more_tracks, more_tracks_with,
    playlist, playlist_with,
};
#[allow(unused_imports)]
pub use continuation::extract_continuation_token;
#[allow(unused_imports)]
pub use same_recording::without_repeated_recordings;
#[allow(unused_imports)]
pub use search::{SearchFilter, search, search_raw};
#[allow(unused_imports)]
pub use shelves::{charts, home, suggestions};
pub use transport::Transport;

#[cfg(test)]
mod tests;
