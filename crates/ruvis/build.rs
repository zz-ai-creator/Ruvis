// Skia 157 uses an external ICU common-data file on Windows. Other targets
// keep the platform's SkUnicode implementation. Geometry never needs data.
#[cfg(all(feature = "ui-core", windows))]
#[path = "build_support/icu_filter.rs"]
mod icu_filter;
#[cfg(all(feature = "ui-core", windows))]
#[path = "build_support/package.rs"]
mod package;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    #[cfg(all(feature = "ui-core", windows))]
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some()
        && let Err(error) = package::prepare()
    {
        panic!("cannot prepare Ruvis ICU data: {error}");
    }
}
