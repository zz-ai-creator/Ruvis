"""Run equal-sized desktop grid trials in rotating order and save raw timings."""

import argparse
import collections
import csv
import hashlib
import json
import math
from pathlib import Path
import statistics
import subprocess

from gpu_probe import require_hardware


def summarize(rows):
    def samples(field):
        values = sorted(float(row[field]) for row in rows)
        if not all(math.isfinite(v) and v >= 0 for v in values):
            raise ValueError(field)
        return values

    intervals = samples("interval_ms")
    result = {"samples": len(rows), "fps": 1000 / statistics.mean(intervals)}
    for key in ("interval_ms", "present_ms", "layout_ms", "paint_ms", "rasterized"):
        values = samples(key)
        result[key] = {"p50": statistics.median(values),
                       "p95": values[math.ceil(len(values) * .95) - 1]}
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--adapter", nargs=2, action="append", default=[],
                        metavar=("LUID", "RENDERER_SUBSTRING"))
    args = parser.parse_args()
    exe = args.exe.resolve(strict=True)
    args.output.mkdir(parents=True, exist_ok=False)
    targets = [("software", "software", [])]
    for luid, renderer in args.adapter:
        targets.append((str(int(luid)), renderer, ["--skia-gpu", "--luid=" + str(int(luid))]))
    if len({key for key, _, _ in targets}) != len(targets):
        parser.error("Duplicate adapter")
    totals = collections.defaultdict(list)
    report = {"sha256": hashlib.sha256(exe.read_bytes()).hexdigest(), "runs": []}
    phases = {"scroll": range(16, 136), "single": range(156, 216), "batch": range(236, 336)}
    for trial in range(len(targets)):
        for key, expected, options in targets[trial:] + targets[:trial]:
            output = args.output / f"{trial}-{key}.csv"
            proc = subprocess.run([exe, "--bench", *options], capture_output=True, timeout=180)
            output.write_bytes(proc.stdout)
            if proc.returncode:
                raise RuntimeError(proc.stderr.decode(errors="replace"))
            header, *data = proc.stdout.decode().splitlines()
            if key != "software":
                require_hardware(header)
            if expected.lower() not in header.lower() or not header.endswith("viewport=1920x1080 mounted=544"):
                raise ValueError(header)
            rows = list(csv.DictReader(data))
            if [(r["phase"], int(r["frame"])) for r in rows] != [
                    (phase, i) for phase, frames in phases.items() for i in frames]:
                raise ValueError("Unexpected sample sequence")
            run = {"trial": trial, "backend": key, "renderer": header}
            for phase in phases:
                subset = [r for r in rows if r["phase"] == phase]
                totals[key, phase].extend(subset)
                run[phase] = summarize(subset)
            report["runs"].append(run)
            print(trial, key, round(run["scroll"]["fps"], 1), flush=True)
    report["pooled"] = {f"{key}/{phase}": summarize(rows)
                        for (key, phase), rows in totals.items()}
    (args.output / "summary.json").write_text(json.dumps(report, indent=2), encoding="utf-8")


if __name__ == "__main__":
    main()
