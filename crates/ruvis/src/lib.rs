#![no_std]
#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![doc = include_str!(concat!("../", env!("CARGO_PKG_README")))]

#[cfg(feature = "texture")]
pub mod texture;

mod geometry;
pub use geometry::{Damage, Rect};

#[cfg(feature = "ui")]
extern crate std;
/// Desktop event loop and software presentation.
#[cfg(feature = "desktop")]
pub mod desktop;
/// Retained native views, layout and software drawing.
#[cfg(feature = "ui")]
pub mod ui;
