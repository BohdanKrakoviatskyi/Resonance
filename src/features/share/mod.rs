//! Port of `features/share`: the share dialog. Shares from friends arrived from Liner's server,
//! so `ShareToastBridge` has only the toast after copying left (see `modal::copy_link`).

mod modal;

pub use modal::ShareModal;
