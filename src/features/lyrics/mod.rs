//! Port of `src/features/lyrics`.

mod canvas_view;
mod model;
mod notch_controls;
mod report_dialog;
mod scroll;
mod store;

pub use canvas_view::LyricsView;
pub use notch_controls::LyricsNotchControls;
pub use report_dialog::ReportLyricsDialog;
pub use store::{LyricsState, Phase};
