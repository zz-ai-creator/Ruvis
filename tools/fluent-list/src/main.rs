#![windows_subsystem = "windows"]
#[path = "../../fluent-lab/layers.rs"]
mod layers;
include!(concat!(env!("OUT_DIR"), "/app.rs"));
fn main() {
    run();
}
static SEQ: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
