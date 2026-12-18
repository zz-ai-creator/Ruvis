//! Platform dispatch for the shared GPU instance stream.
#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
mod native;
#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
pub use native::*;
#[cfg(target_arch = "wasm32")]
mod web;
#[cfg(target_arch = "wasm32")]
pub use web::*;
