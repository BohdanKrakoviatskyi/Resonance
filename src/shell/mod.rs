//! The window's frame: the sleeve of the playing song, header, pages, the rail of playlists and
//! every layer above them.
mod drag;
mod frame;
mod header;
mod layers;
mod outlet;
mod rail;
mod right_drawer;
#[cfg(test)]
mod tests;
mod toasts;
mod window_controls;

pub use frame::AppFrame;
#[allow(unused_imports)]
pub use right_drawer::RightDrawer;
