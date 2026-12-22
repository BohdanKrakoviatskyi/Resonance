//! Port of `src/features/lyrics`.

mod canvas_view;
mod model;
mod notch_controls;
mod recognition;
mod recognition_panel;
mod report_dialog;
mod scroll;
mod search_dialog;
mod store;

pub use canvas_view::LyricsView;
pub use notch_controls::LyricsNotchControls;
pub use recognition::{AUTO_LANGUAGE, LANGUAGES, Prefs, Recognition};
pub use recognition_panel::{batch_button, progress_bar};
pub use report_dialog::ReportLyricsDialog;
pub use search_dialog::LyricsSearchDialog;
pub use store::{LyricsState, Phase};
