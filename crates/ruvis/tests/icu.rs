//! Skia data packaging, corruption and relocation coverage.
#![cfg(all(windows, feature = "ui-core"))]
#[path = "../build_support/icu_filter.rs"]
mod icu_filter;

use ruvis::ui::{Error, Scene, TextDataError, canvas::Canvas2D, prepare_text_data};
use std::{env, fs, process::Command};

#[test]
fn check_process() {
    let Ok(case) = env::var("RUVIS_TEST_ICU_CHILD") else {
        return;
    };
    let expected = match case.as_str() {
        "missing" => Err(Error::TextData(TextDataError::Missing)),
        "wrong" => Err(Error::TextData(TextDataError::Mismatch)),
        "ok" => Ok(()),
        _ => unreachable!(),
    };
    assert_eq!(Scene::new(48, 48, 1.).map(drop), expected);
    assert_eq!(Canvas2D::new(10, 10).map(drop), expected);
    #[cfg(feature = "authoring")]
    assert_eq!(
        ruvis::ui::authoring::Document::new("Hello")
            .layout(0..1, 88.)
            .map(drop),
        expected
    );
    assert_eq!(prepare_text_data(), expected);
}

#[test]
fn validates_once_per_process_before_text_even_from_another_directory() {
    prepare_text_data().unwrap();
    let here = env::current_exe().unwrap();
    let id = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = env::temp_dir().join(format!("ruvis text 语言 {} {id}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let exe = dir.join("text-data.exe");
    let path = dir.join("icudtl.dat");
    fs::copy(&here, &exe).unwrap();
    let run = |case: &str| {
        let child = Command::new(&exe)
            .current_dir(here.parent().unwrap())
            .args(["--exact", "check_process", "--test-threads=1"])
            .env("RUVIS_TEST_ICU_CHILD", case)
            .output()
            .unwrap();
        assert!(
            child.status.success() && String::from_utf8_lossy(&child.stdout).contains("1 passed"),
            "{case}: {child:?}"
        );
    };
    run("missing");
    assert!(!path.exists());
    fs::write(&path, b"wrong version").unwrap();
    run("wrong");
    let mut bytes = fs::read(here.with_file_name("icudtl.dat")).unwrap();
    bytes[128] ^= 1;
    fs::write(&path, &bytes).unwrap();
    run("wrong");
    bytes[128] ^= 1;
    fs::write(&path, &bytes).unwrap();
    run("ok");
    fs::remove_file(path).unwrap();
    fs::remove_file(exe).unwrap();
    fs::remove_dir(dir).unwrap();
}

#[test]
fn cargo_only_refreshes_a_managed_test_artifact() {
    prepare_text_data().unwrap();
    let here = env::current_exe().unwrap();
    let id = "0102030405060708";
    let dir = env::temp_dir().join(format!("ruvis-cargo-icu-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let out = dir.join("build").join("sample").join(id).join("out");
    fs::create_dir_all(&out).unwrap();
    let exe = out.join(format!("app-{id}.exe"));
    let path = out.join("icudtl.dat");
    let stamp = out.join(".ruvis-icu.sha256");
    fs::copy(&here, &exe).unwrap();
    fs::copy(here.with_file_name("icudtl.dat"), dir.join("icudtl.dat")).unwrap();
    let run = |case: &str, cargo: bool| {
        let mut command = Command::new(&exe);
        if cargo {
            command.env("CARGO_MANIFEST_DIR", &dir);
        } else {
            command.env_remove("CARGO_MANIFEST_DIR");
        }
        let child = command
            .args(["--exact", "check_process", "--test-threads=1"])
            .env("RUVIS_TEST_ICU_CHILD", case)
            .output()
            .unwrap();
        assert!(
            child.status.success() && String::from_utf8_lossy(&child.stdout).contains("1 passed"),
            "{case}: {child:?}"
        );
    };
    run("missing", false);
    assert!(!path.exists());
    fs::write(&path, b"abc").unwrap();
    run("wrong", true);
    assert_eq!(fs::read(&path).unwrap(), b"abc");
    fs::write(&stamp, "invalid").unwrap();
    run("wrong", true);
    assert_eq!(fs::read(&path).unwrap(), b"abc");
    fs::write(
        &stamp,
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
    )
    .unwrap();
    run("ok", true);
    run("ok", false);
    fs::remove_dir_all(dir).unwrap();
}
