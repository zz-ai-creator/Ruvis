use std::{fs, path::Path};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    // The local component library declares its views but has no Cargo links exporter.
    let lib = root.join("../../../Rufluent");
    let manifest = lib.join("Cargo.toml");
    println!("cargo:rerun-if-changed={}", manifest.display());
    if std::env::var_os("DEP_RUFLUENT_RUVUE_ROOT").is_none() {
        let data = fs::read_to_string(manifest)?.parse::<toml::Table>()?;
        let version = data["workspace"]["package"]["version"]
            .as_str()
            .ok_or("missing version")?;
        // SAFETY: single-threaded build script before compilation.
        unsafe {
            std::env::set_var("DEP_RUFLUENT_RUVUE_ROOT", lib.join("crates/rufluent"));
            std::env::set_var("DEP_RUFLUENT_RUVUE_VERSION", version);
        }
    }
    ruvue_build::compile_rust()?;
    // Local Ruvis preserves zero-depth 3D translations. Older Ruvue emitters
    // need the corresponding identity when padding a transform list.
    let host = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("app.rs");
    let generated = fs::read_to_string(&host)?;
    let arm = "T::Translate(_) => T::Translate([css_length([0.; 2]); 2]),";
    if !generated.contains("T::Translate3d(") && generated.contains(arm) {
        fs::write(
            &host,
            generated.replacen(
                arm,
                &format!("{arm}\nT::Translate3d(_) => T::Translate3d([css_length([0.; 2]); 2]),"),
                1,
            ),
        )?;
    }
    // Both emitters create one mutable scene before installing the frame hooks.
    let code = fs::read_to_string(&host)?;
    let initializers = [
        "let mut scene = scene_for_template(size);",
        "let mut scene = Scene::new(size.0, size.1, 1.).unwrap();",
    ];
    let mut matches = initializers
        .into_iter()
        .flat_map(|init| code.matches(init));
    let init = matches.next().expect("missing scene initializer in generated host");
    assert!(matches.next().is_none(), "ambiguous scene initializer in generated host");
    let code=code.replacen(init,&format!(r#"{init} #[cfg(feature="full")] scene.set_skia_renderer(true); if std::env::var_os("LAB_COUNT").is_some() || std::env::var_os("LAB_OWNED").is_some() {{scene.set_direct_present(false);}} if std::env::var_os("LAB_UNCACHED").is_some() {{scene.set_render_cache_budget(0);}}"#),1);
    let key = "move |s: &Scene, stats: &ui::Stats, w: &desktop::Wake| {";
    assert!(code.contains(key));
    fs::write(host,code.replace(key,"move |s: &Scene, stats: &ui::Stats, w: &desktop::Wake| { let screen=s;let _stats=stats; include!(concat!(env!(\"CARGO_MANIFEST_DIR\"),\"/src/probe.inc\"));"))?;
    println!("cargo:rerun-if-changed=src/probe.inc");
    Ok(())
}
