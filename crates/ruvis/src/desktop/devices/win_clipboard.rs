//! Native clipboard formats. Only hold the Windows clipboard while transferring bytes.
use crate::ui::{Clipboard, Transfer};
use clipboard_win::{self as win, formats};
use std::prelude::rust_2021::*;

#[cfg(feature = "clipboard-image")]
mod image;

const MAX_NATIVE_BYTES: usize = 16 << 20;
const MAX_PRIVATE_BYTES: usize = 64 << 20;

/// Windows clipboard adapter. Private formats use a length-prefixed byte stream.
pub struct SystemClipboard(());

impl SystemClipboard {
    /// Prepare a clipboard adapter. Each read and write acquires its own short-lived lock.
    pub fn open() -> Result<Self, String> {
        Ok(Self(()))
    }
}

fn checked_size(size: usize, limit: usize) -> Result<usize, String> {
    if size == 0 || size > limit {
        return Err("invalid clipboard data size".into());
    }
    Ok(size)
}

fn read_size(_guard: &win::Clipboard, id: u32, limit: usize) -> Result<usize, String> {
    let size = win::size(id).ok_or("clipboard data unavailable")?;
    checked_size(size.get(), limit)
}

fn native<T: Default>(id: u32, format: impl win::Getter<T>) -> Result<T, String> {
    let guard = win::Clipboard::new_attempts(10).map_err(|e| e.to_string())?;
    read_size(&guard, id, MAX_NATIVE_BYTES)?;
    win::get(format).map_err(|e| e.to_string())
}

fn read_bytes(
    guard: &win::Clipboard,
    id: u32,
    limit: usize,
    prefix: usize,
) -> Result<Vec<u8>, String> {
    let len = read_size(guard, id, limit)?;
    let total = prefix
        .checked_add(len)
        .ok_or("invalid clipboard data size")?;
    let mut bytes = std::vec![0; total];
    if win::raw::get(id, &mut bytes[prefix..]).map_err(|e| e.to_string())? != len {
        return Err("incomplete clipboard data".into());
    }
    Ok(bytes)
}

fn native_text(text: &str) -> Result<&str, String> {
    // CF_UNICODETEXT terminates at the first NUL. Include the final code unit.
    if text.contains('\0') || text.encode_utf16().count() >= MAX_NATIVE_BYTES / 2 {
        return Err("invalid clipboard text".into());
    }
    Ok(text)
}

fn custom_format(name: &str) -> Result<formats::RawData, String> {
    if name.trim().is_empty() || name.contains('\0') || name.encode_utf16().count() > 220 {
        return Err("invalid private format".into());
    }
    win::register_format(&std::format!("Ruvis.Transfer.1/{name}"))
        .map(|n| formats::RawData(n.get()))
        .ok_or_else(|| "clipboard format unavailable".into())
}

fn custom_bytes(payload: &[u8]) -> Result<Vec<u8>, String> {
    if payload.len() > MAX_PRIVATE_BYTES - 8 {
        return Err("private clipboard data too large".into());
    }
    let mut bytes = (payload.len() as u64).to_le_bytes().to_vec();
    bytes.extend_from_slice(payload);
    Ok(bytes)
}

fn custom_data(name: &str, raw: &[u8]) -> Result<Transfer, String> {
    let (header, body) = raw.split_at_checked(8).ok_or("missing clipboard header")?;
    let len = usize::try_from(u64::from_le_bytes(header.try_into().unwrap()))
        .map_err(|e| e.to_string())?;
    let bytes = body.get(..len).ok_or("truncated clipboard data")?;
    Ok(Transfer::Custom(name.into(), bytes.into()))
}

