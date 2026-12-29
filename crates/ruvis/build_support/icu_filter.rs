//! Build-time subset of the little-endian ICU 78 package supplied by Skia.
//! Repack whole entries only. Rule tables, resource bundle fallback, original
//! data headers (including copyright notices) and item padding stay intact.

const PREFIX: &str = "icudt78l/";
// The complete brkitr locale index, its bundles and compiled rule programs
// belong together. Do not silently ship a subset if the input set changes.
const CORE: &[&str] = &[
    "brkitr/char.brk",
    "brkitr/line.brk",
    "brkitr/line_loose.brk",
    "brkitr/line_loose_cj.brk",
    "brkitr/line_loose_phrase_cj.brk",
    "brkitr/line_normal.brk",
    "brkitr/line_normal_cj.brk",
    "brkitr/line_normal_phrase_cj.brk",
    "brkitr/line_phrase_cj.brk",
    "brkitr/sent.brk",
    "brkitr/sent_el.brk",
    "brkitr/word.brk",
    "brkitr/de.res",
    "brkitr/el.res",
    "brkitr/en.res",
    "brkitr/en_US.res",
    "brkitr/es.res",
    "brkitr/fr.res",
    "brkitr/it.res",
    "brkitr/ja.res",
    "brkitr/jaml.res",
    "brkitr/ko.res",
    "brkitr/pt.res",
    "brkitr/res_index.res",
    "brkitr/root.res",
    "brkitr/ru.res",
    "brkitr/zh.res",
    "brkitr/zh_Hant.res",
    "langInfo.res",
    "nfkc.nrm",
    "nfkc_cf.nrm",
    "uts46.nrm",
    "uemoji.icu",
    "ulayout.icu",
];
const CJK: &str = "brkitr/cjdict.dict";
const DICTIONARIES: &[(&str, &[&str])] = &[
    (CJK, &["zh", "ja", "ko"]),
    ("brkitr/thaidict.dict", &["th"]),
    ("brkitr/laodict.dict", &["lo"]),
    ("brkitr/khmerdict.dict", &["km"]),
    ("brkitr/burmesedict.dict", &["my"]),
];

struct Entry<'a> {
    name: &'a str,
    bytes: &'a [u8],
}

// All offsets in CmnD v1 are relative to the count word, not the file.
fn word(data: &[u8], offset: usize) -> Result<usize, String> {
    let bytes = data.get(offset..offset + 4).ok_or("truncated ICU data")?;
    Ok(u32::from_le_bytes(bytes.try_into().unwrap()) as usize)
}

fn header_size(data: &[u8]) -> Result<usize, String> {
    let header = data.get(..24).ok_or("truncated ICU header")?;
    let size = u16::from_le_bytes([header[0], header[1]]) as usize;
    // DataHeader magic, UDataInfo size, reserved, little endian, ASCII, UChar width.
    if header[2..12] != [0xda, 0x27, 20, 0, 0, 0, 0, 0, 2, 0]
        || size < 24
        || size & 15 != 0
        || size >= data.len()
    {
        return Err("invalid or unsupported ICU data header".into());
    }
    Ok(size)
}

fn check_item(name: &str, bytes: &[u8]) -> Result<(), String> {
    let payload = &bytes[header_size(bytes)?..];
    // Validate the declared extent of each retained format against its TOC
    // slice. Resource bundle indexes count 32-bit words, others count bytes.
    let (format, major, size) = match name.rsplit_once('.').map(|(_, ext)| ext) {
        Some("res") => (
            b"ResB",
            2..=3,
            word(payload, 16)?
                .checked_mul(4)
                .ok_or("oversized ICU bundle")?,
        ),
        Some("brk") => (b"Brk ", 6..=6, word(payload, 8)?),
        Some("dict") => (b"Dict", 1..=1, word(payload, 12)?),
        Some("nrm") => (b"Nrm2", 5..=5, word(payload, 28)?),
        _ if name == "uemoji.icu" => (b"Emoj", 1..=1, word(payload, 52)?),
        _ if name == "ulayout.icu" => (b"Layo", 1..=1, word(payload, 28)?),
        _ => return Ok(()),
    };
    if &bytes[12..16] != format
        || !major.contains(&bytes[16])
        || size > payload.len()
        || payload.len() - size >= 16
    {
        return Err(format!("invalid ICU entry format or extent for {name}"));
    }
    Ok(())
}

