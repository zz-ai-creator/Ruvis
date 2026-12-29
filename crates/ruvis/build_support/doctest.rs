// Rustdoc runs each snippet in a temporary directory outside Cargo's profile.
{
    let dest = std::env::current_exe().unwrap().with_file_name("icudtl.dat");
    if !dest.exists() {
        let file = std::path::Path::new(env!("OUT_DIR")).join("icudtl.dat");
        let tmp = dest.with_extension(std::process::id().to_string());
        std::fs::copy(file, &tmp).unwrap();
        if std::fs::rename(&tmp, &dest).is_err() {
            assert!(dest.exists());
            std::fs::remove_file(tmp).unwrap();
        }
    }
}
