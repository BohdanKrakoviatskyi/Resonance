// without this Windows opens a console beside the window
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod assets;
mod bridge;
mod features;
mod i18n;
mod innertube;
mod models;
mod platform;
mod player;
mod router;
mod runtime;
mod shell;
#[cfg(test)]
mod snapshot;
mod state;
mod storage;
mod theme;
mod ui;
mod util;
mod window_state;
#[cfg(test)]
mod walkthrough;

fn main() -> anyhow::Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn,liner=info"))
        .init();
    runtime::init()?;
    app::run()
}
