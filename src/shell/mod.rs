//! The window's frame: sidebar, header, pages, player and every layer above them.
mod backdrop;
mod drag;
mod frame;
mod header;
mod layers;
mod outlet;
mod right_drawer;
mod sidebar;
#[cfg(test)]
mod tests;
mod toasts;
mod window_controls;

#[allow(unused_imports)]
pub use backdrop::PageBackdropLayer;
pub use frame::AppFrame;
#[allow(unused_imports)]
pub use right_drawer::RightDrawer;
