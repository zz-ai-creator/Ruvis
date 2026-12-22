//! Independent Ruvis client. Never pass credentials as command-line arguments.
mod analysis;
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
            "ruvis-inspector [--stdin | --open REPORT] [--dark] [--tree components|elements|nodes] [--page inspect|performance|memory|events|render] [--save PNG]\n--dump writes a JSON report. --stream forwards JSON lines. Both accept a private PORT:TOKEN on stdin or via RUVIS_INSPECTOR. --record PATH --samples N, --open PATH --sample INDEX, --analyze --baseline PATH --budget-us N, --node ID --panel NAME, --workspace PATH, --source-root DIR. GUI supports RUVIS_INSPECTORS JSON aliases."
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
    let number = |name: &str| {
        option(name)
            .map(str::parse::<usize>)
            .transpose()
            .map_err(|_| "Invalid number")
    };
    if let Some(file) = option("--record") {
        return analysis::record(
            connect(&mut keys)?,
            file,
            number("--samples")?.unwrap_or(40),
        );
    }
    let report = if let Some(file) = offline {
        Some(analysis::read(file, number("--sample")?)?)
    } else if has("--dump") || has("--save") || has("--analyze") {
        Some(connect(&mut keys)?.dump()?)
    } else {
        None
    };
    if has("--analyze") {
        let current = report.as_ref().unwrap();
        let budget = number("--budget-us")?.unwrap_or(16667) as u64;
        let summary = |v: &V| analysis::analyze(model::list(&v["frames"]), budget);
        let mut output = json!({"version":1,"timing":summary(current),"diagnostics":current["snapshot"]["diagnostics"],"notices":current["snapshot"]["notices"]});
        if let Some(path) = option("--baseline") {
            let old = analysis::read(path, None)?;
            output["baseline"] = summary(&old);
            output["comparison"] = analysis::compare(&old, current);
        }
        println!("{output}");
        return Ok(());
    }
    if has("--dump") {
        println!("{}", report.unwrap());
        return Ok(());
    }
    let mut app = app::App::new(keys, report, has("--dark"));
    app.select_view(option("--tree"), option("--page"), option("--panel"));
    app.settings(option("--workspace"), option("--source-root"))?;
    app.choose_report_row(option("--node"))?;
    app.run(option("--save"))
}

fn main() {
    if let Err(e) = run() {
        eprintln!("Ruvis Inspector: {e}");
        std::process::exit(1);
    }
}
