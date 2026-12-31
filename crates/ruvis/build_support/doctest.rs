// Rustdoc runs each snippet in a temporary directory outside Cargo's profile.
{
    let dest = std::env::current_exe().unwrap().with_file_name("icudtl.dat");
    if !dest.exists() {
        let file = std::path::Path::new(env!("OUT_DIR")).join("icudtl.dat");
        let tmp = dest.with_extension(std::process::id().to_string());
        std::fs::copy(file, &tmp).unwrap();
        // Merged snippets run concurrently. Publish only if absent: replacing
        // another process's copy can race its read-only ICU handle on Windows.
        // Rustdoc owns both names of the winning file in this temporary dir.
        if std::fs::hard_link(&tmp, &dest).is_err() {
            assert!(dest.exists());
            std::fs::remove_file(tmp).unwrap();
        }
    }
}
