//! Application-owned translations. Only the selected pack is opened.
use ruvis::ui::Language;
use std::fs::{self, File};
use std::io::{self, ErrorKind, Read};

const MAX_BYTES: usize = 1024 * 1024;
type Labels = [String; 4];

pub fn labels(requested: Option<&str>) -> io::Result<Labels> {
    let language = Language::parse(requested.unwrap_or("en-US"))
        .map_err(|e| io::Error::new(ErrorKind::InvalidInput, e))?;
    let tag = language.as_str();
    let alias = match tag {
        "zh" | "zh-Hans" | "zh-Hans-CN" => "zh-CN",
        "zh-Hant" | "zh-Hant-TW" => "zh-TW",
        "en" => "en-US",
        _ => tag,
    };
    let dir = std::env::current_exe()?.with_file_name("locales");
    let mut available = Vec::new();
    match fs::read_dir(&dir) {
        Ok(entries) => {
            for entry in entries {
                let entry = entry?;
                let path = entry.path();
                if path.extension().is_some_and(|ext| ext == "pak") && entry.file_type()?.is_file()
                {
                    if let Some(name) = path.file_stem().and_then(|s| s.to_str()) {
                        if Language::parse(name).is_ok_and(|l| l.as_str() == name) {
                            available.push(name.to_owned());
                        }
                    }
                }
            }
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    // A raw cargo run has no staged language directory.
    let Some(chosen) = available.iter().min_by_key(|&name| {
        let rank = [tag, alias, "en-US"]
            .iter()
            .position(|&t| t == name.as_str())
            .unwrap_or(3);
        (rank, name.as_str())
    }) else {
        return Ok(["Virtual grid", "Records", "Column {n}", "Row {n}"].map(String::from));
    };
    let mut bytes = Vec::new();
    File::open(dir.join(format!("{chosen}.pak")))?
        .take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    decode(&bytes)
        .ok_or_else(|| io::Error::new(ErrorKind::InvalidData, format!("invalid {chosen}.pak")))
}

// DataPack v5, UTF-8, no aliases. IDs 1–4 are the title, grid name and headers.
fn decode(bytes: &[u8]) -> Option<Labels> {
    if bytes.len() > MAX_BYTES || bytes.get(..12)? != [5, 0, 0, 0, 1, 0, 0, 0, 4, 0, 0, 0] {
        return None;
    }
    let mut labels = Labels::default();
    let mut start = 12 + 5 * 6;
    for (i, entry) in bytes.get(12..start)?.chunks_exact(6).enumerate() {
        let id = u16::from_le_bytes([entry[0], entry[1]]);
        let end = u32::from_le_bytes(entry[2..].try_into().ok()?) as usize;
        if id != [1, 2, 3, 4, 0][i] || (i == 0 && end != start) {
            return None;
        }
        if i > 0 {
            let text = std::str::from_utf8(bytes.get(start..end)?).ok()?;
            if text.trim().is_empty()
                || text.contains('\0')
                || text.matches("{n}").count() != usize::from(i >= 3)
            {
                return None;
            }
            labels[i - 1] = text.to_owned();
        }
        start = end;
    }
    (start == bytes.len()).then_some(labels)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_grid_labels_and_rejects_damaged_packs() {
        let mut pack = vec![5, 0, 0, 0, 1, 0, 0, 0, 4, 0, 0, 0];
        for (id, offset) in [(1u16, 42u32), (2, 43), (3, 44), (4, 50), (0, 56)] {
            pack.extend(id.to_le_bytes());
            pack.extend(offset.to_le_bytes());
        }
        pack.extend("AB列{n}行{n}".as_bytes());
        assert_eq!(decode(&pack).unwrap(), ["A", "B", "列{n}", "行{n}"]);
        for n in 0..pack.len() {
            assert!(decode(&pack[..n]).is_none());
        }
        for index in [0, 4, 8, 10, 12, 14, 18, 20, 28, 36, 38, 44, 55] {
            let mut changed = pack.clone();
            changed[index] = 255;
            assert!(decode(&changed).is_none());
        }
        pack[54] = b'x';
        assert!(decode(&pack).is_none());
    }
}
