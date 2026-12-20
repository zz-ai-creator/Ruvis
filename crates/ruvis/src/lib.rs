#![no_std]
#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![doc = include_str!("api.md")]

#[cfg(feature = "texture")]
pub mod texture;

mod geometry;
pub use geometry::{Damage, Rect};

#[cfg(feature = "ui-svg")]
extern crate std;
/// Desktop event loop and software presentation.
#[cfg(feature = "desktop-svg")]
pub mod desktop;
/// Retained views, layout, input and drawing.
///
/// Start with [`Scene::new`](ui::Scene::new) on the UI thread. Use
/// [`Scene::append`](ui::Scene::append) to attach visuals with Taffy layout styles.
/// Keep each returned [`Handle`](ui::Handle) for updates. Removing a subtree
/// invalidates its handles.
///
/// 1. Register named controls with [`Scene::control`](ui::Scene::control).
/// 2. Call [`Scene::render`](ui::Scene::render) to resolve layout before hit testing.
/// 3. Forward [`Input`](ui::Input) to [`Scene::dispatch`](ui::Scene::dispatch).
/// 4. Batch [`Change`](ui::Change) values with [`Scene::apply`](ui::Scene::apply).
/// 5. Render again and inspect [`Stats`](ui::Stats) for damage. For software
///    rendering, borrow [`Scene::pixels`](ui::Scene::pixels) until the next update.
///
/// The UI dependency graph requires Rust 1.96 or later.
#[cfg(feature = "ui-svg")]
#[clippy::msrv = "1.96"]
pub mod ui;
