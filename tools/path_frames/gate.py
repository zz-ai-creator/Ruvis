"""Compare paired sets of browser benchmarks from test.py."""
import argparse
import json
import math
from pathlib import Path
from statistics import median


def check(before, after, ratio):
    if len(before) != len(after) or len(before) < 3 or not math.isfinite(ratio) or ratio < 1:
        raise ValueError("Use at least three paired runs and a finite ratio >= 1")
    errors = []
    for mode in ("drawing-software", "drawing-gpu", "canvas-software", "canvas-gpu"):
        runs = [sample[mode] for sample in before + after]
        if len({r["renderer"] for r in runs}) != 1:
            raise ValueError("Renderer mismatch for " + mode)
        for field in ("p95", "wasmBytes", "atlasBytesUploaded"):
            values = [r[field] for r in runs]
            if not all(math.isfinite(v) and (v >= 0 if field == "atlasBytesUploaded" else v > 0)
                       for v in values):
                raise ValueError("Invalid result for " + mode)
            old, new = median(values[:len(before)]), median(values[len(before):])
            print(mode, field, old, new)
            if new > old * (ratio if field == "p95" else 1):
                errors.append(mode + " " + field)
    return errors


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--before", nargs="+", required=True, type=Path)
    parser.add_argument("--after", nargs="+", required=True, type=Path)
    parser.add_argument("--ratio", type=float, default=1.20)
    args = parser.parse_args()
    failures = check(*[[json.loads(p.read_text()) for p in paths]
                       for paths in (args.before, args.after)], args.ratio)
    if failures:
        raise SystemExit("Regressions: " + ", ".join(failures))
