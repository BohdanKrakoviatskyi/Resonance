//! Port of `features/profile`: the profile window of the person at this computer, computed from
//! the local stores. Other people's profiles lived on the original app's server.

mod data;
mod editor;
mod grid;
mod header;
mod layout;
mod modal;
mod modules;
mod overview;
mod pickers;
mod stats;

pub use modal::ProfileModal;
