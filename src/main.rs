// without this Windows opens a console beside the window
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod assets;
mod bridge;
mod features;
mod i18n;
mod innertube;
mod lyrics;
mod models;
mod platform;
mod player;
mod playlist_import;
mod router;
mod runtime;
mod shell;
mod sign_in_window;
#[cfg(test)]
mod snapshot;
mod soundcloud;
mod sources;
mod state;
mod storage;
mod theme;
mod transcribe;
mod ui;
mod updates;
mod util;
#[cfg(test)]
mod walkthrough;
mod window_state;

fn main() -> anyhow::Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn,resonance=info"))
        .init();
    // an update installed by an older version can start the app inside a terminal window
    #[cfg(target_os = "macos")]
    if updates::leave_terminal() {
        return Ok(());
    }
    sign_in_window::run_if_asked();
    runtime::init()?;
    updates::remove_previous();
    app::run()
}
