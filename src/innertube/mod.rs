//! YouTube InnerTube: the only backend of the app. Port of `packages/ytmusic` and `src/shared/youtube`.
//!
//! Everything here is async on `reqwest` and must run inside [`crate::runtime::io`].

pub mod account;
pub mod audio;
pub mod auth;
pub mod catalog;
mod client;
pub mod clients;
pub mod cookies;
mod error;
pub mod json;
pub mod lyrics;
pub mod mappers;
mod player_js;
pub mod playlist;
pub mod profiles;
pub mod visitor_data;
pub mod web_session;

#[allow(unused_imports)]
pub use client::{RequestOptions, http, post, post_as, send_v4};
pub use error::{Error, Result};
