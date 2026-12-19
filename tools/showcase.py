"""Render the README examples and optionally measure software workloads."""
import argparse
import csv
import json
import os
from pathlib import Path
import re
import shutil
import statistics
import subprocess

ROOT = Path(__file__).resolve().parents[1]


def run(*args, cwd=ROOT, case=None):
    env = os.environ.copy()
    for key in ("RUVIS_STRESS_OUTPUT", "RUVIS_STRESS_CASE"):
        env.pop(key, None)
    if case is not None:
        env["RUVIS_STRESS_CASE"] = str(case)
    return subprocess.check_output(args, cwd=cwd, text=True, env=env)


def measure(bin_dir, output):
    rows = []
    for i in range(1, 6):
        for row in csv.DictReader(run(bin_dir / "baseline").splitlines()):
            if row["phase"] in {"first", "scroll", "edit", "batch100"}:
                rows.append((i, row["phase"], int(row["count"]), float(row["p50_us"]),
                             float(row["p95_us"]) if row["phase"] != "first" else None))
        lines = run(bin_dir / "settings", "--scroll")
        hit = re.search(r"scroll count=(\d+) median_us=([\d.]+) p95_us=([\d.]+)", lines)
        if not hit:
            raise ValueError(lines)
        rows.append((i, "history", int(hit[1]), float(hit[2]), float(hit[3])))
        for width, case in [(1920, None), (3840, 5)]:
            lines = run(bin_dir / "paint_stress", str(width), "60", case=case)
            seen = set()
            for line in lines.splitlines():
                data = dict(item.split("=", 1) for item in line.split())
                if data["renderer"] != "software" or int(data["width"]) != width:
                    raise ValueError(line)
                seen.add(int(data["case"]))
                rows.append((i, f"{width}-{data['case']}", int(data["frames"]),
                             int(data["p50_us"]), int(data["p95_us"])))
            if seen != (set(range(6)) if case is None else {case}):
                raise ValueError(lines)
    with (output / "timings.csv").open("w", newline="", encoding="utf8") as f:
        writer = csv.writer(f)
        writer.writerow(["run", "workload", "samples", "p50_us", "p95_us"])
        writer.writerows(rows)
    print("workload,median_p50_ms,median_p95_ms")
    for key in dict.fromkeys(r[1] for r in rows):
        samples = [r for r in rows if r[1] == key]
        if len(samples) != 5:
            raise ValueError(key)
        values = [f"{statistics.median(r[j] for r in samples) / 1000:.4f}"
                  if samples[0][j] is not None else "" for j in (3, 4)]
        print(key, *values, sep=",")


def main():
    args = argparse.ArgumentParser(description=__doc__)
    args.add_argument("--measure", action="store_true", help="run five software benchmark passes")
    options = args.parse_args()
    build = ["cargo", "build", "--release", "--locked", "-p", "ruvis",
             "--features", "desktop,authoring", "--example", "settings", "--example", "gallery"]
    if options.measure:
        build += ["--example", "baseline", "--example", "paint_stress"]
    subprocess.run(build, cwd=ROOT, check=True)
    target = Path(json.loads(run("cargo", "metadata", "--locked", "--no-deps",
                                 "--format-version", "1"))["target_directory"])
    binaries = target / "release" / "examples"
    output = target / "showcase"
    output.mkdir(parents=True, exist_ok=True)
    run(binaries / "settings", "--snapshot", cwd=output)
    shutil.copyfile(output / "target/settings.png", output / "settings.png")
    run(binaries / "gallery", output, cwd=output)
    print(output)
    if options.measure:
        measure(binaries, output)


if __name__ == "__main__":
    main()
