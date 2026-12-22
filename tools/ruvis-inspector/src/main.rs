//! Independent Ruvis client. Never pass credentials as command-line arguments.
mod app;
mod model;
mod view;
mod wire;
use serde_json::{Value as V, json};
use std::io::{self, BufRead, Write};

fn credentials(stdin: bool) -> Result<Vec<(String, String)>, String> {
    if stdin {
        let mut secret = String::new();
        io::stdin()
            .read_line(&mut secret)
            .map_err(|_| "Credential unavailable")?;
        return Ok(vec![("Local".into(), secret.trim().to_owned())]);
    }
    if let Ok(secret) = std::env::var("RUVIS_INSPECTORS") {
        let map: std::collections::BTreeMap<String, String> =
            serde_json::from_str(&secret).map_err(|_| "Invalid session map")?;
        if map.is_empty() || map.len() > 16 {
            return Err("Expected 1 to 16 windows".into());
        }
        return Ok(map.into_iter().collect());
    }
    Ok(std::env::var("RUVIS_INSPECTOR")
        .ok()
        .map(|v| ("Local".into(), v))
        .into_iter()
        .collect())
}

fn run() -> Result<(), String> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let has = |key: &str| args.iter().any(|v| v == key);
    let option = |key: &str| args.windows(2).find(|a| a[0] == key).map(|a| a[1].as_str());
    if has("--help") {
        println!(
            "ruvis-inspector [--stdin | --open REPORT] [--dark] [--tree components|elements|nodes] [--page inspect|performance|memory|events] [--save PNG]\n--dump writes a JSON report. --stream forwards JSON lines. Both accept a private PORT:TOKEN on stdin or via RUVIS_INSPECTOR. GUI supports RUVIS_INSPECTORS JSON aliases."
        );
        return Ok(());
    }
    let offline = option("--open");
    let mut keys = if offline.is_some() {
        vec![]
    } else {
        credentials(has("--stdin"))?
    };
    let connect = |keys: &mut Vec<(String, String)>| -> Result<wire::Client, String> {
        if keys.is_empty() {
            *keys = credentials(true)?;
        }
        if keys.len() != 1 {
            return Err("Select one window for this command".into());
        }
        wire::Client::open(&keys[0].1)
    };
    if has("--stream") {
        let mut c = connect(&mut keys)?;
        for line in io::stdin().lock().lines() {
            let req: V = serde_json::from_str(&line.map_err(|_| "Input error")?)
                .map_err(|_| "Invalid request")?;
            println!("{}", c.exchange(&req)?);
            io::stdout().flush().map_err(|_| "Output error")?;
        }
        return Ok(());
    }
    let report = if let Some(file) = offline {
        let mut d: V = serde_json::from_reader(
            std::fs::File::open(file).map_err(|_| "Unable to open report")?,
        )
        .map_err(|_| "Invalid report")?;
        if d["nodes"].is_array() {
            d = json!({"snapshot":d,"frames":[],"providers":{}});
        }
        if !d["snapshot"]["nodes"].is_array() {
            return Err("No snapshot in report".into());
        }
        Some(d)
    } else if has("--dump") || has("--save") {
        Some(connect(&mut keys)?.dump()?)
    } else {
        None
    };
    if has("--dump") {
        println!("{}", report.unwrap());
        return Ok(());
    }
    let mut app = app::App::new(keys, report, has("--dark"));
    app.select_view(option("--tree"), option("--page"), option("--panel"));
    app.run(option("--save"))
}

fn main() {
    if let Err(e) = run() {
        eprintln!("Ruvis Inspector: {e}");
        std::process::exit(1);
    }
}
