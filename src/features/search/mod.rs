//! `features/search`: the panel that grows out of the sidebar's search button.
mod history;
mod model;
mod open;
mod panel;
mod results;
#[cfg(test)]
mod tests;

pub use panel::SearchPanel;
