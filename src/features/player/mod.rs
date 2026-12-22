pub mod controls;
pub mod crossfade_cover;
pub mod drag;
pub mod equalizer_picker;
mod fullscreen;
mod mini_player;
pub mod popup;
pub mod song_card;
pub mod song_menu;
pub mod speed_picker;
mod stats_modal;
pub mod timeline;
pub mod volume_picker;

pub use fullscreen::FullscreenPlayer;
pub use mini_player::MiniPlayer;
#[allow(unused_imports)]
pub use song_card::{PlaylistRef, SongCard};
#[allow(unused_imports)]
pub use song_menu::song_menu_items;
pub use stats_modal::StatsModal;