fn read(data: &[u8]) -> Result<(&[u8], Vec<Entry<'_>>), String> {
    if data.len() > i32::MAX as usize || data.len() & 15 != 0 {
        return Err("invalid ICU package size".into());
    }
    let (header, body) = data.split_at(header_size(data)?);
    if &header[12..20] != b"CmnD\x01\0\0\0" {
        return Err("expected ICU CmnD v1".into());
    }
    let count = word(body, 0)?;
    if count == 0 || count > (body.len() - 4) / 8 {
        return Err("invalid ICU entry count".into());
    }
    let mut next_name = 4 + count * 8;
    let first = word(body, 8)?;
    let names = body.get(..first).ok_or("ICU name table exceeds package")?;
    let mut entries = Vec::new();
    let mut previous = "";
    for index in 0..count {
        let row = 4 + index * 8;
        let offset = word(body, row)?;
        let start = word(body, row + 4)?;
        let end = if index + 1 == count {
            body.len()
        } else {
            word(body, row + 12)?
        };
        if offset != next_name || start & 15 != 0 || start >= end || end > body.len() {
            return Err(format!("invalid ICU TOC offsets at row {index}"));
        }
        let tail = names.get(offset..).ok_or("ICU name outside table")?;
        let len = tail
            .iter()
            .position(|&b| b == 0)
            .ok_or("unterminated ICU name")?;
        let name = std::str::from_utf8(&tail[..len])
            .ok()
            .and_then(|s| s.strip_prefix(PREFIX))
            .ok_or("expected an icudt78l package")?;
        if name <= previous
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"/_-.".contains(&b))
            || name.split('/').any(|part| matches!(part, "" | "." | ".."))
        {
            return Err(format!("invalid or unordered ICU entry at row {index}"));
        }
        next_name = offset + len + 1;
        previous = name;
        let bytes = &body[start..end];
        check_item(name, bytes)?;
        entries.push(Entry { name, bytes });
    }
    if names.len() - next_name >= 16 || names[next_name..].iter().any(|&b| b != 0xaa) {
        return Err("invalid ICU name padding".into());
    }
    Ok((header, entries))
}

