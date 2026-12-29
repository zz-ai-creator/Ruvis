"""Run and validate alternating Windows desktop measurements with Python 3.10+."""
import argparse
import csv
import hashlib
import json
import math
from pathlib import Path
import statistics
import subprocess

from gpu_probe import require_hardware

PHASES = {"first": 1, "scroll": 166, "focus": 1, "edit": 100,
          "batch100": 100, "recovery": 1}


def read_run(path):
    with path.open(encoding="utf-8") as f:
        rows = list(csv.DictReader(f))
    expected = [phase for phase, count in PHASES.items() for _ in range(count)]
    if [r["phase"] for r in rows] != expected:
        raise ValueError(f"{path}: invalid phase sequence")
    for i, row in enumerate(rows):
        if (int(row["step"]) != i or bool(row["queued_us"]) != (row["phase"] == "focus")
                or bool(row["interval_us"]) != (i != 0)):
            raise ValueError(f"{path}: invalid acknowledgement at {i}")
        for key in ("callback_us", "present_us", "interval_us", "queued_us"):
            if row[key] or key in ("present_us", "callback_us"):
                value = float(row[key])
                if not math.isfinite(value) or value < 0:
                    raise ValueError(f"{path}: invalid {key} at {i}")
        if float(row["callback_us"]) < float(row["present_us"]):
            raise ValueError(f"{path}: presentation exceeds callback time at {i}")
    if float(rows[-1]["interval_us"]) < 100_000:
        raise ValueError(f"{path}: recovery interval excludes the required sleep")
    return rows


def summarize(runs):
    result = {}
    for phase in PHASES:
        result[phase] = {}
        for key in ("callback_us", "present_us", "interval_us", "queued_us"):
            if (key == "queued_us" and phase != "focus") or (key == "interval_us" and phase == "first"):
                continue
            series = [sorted(float(r[key]) for r in rows if r["phase"] == phase)
                      for rows in runs]
            result[phase][key] = {
                f"p{q}": statistics.median(
                    values[math.ceil(len(values) * q / 100) - 1] for values in series
                ) for q in (50, 95)
            }
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--gpu", nargs=2, action="append", metavar=("LUID", "RENDERER"))
    parser.add_argument("--rounds", type=int, default=3)
    args = parser.parse_args()
    if args.rounds < 1:
        parser.error("rounds must be positive")
    modes = {"software": ["software"]}
    for luid, name in args.gpu or []:
        if not luid.isdecimal() or not name.strip() or luid in modes:
            parser.error("each GPU requires a unique decimal LUID and renderer substring")
        modes[luid] = ["skia_gpu", luid, name]
    out = args.output
    out.mkdir(parents=True, exist_ok=False)
    exe = args.exe.resolve(strict=True)
    hashes = {exe.name: hashlib.sha256(exe.read_bytes()).hexdigest()}
    (out / "manifest.json").write_text(json.dumps({"sha256": hashes, "modes": modes}, indent=2))
    runs = {k: [] for k in modes}
    order = list(modes)
    for i in range(args.rounds):
        for mode in order:
            path = out / f"{i}-{mode}.csv"
            log = path.with_suffix(".log")
            print(i, mode, flush=True)
            with path.open("wb") as stdout, log.open("wb") as stderr:
                subprocess.run([str(exe), "--window", *modes[mode]], stdout=stdout,
                               stderr=stderr, check=True, timeout=90)
            report = log.read_text(encoding="utf-8")
            if mode != "software":
                require_hardware(report.partition("renderer=")[2].partition(" adapter=")[0])
            if "extra=0 size=800x600 scale=1" not in report:
                raise ValueError(f"{log}: extra presentations or unexpected dimensions")
            runs[mode].append(read_run(path))
        order = order[1:] + order[:1]
    summary = {name: summarize(group) for name, group in runs.items()}
    (out / "summary.json").write_text(json.dumps(summary, indent=2))


if __name__ == "__main__":
    main()
