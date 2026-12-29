//! Windows SkParagraph needs its data before constructing the first builder.
use super::Error;

/// Reason the Windows ICU data could not be loaded.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TextDataError {
    /// Place the matching icudtl.dat beside the executable.
    Missing,
    /// The application directory or data file could not be read.
    Unreadable,
    /// The data does not match the ICU version and language selection of this build.
    Mismatch,
}

#[cfg(windows)]
mod platform {
    use super::TextDataError;
    use sha2::{Digest, Sha256};
    use std::{
        env as environment,
        fs::{self, File, OpenOptions},
        io::{self, Read, Write},
        os::windows::fs::OpenOptionsExt,
        path::Path,
        string::String,
        sync::OnceLock,
    };

    include!(concat!(env!("OUT_DIR"), "/icu.rs"));

    const FILE: &str = "icudtl.dat";
    static DATA: OnceLock<Result<File, TextDataError>> = OnceLock::new();

    fn check(path: &Path) -> Result<File, TextDataError> {
        // Pin the validated file against writes and replacement for the
        // process lifetime. Skia opens the same sibling for its own mapping.
        let mut file = OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(path)
            .map_err(|e| {
                if e.kind() == io::ErrorKind::NotFound {
                    TextDataError::Missing
                } else {
                    TextDataError::Unreadable
                }
            })?;
        if file
            .metadata()
            .map_err(|_| TextDataError::Unreadable)?
            .len()
            != LENGTH
        {
            return Err(TextDataError::Mismatch);
        }
        if digest(&mut file)? != HASH {
            return Err(TextDataError::Mismatch);
        }
        Ok(file)
    }

    fn digest(file: &mut File) -> Result<[u8; 32], TextDataError> {
        let mut hash = Sha256::new();
        let mut buf = [0u8; 16384];
        loop {
            let n = file.read(&mut buf).map_err(|_| TextDataError::Unreadable)?;
            if n == 0 {
                break;
            }
            hash.update(&buf[..n]);
        }
        Ok(hash.finalize().into())
    }

    // Cargo also runs test artifacts directly from build/<crate>/<hash>/out,
    // an executable directory created after build scripts finish. Mirror the
    // profile data only for Cargo's private output, never installed programs.
    fn cargo_artifact(exe: &Path) -> Option<&Path> {
        environment::var_os("CARGO_MANIFEST_DIR")?;
        let out = exe.parent()?;
        let id = out.parent()?.file_name()?.to_str()?;
        let build = out.ancestors().nth(3)?;
        if out.file_name()? != "out"
            || build.file_name()? != "build"
            || id.len() != 16
            || !id.bytes().all(|c| c.is_ascii_hexdigit())
            || exe.file_stem()?.to_str()?.rsplit_once('-')?.1 != id
        {
            return None;
        }
        build.parent()
    }

    fn stamp(hash: &[u8; 32]) -> String {
        use std::fmt::Write;
        let mut text = String::with_capacity(64);
        for byte in hash {
            write!(text, "{byte:02x}").unwrap();
        }
        text
    }

    fn load() -> Result<File, TextDataError> {
        let exe = environment::current_exe().map_err(|_| TextDataError::Unreadable)?;
        let path = exe.with_file_name(FILE);
        let error = match check(&path) {
            Err(e @ (TextDataError::Missing | TextDataError::Mismatch)) => e,
            result => return result,
        };
        let Some(profile) = cargo_artifact(&exe) else {
            return Err(error);
        };
        let data = profile.join(FILE);
        let _source = check(&data)?;
        let marker = exe.with_file_name(".ruvis-icu.sha256");
        let unreadable = |_| TextDataError::Unreadable;
        if error == TextDataError::Mismatch {
            // A profile switch replaces the source, leaving its old link behind.
            // Only retire our own unchanged link. The stamp never authorizes
            // loading data: both source and final path must match this binary.
            let old = fs::read_to_string(&marker).map_err(|_| error)?;
            let mut file = File::open(&path).map_err(unreadable)?;
            if old != stamp(&digest(&mut file)?) {
                return Err(error);
            }
            drop(file);
            fs::remove_file(&path).map_err(unreadable)?;
            fs::remove_file(&marker).map_err(unreadable)?;
        }
        match fs::hard_link(&data, &path) {
            Ok(()) => match File::create_new(&marker) {
                Ok(mut file) => file
                    .write_all(stamp(&HASH).as_bytes())
                    .map_err(unreadable)?,
                // A deleted data file can leave the old stamp behind. Never
                // truncate an existing file, even inside Cargo's build tree.
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(_) => return Err(TextDataError::Unreadable),
            },
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(_) => return Err(TextDataError::Unreadable),
        }
        check(&path)
    }

    pub(super) fn prepare() -> Result<(), TextDataError> {
        DATA.get_or_init(load).as_ref().map(|_| ()).map_err(|&e| e)
    }
}

/// Check the external Windows text data once before any Skia paragraph is built.
/// Called automatically by Scene, Canvas2D and document layout. Restart after
/// repairing a missing or mismatched file. Other platforms use the SDK default.
pub fn prepare_text_data() -> Result<(), Error> {
    #[cfg(windows)]
    platform::prepare().map_err(Error::TextData)?;
    Ok(())
}

/// Configured ICU language profile, or "platform" for a platform-managed SDK.
pub const fn text_data_profile() -> &'static str {
    #[cfg(windows)]
    {
        platform::PROFILE
    }
    #[cfg(not(windows))]
    {
        "platform"
    }
}
