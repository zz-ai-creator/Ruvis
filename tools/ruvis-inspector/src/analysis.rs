use crate::model::{list, text};
use serde_json::{Value as V, json};
use std::{
    collections::BTreeSet,
    fs::File,
    io::{BufRead, BufReader, Write},
};

pub fn analyze(frames: &[V], budget: u64) -> V {
    let mut costs = Vec::new();
    let mut slow = Vec::new();
    let (mut hits, mut misses) = (0u128, 0u128);
    for f in frames {
        if let Some(v) = f["present"].as_u64() {
            costs.push(v);
            if v > budget {
                slow.push(json!({"serial":f["serial"],"presentUs":v,"causes":f["causes"]}));
            }
        }
        hits += u128::from(f["cache"]["hits"].as_u64().unwrap_or(0));
        misses += u128::from(f["cache"]["misses"].as_u64().unwrap_or(0));
    }
    costs.sort_unstable();
    let p = |n: usize| costs.get((costs.len() * n).div_ceil(100).wrapping_sub(1));
    let mut growth = json!({});
    for k in [
        "pixelBytes",
        "imageBytes",
        "gpuBytes",
        "atlasBytes",
        "scratchBytes",
        "glyphEntries",
        "textEntries",
    ] {
        let samples: Vec<_> = frames.iter().filter_map(|f| f[k].as_i64()).collect();
        if let [a, .., b] = samples.as_slice() {
            growth[k] = json!({"delta":b.saturating_sub(*a),"peak":samples.iter().max()});
        }
    }
    json!({"frames":frames.len(),"measured":costs.len(),"budgetUs":budget,"p50":p(50),"p90":p(90),"p95":p(95),"p99":p(99),"peak":p(100),"slow":slow,"growth":growth,
           "hitRatio":(hits+misses>0).then(||hits as f64/(hits+misses) as f64)})
}
fn ids(d: &V) -> BTreeSet<&str> {
    list(&d["snapshot"]["nodes"])
        .iter()
        .map(|v| text(&v["id"]))
        .collect()
}
pub fn compare(old: &V, new: &V) -> V {
    let a = ids(old);
    let b = ids(new);
    let mut delta = json!({});
    for key in [
        "pixelBytes",
        "imageBytes",
        "scratchBytes",
        "textEntries",
        "indexBytes",
        "parkedBytes",
    ] {
        let value = |r: &V| r["snapshot"]["resources"][key].as_i64();
        delta[key] = json!(value(new).zip(value(old)).map(|(a, b)| a.saturating_sub(b)));
    }
    json!({"resourceDelta":delta,"retained":a.intersection(&b).count(),"added":b.difference(&a).count(),"removed":a.difference(&b).count(),"retainedIds":a.intersection(&b).take(128).collect::<Vec<_>>()})
}
pub fn read(file: &str, sample: Option<usize>) -> Result<V, String> {
    let mut reader = BufReader::new(File::open(file).map_err(|_| "Unable to open report")?);
    let mut first = String::new();
    reader.read_line(&mut first).map_err(|_| "Invalid report")?;
    let mut d: V = if first.trim() == "RUVIS-TRACE/1" {
        let mut last = None;
        for (i, line) in reader.lines().enumerate() {
            last = Some(
                serde_json::from_str(&line.map_err(|_| "Trace read failed")?)
                    .map_err(|_| "Invalid sample")?,
            );
            if sample == Some(i) {
                break;
            }
            if sample.is_some() {
                last = None;
            }
        }
        last.ok_or("Sample unavailable")?
    } else {
        use std::io::Read;
        reader
            .read_to_string(&mut first)
            .map_err(|_| "Report read failed")?;
        serde_json::from_str(&first).map_err(|_| "Invalid report")?
    };
    if d["nodes"].is_array() {
        d = json!({"snapshot":d,"providers":{},"frames":[]});
    }
    if !d["snapshot"]["nodes"].is_array() {
        return Err("No snapshot".into());
    }
    Ok(d)
}
pub fn record(mut c: crate::wire::Client, file: &str, count: usize) -> Result<(), String> {
    use std::time::{Duration, Instant};
    if !(1..=600).contains(&count) {
        return Err("Expected 1..600 samples".into());
    }
    let mut out = File::create_new(file).map_err(|_| "Cannot create trace")?;
    writeln!(out, "RUVIS-TRACE/1").map_err(|_| "Trace write failed")?;
    let start = Instant::now();
    let mut bytes = 0;
    for i in 0..count {
        if i > 0 {
            std::thread::sleep(Duration::from_millis(250));
        }
        loop {
            match c.refresh() {
                Ok(_) => break,
                Err(e) if e == "pending" && start.elapsed() < Duration::from_secs(180) => {
                    std::thread::sleep(Duration::from_millis(30))
                }
                Err(e) => return Err(e),
            }
        }
        let mut data = c.report.clone();
        data["elapsedMs"] = json!(start.elapsed().as_millis());
        let line = serde_json::to_vec(&data).map_err(|_| "Encoding failed")?;
        bytes += line.len() + 1;
        if bytes > 256 * 1024 * 1024 {
            return Err("256 MiB trace limit".into());
        }
        out.write_all(&line)
            .and_then(|_| out.write_all(b"\n"))
            .map_err(|_| "Trace write failed")?;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn missing_is_not_zero() {
        let v = analyze(
            &[
                json!({"present":0,"pixelBytes":8}),
                json!({"present":null}),
                json!({"present":20,"pixelBytes":4}),
            ],
            19,
        );
        assert_eq!(v["p50"], 0);
        assert_eq!(v["p99"], 20);
        assert_eq!(v["growth"]["pixelBytes"]["delta"], -4);
        assert!(v["hitRatio"].is_null());
        assert!(analyze(&[], 1)["peak"].is_null());
        assert_eq!(list(&v["slow"]).len(), 1);
    }
}