fn write(header: &[u8], entries: &[Entry<'_>]) -> Vec<u8> {
    // The output is a subset of a validated package bounded by i32::MAX.
    let names_end = 4
        + entries.len() * 8
        + entries
            .iter()
            .map(|e| PREFIX.len() + e.name.len() + 1)
            .sum::<usize>();
    let data_start = (names_end + 15) & !15;
    let mut out = Vec::with_capacity(
        header.len() + data_start + entries.iter().map(|e| e.bytes.len()).sum::<usize>(),
    );
    out.extend_from_slice(header);
    out.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    out.resize(header.len() + 4 + entries.len() * 8, 0);
    let mut position = data_start;
    for (i, entry) in entries.iter().enumerate() {
        let row = header.len() + 4 + i * 8;
        let offset = out.len() - header.len();
        out[row..row + 4].copy_from_slice(&(offset as u32).to_le_bytes());
        out[row + 4..row + 8].copy_from_slice(&(position as u32).to_le_bytes());
        out.extend_from_slice(PREFIX.as_bytes());
        out.extend_from_slice(entry.name.as_bytes());
        out.push(0);
        position += entry.bytes.len();
    }
    out.resize(header.len() + data_start, 0xaa);
    for entry in entries {
        out.extend_from_slice(entry.bytes);
    }
    out
}

fn has(entries: &[Entry<'_>], name: &str) -> bool {
    entries
        .binary_search_by(|entry| entry.name.cmp(name))
        .is_ok()
}

// Accept language[-Script][-REGION]. Keep every brkitr locale bundle, so
// regional lookup (including zh_Hant) still follows ICU's own fallback rules.
fn language(tag: &str, entries: &[Entry<'_>]) -> Result<String, String> {
    let mut parts = tag.split(['-', '_']);
    let base = parts.next().unwrap().to_ascii_lowercase();
    let mut region = parts.next();
    if region.is_some_and(|s| s.len() == 4 && s.bytes().all(|b| b.is_ascii_alphabetic())) {
        region = parts.next();
    }
    if !(2..=3).contains(&base.len())
        || !base.bytes().all(|b| b.is_ascii_alphabetic())
        || !has(entries, &format!("{base}.res"))
        || !region.is_none_or(|s| {
            (s.len() == 2 && s.bytes().all(|b| b.is_ascii_alphabetic()))
                || (s.len() == 3 && s.bytes().all(|b| b.is_ascii_digit()))
        })
        || parts.next().is_some()
    {
        return Err(format!(
            "unsupported ICU language {tag:?}, expected language[-Script][-REGION]"
        ));
    }
    Ok(base)
}

pub fn filter(data: &[u8], preset: &str, languages: &[&str]) -> Result<Vec<u8>, String> {
    let (header, mut entries) = read(data)?;
    if preset != "custom" && !languages.is_empty() {
        return Err("an ICU language list requires the custom preset".into());
    }
    let mut selected = CORE.to_vec();
    match preset {
        "minimal" => {}
        // English needs only the core rules. Hans and Hant use the same
        // shared CJK dictionary, which cannot be split by locale.
        "zh-en" | "cjk" => selected.push(CJK),
        "multilingual" => selected.extend(DICTIONARIES.iter().map(|&(name, _)| name)),
        "full" => return Ok(data.to_vec()),
        "custom" if languages.is_empty() => {
            return Err("custom ICU needs at least one language".into());
        }
        "custom" => {
            for tag in languages {
                let base = language(tag, &entries)?;
                for &(name, supported) in DICTIONARIES {
                    if supported.contains(&base.as_str()) && !selected.contains(&name) {
                        selected.push(name);
                    }
                }
            }
        }
        _ => return Err(format!("unknown ICU preset {preset:?}")),
    }
    for name in &selected {
        if !has(&entries, name) {
            return Err(format!("missing ICU resource {name}"));
        }
    }
    for entry in &entries {
        let name = entry.name;
        if name.starts_with("brkitr/")
            && !CORE.contains(&name)
            && !DICTIONARIES.iter().any(|&(file, _)| file == name)
        {
            return Err(format!("unexpected ICU break resource {name}"));
        }
    }
    entries.retain(|entry| selected.contains(&entry.name));
    Ok(write(header, &entries))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(format: &[u8; 4], version: u8) -> [u8; 32] {
        let mut bytes = [0; 32];
        bytes[..12].copy_from_slice(&[32, 0, 0xda, 0x27, 20, 0, 0, 0, 0, 0, 2, 0]);
        bytes[12..16].copy_from_slice(format);
        bytes[16] = version;
        bytes[24..30].copy_from_slice(b"notice");
        bytes
    }

    fn sample() -> Vec<u8> {
        let mut names = CORE.to_vec();
        names.extend(DICTIONARIES.iter().map(|&(name, _)| name));
        names.extend(["en.res", "th.res", "zh.res", "coll/root.res"]);
        names.sort_unstable();
        let items: Vec<_> = names
            .iter()
            .map(|name| {
                let (format, version, offset, size) = match name.rsplit_once('.').unwrap().1 {
                    "res" => (b"ResB", 2, 16, 16u32),
                    "brk" => (b"Brk ", 6, 8, 64),
                    "dict" => (b"Dict", 1, 12, 64),
                    "nrm" => (b"Nrm2", 5, 28, 64),
                    _ if *name == "uemoji.icu" => (b"Emoj", 1, 52, 64),
                    _ => (b"Layo", 1, 28, 64),
                };
                let mut item = [0; 96];
                item[..32].copy_from_slice(&header(format, version));
                item[32 + offset..36 + offset].copy_from_slice(&size.to_le_bytes());
                item
            })
            .collect();
        let entries: Vec<_> = names
            .into_iter()
            .zip(&items)
            .map(|(name, bytes)| Entry { name, bytes })
            .collect();
        write(&header(b"CmnD", 1), &entries)
    }

    #[test]
    fn keeps_rules_bundles_and_selected_dictionaries() {
        let data = sample();
        assert!(filter(&data, "full", &[]).unwrap() == data);
        let basic = filter(&data, "minimal", &[]).unwrap();
        let all = filter(&data, "multilingual", &[]).unwrap();
        let (notice, items) = read(&basic).unwrap();
        assert_eq!(notice, &data[..32]);
        assert_eq!(items.len(), 34);
        assert!(!has(&items, "coll/root.res"));
        assert!(has(&items, "brkitr/zh_Hant.res"));
        assert_eq!(
            items
                .iter()
                .filter(|item| item.name.ends_with(".brk"))
                .count(),
            12
        );
        assert_eq!(read(&all).unwrap().1.len(), 39);
        assert_eq!(filter(&data, "custom", &["en-US"]).unwrap(), basic);
        let cjk = filter(&data, "cjk", &[]).unwrap();
        assert_eq!(filter(&data, "zh-en", &[]).unwrap(), cjk);
        assert_eq!(
            filter(&data, "custom", &["zh-Hans", "zh-Hant", "en"]).unwrap(),
            cjk
        );
        assert_eq!(
            filter(&data, "custom", &["ZH_Hant_TW", "zh-CN"]).unwrap(),
            cjk
        );
        let thai = filter(&data, "custom", &["th-TH", "en-001"]).unwrap();
        let (_, items) = read(&thai).unwrap();
        assert_eq!(items.len(), 35);
        assert!(has(&items, "brkitr/thaidict.dict"));
        assert!(!has(&items, CJK));
        assert!(filter(&basic, "cjk", &[]).is_err());
    }

    #[test]
    fn rejects_invalid_configuration() {
        let data = sample();
        assert!(filter(&data, "other", &[]).is_err());
        assert!(filter(&data, "custom", &[]).is_err());
        assert!(filter(&data, "full", &["th"]).is_err());
        for tag in [
            "", "zz", "englar", "zh--TW", "th-TH-x", "th-3X", "en-", "../en", "en_USA",
        ] {
            assert!(filter(&data, "custom", &["en", tag]).is_err(), "{tag}");
        }
    }

    #[test]
    fn rejects_truncation_overlap_and_other_data_versions() {
        let data = sample();
        for end in (0..data.len()).step_by(16) {
            assert!(
                filter(&data[..end], "full", &[]).is_err(),
                "truncated at {end}"
            );
        }
        let first = 32 + word(&data, 40).unwrap();
        let name = 32 + word(&data, 36).unwrap();
        // Magic, byte order, CmnD version, count, offsets, package prefix,
        // inner format version and inner size all fail before output.
        for pos in [
            2,
            8,
            16,
            35,
            36,
            40,
            44,
            48,
            name + 6,
            first + 16,
            first + 47,
        ] {
            let mut damaged = data.clone();
            damaged[pos] ^= 0xff;
            assert!(filter(&damaged, "full", &[]).is_err(), "byte {pos}");
        }
        let mut duplicate = data;
        duplicate[48..52].copy_from_slice(&((first - 32) as u32).to_le_bytes());
        assert!(filter(&duplicate, "minimal", &[]).is_err());
    }

    #[test]
    #[ignore = "set RUVIS_ICU_SOURCE to the Skia ICU 78 data file"]
    fn skia_package_roundtrip() {
        let data =
            std::fs::read(std::env::var_os("RUVIS_ICU_SOURCE").expect("RUVIS_ICU_SOURCE")).unwrap();
        let (header, original) = read(&data).unwrap();
        assert!(write(header, &original) == data);
        assert!(filter(&data, "full", &[]).unwrap() == data);
        let all = filter(&data, "multilingual", &[]).unwrap();
        let (copy, subset) = read(&all).unwrap();
        assert_eq!(copy, header);
        assert_eq!(subset.len(), 39);
        for item in subset {
            let source = original.iter().find(|e| e.name == item.name).unwrap();
            assert!(item.bytes == source.bytes, "changed {}", item.name);
        }
        let default = filter(&data, "zh-en", &[]).unwrap();
        assert_eq!(default.len(), 3_005_392);
        assert!(default == filter(&data, "custom", &["zh-Hans", "zh-Hant", "en"]).unwrap());
        let dictionaries = |input: &[u8]| {
            read(input)
                .unwrap()
                .1
                .into_iter()
                .filter(|e| e.name.ends_with(".dict"))
                .map(|e| e.name.to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(dictionaries(&data), dictionaries(&all));
        assert_eq!(
            dictionaries(&all),
            [
                "brkitr/burmesedict.dict",
                "brkitr/cjdict.dict",
                "brkitr/khmerdict.dict",
                "brkitr/laodict.dict",
                "brkitr/thaidict.dict",
            ]
        );
        for (tag, expected) in [
            ("zh-Hant-HK", CJK),
            ("ja_JP", CJK),
            ("ko-KR", CJK),
            ("th", "brkitr/thaidict.dict"),
            ("lo", "brkitr/laodict.dict"),
            ("km", "brkitr/khmerdict.dict"),
            ("my", "brkitr/burmesedict.dict"),
        ] {
            assert_eq!(
                dictionaries(&filter(&data, "custom", &[tag]).unwrap()),
                [expected]
            );
        }
        assert_eq!(
            filter(&data, "custom", &["my-MM", "ja", "km", "lo", "th"]).unwrap(),
            all
        );
    }
}
