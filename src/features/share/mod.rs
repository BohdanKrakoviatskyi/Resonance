//! Port of `features/share`: the share dialog. Shares from friends arrived from the original app's server,
//! so `ShareToastBridge` has only the toast after copying left (see `modal::copy_link`).

mod modal;

pub use modal::ShareModal;
