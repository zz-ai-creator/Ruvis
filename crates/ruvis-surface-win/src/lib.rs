//! Native surface driver and portable desktop shell messages.
#[cfg(windows)]
mod platform;
#[cfg(windows)]
pub use platform::*;

#[cfg(feature = "native")]
pub mod messages {
    use std::sync::Arc;
    /// Command ID, literal label and enabled state. ID zero is a separator.
    pub type Items = Arc<[(u32, String, bool)]>;
    /// Commands are scoped to one native owner.
    pub enum Command {
        /// Track a context menu at the pointer.
        Popup(Items),
        /// Install a 32 by 32 RGBA icon.
        Install(u32, Vec<u8>),
        /// Change the hover text.
        Tip(u32, String),
        /// Replace or clear the right-click menu.
        Context(u32, Option<Items>),
        /// Withdraw a particular icon.
        Remove(u32),
    }
    /// Native outcomes, delivered asynchronously.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Event {
        /// Optional tray ID and optional selection (None for cancellation).
        Closed(Option<u32>, Option<u32>),
        /// Menu could not be opened.
        PopupFailed(Option<u32>),
        /// Installed or restored by Explorer.
        Installed(u32),
        /// Left button released.
        Click(u32),
        /// Shell rejected a request.
        Failed(u32),
        /// Icon was retired.
        Removed(u32),
    }
}
