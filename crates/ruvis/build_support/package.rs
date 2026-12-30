use sha2::{Digest, Sha256};
use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

const FILE: &str = "icudtl.dat";
// The data layout is an SDK contract. Recheck the tables and all scripts
// before changing this pin. Do not accept other cached Skia builds.
const PIN: &str = "e1ed8f674bb8449731b79cae956042da59f9ecbd37c8d3f86586a22b4836e5b2";

fn input() -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let path = if let Some(path) = env::var_os("RUVIS_ICU_SOURCE") {
        let path = PathBuf::from(path).canonicalize()?;
        println!("cargo:rerun-if-changed={}", path.display());
        path
    } else {
        // Only the build host uses the SDK extractor. No runtime path calls
        // icu::init(), which would link the original data into each executable.
        let path = env::current_exe()?.with_file_name(FILE);
        skia_bindings::icu::init();
        path
    };
    if fs::metadata(&path)?.len() != 10_824_576 {
        return Err(format!("unexpected Skia data length: {}", path.display()).into());
    }
    let bytes = fs::read(&path)?;
    if format!("{:x}", Sha256::digest(&bytes)) != PIN {
        return Err(format!("wrong Skia ICU 78 source: {}", path.display()).into());
    }
    Ok(bytes)
}

fn publish(dir: &Path, data: &[u8], started: Option<std::time::SystemTime>) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let dest = dir.join(FILE);
    if dest.try_exists()? {
        let old = fs::read(&dest)?;
        if old == data {
            return Ok(());
        }
        // Never replace unrelated files in the Cargo output tree. The stamp
        // lives in build output only, not in the package shipped to users.
        let stamp = dir.join(".ruvis-icu.sha256");
        if fs::read_to_string(&stamp).unwrap_or_default() != format!("{:x}", Sha256::digest(&old)) {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!(
                    "unmanaged ICU data at {}. Use a separate target directory",
                    dest.display()
                ),
            ));
        }
    }
    let tmp = dir.join(format!(".icudtl-{}.tmp", std::process::id()));
    // Cargo also watches these data files so a missing or replaced sidecar
    // is repaired. A newly published output must not be newer than this
    // invocation's fingerprint, or the next unchanged build relinks the host.
    {
        let mut file = fs::File::create(&tmp)?;
        io::Write::write_all(&mut file, data)?;
        if let Some(time) = started {
            file.set_modified(time)?;
        }
    }
    if let Err(e) = fs::rename(&tmp, &dest) {
        let _ = fs::remove_file(&tmp);
        return Err(io::Error::new(e.kind(), format!("{}: {e}", dest.display())));
    }
    fs::write(
        dir.join(".ruvis-icu.sha256"),
        format!("{:x}", Sha256::digest(data)),
    )
}

pub fn prepare() -> Result<(), Box<dyn std::error::Error>> {
    for name in [
        "RUVIS_ICU_SOURCE",
        "RUVIS_ICU_PROFILE",
        "RUVIS_ICU_LANGUAGES",
    ] {
        println!("cargo:rerun-if-env-changed={name}");
    }
    println!("cargo:rerun-if-changed=build_support");
    let langs = env::var("RUVIS_ICU_LANGUAGES").ok();
    let tags: Vec<_> = langs
        .as_deref()
        .map(|v| v.split(',').map(str::trim).collect())
        .unwrap_or_default();
    let profile = env::var("RUVIS_ICU_PROFILE")
        .unwrap_or_else(|_| if langs.is_some() { "custom" } else { "zh-en" }.to_string());
    let source = input()?;
    let bytes = super::icu_filter::filter(&source, &profile, &tags)?;
    let hash: [u8; 32] = Sha256::digest(&bytes).into();
    let out = PathBuf::from(env::var_os("OUT_DIR").ok_or("missing OUT_DIR")?);
    // Support both Cargo build directory layouts. Unknown layouts retain
    // the normal filesystem timestamp and conservatively rerun if needed.
    let started = out.parent().and_then(|parent| {
        ["run/invoked.timestamp", "invoked.timestamp"]
            .iter()
            .find_map(|name| fs::metadata(parent.join(name)).ok()?.modified().ok())
    });
    publish(&out, &bytes, started)?;
    println!("cargo:rerun-if-changed={}", out.join(FILE).display());
    fs::write(out.join("icu.languages"), tags.join(","))?;
    fs::write(
        out.join("icu.rs"),
        format!(
            "pub const PROFILE: &str = {profile:?};\npub const LENGTH: u64 = {};\npub const HASH: [u8;32] = {hash:?};\n",
            bytes.len()
        ),
    )?;
    // Cargo uses both build/<package>-<hash>/out and build/<package>/<hash>/out.
    let build = out
        .ancestors()
        .find(|p| p.file_name() == Some("build".as_ref()))
        .ok_or("unrecognized Cargo build layout")?;
    let dir = build.parent().ok_or("missing profile directory")?;
    for target in [dir.to_owned(), dir.join("examples"), dir.join("deps")] {
        publish(&target, &bytes, started)?;
        println!("cargo:rerun-if-changed={}", target.join(FILE).display());
    }
    Ok(())
}