#[cfg(feature = "clipboard-files")]
fn file_list(paths: &[std::path::PathBuf]) -> Result<Vec<u8>, String> {
    use std::os::windows::ffi::OsStrExt;

    // DROPFILES with fWide=1, then a double-NUL-terminated list of native paths.
    // The FileList setter takes UTF-8 and cannot represent all Windows paths.
    let mut bytes = std::vec![0u8; 20];
    bytes[..4].copy_from_slice(&20u32.to_le_bytes());
    bytes[16] = 1;
    for path in paths {
        let path = std::path::absolute(path).map_err(|e| e.to_string())?;
        for unit in path.as_os_str().encode_wide() {
            // Include both terminating NULs in the native allocation limit.
            if unit == 0 || bytes.len() > MAX_NATIVE_BYTES - 6 {
                return Err("invalid file path".into());
            }
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        bytes.extend_from_slice(&[0, 0]);
    }
    bytes.extend_from_slice(&[0, 0]);
    Ok(bytes)
}

impl Clipboard for SystemClipboard {
    fn write(&mut self, data: Transfer) -> Result<(), String> {
        data.validate()
            .map_err(|_| String::from("invalid clipboard data"))?;
        match data {
            Transfer::Text(text) => win::set_clipboard_string(native_text(&text)?),
            #[cfg(feature = "clipboard-image")]
            Transfer::Image(w, h, bytes) => return image::write(w, h, bytes),
            #[cfg(not(feature = "clipboard-image"))]
            Transfer::Image(..) => return Err("image clipboard support disabled".into()),
            #[cfg(feature = "clipboard-files")]
            Transfer::Files(paths) => {
                win::set_clipboard(formats::RawData(formats::CF_HDROP), file_list(&paths)?)
            }
            #[cfg(not(feature = "clipboard-files"))]
            Transfer::Files(..) => return Err("file clipboard support disabled".into()),
            Transfer::Custom(name, bytes) => {
                win::set_clipboard(custom_format(&name)?, custom_bytes(&bytes)?)
            }
        }
        .map_err(|e| e.to_string())
    }

    fn read(&mut self, format: &str) -> Result<Transfer, String> {
        let data = match format {
            "text/plain" => Transfer::Text(native(formats::CF_UNICODETEXT, formats::Unicode)?),
            #[cfg(feature = "clipboard-image")]
            "image/rgba8" => image::read()?,
            #[cfg(not(feature = "clipboard-image"))]
            "image/rgba8" => return Err("image clipboard support disabled".into()),
            #[cfg(feature = "clipboard-files")]
            "application/x-file-list" => {
                Transfer::Files(native(formats::CF_HDROP, formats::FileList)?)
            }
            #[cfg(not(feature = "clipboard-files"))]
            "application/x-file-list" => return Err("file clipboard support disabled".into()),
            _ => {
                let id = custom_format(format)?.0;
                let raw = {
                    let guard = win::Clipboard::new_attempts(10).map_err(|e| e.to_string())?;
                    read_bytes(&guard, id, MAX_PRIVATE_BYTES, 0)?
                };
                custom_data(format, &raw)?
            }
        };
        data.validate()
            .map_err(|_| String::from("invalid clipboard data"))?;
        Ok(data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipboard_text_requires_one_terminal_nul_only() {
        assert_eq!(native_text("").unwrap(), "");
        assert_eq!(native_text("A😀").unwrap(), "A😀");
        for s in ["\0", "\0a", "a\0b", "a\0"] {
            assert!(native_text(s).is_err());
        }
    }

    #[test]
    fn checked_native_allocation_limits_include_headers_and_padding() {
        for limit in [MAX_NATIVE_BYTES, MAX_PRIVATE_BYTES] {
            assert!(checked_size(0, limit).is_err());
            assert_eq!(checked_size(limit, limit).unwrap(), limit);
            assert!(checked_size(limit + 1, limit).is_err());
        }
    }

    #[test]
    fn private_data_ignores_global_allocation_padding_only() {
        let mut bytes = custom_bytes(&[0, 1, 2]).unwrap();
        assert!(custom_data("sample", &bytes[..7]).is_err());
        assert!(custom_data("sample", &bytes[..10]).is_err());
        bytes.extend_from_slice(&[0xff; 5]);
        assert_eq!(
            custom_data("sample", &bytes).unwrap(),
            Transfer::Custom("sample".into(), [0, 1, 2].into())
        );
    }

    #[cfg(feature = "clipboard-files")]
    #[test]
    fn file_list_preserves_native_code_units_and_double_terminator() {
        use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf};
        let first = [68, 58, 92, 0xd800];
        let paths = [
            PathBuf::from(OsString::from_wide(&first)),
            PathBuf::from(r"D:\b"),
        ];
        let bytes = file_list(&paths).unwrap();
        assert_eq!(bytes[0], 20);
        assert_eq!(bytes[16], 1);
        let units: Vec<_> = bytes[20..]
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        assert_eq!(units, [68, 58, 92, 0xd800, 0, 68, 58, 92, 98, 0, 0]);
        assert!(file_list(&[PathBuf::from("D:\\foo\0bar")]).is_err());
    }
}
