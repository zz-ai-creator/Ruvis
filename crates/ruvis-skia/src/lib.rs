//! Platform contexts, presentation and transfers for Skia Ganesh.
#[cfg(all(
    feature = "native",
    any(windows, target_os = "macos", target_os = "linux")
))]
mod native;
#[cfg(all(
    feature = "native",
    any(windows, target_os = "macos", target_os = "linux")
))]
pub use native::*;
