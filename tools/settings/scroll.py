"""Alternate identical Release Settings --scroll workloads, retaining each sample."""
import argparse
import json
import os
from pathlib import Path
import re
import statistics
import subprocess
import time

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("baseline", type=Path)
parser.add_argument("candidate", type=Path)
parser.add_argument("--rounds", type=int, default=11)
parser.add_argument("--target", action="store_true")
args = parser.parse_args()
if not __debug__ or args.rounds < 1:
    raise ValueError("Enable assertions and run at least one round")
root = Path(os.environ.get("CARGO_TARGET_DIR", "target")) / "settings-scroll" / str(time.time_ns())
root.mkdir(parents=True)
print(root)
bins = {"baseline": args.baseline, "candidate": args.candidate}
samples = {k: [] for k in bins}
for i in range(args.rounds):
    for k in (reversed(bins) if i % 2 else bins):
        log = subprocess.check_output([str(bins[k].resolve()), "--scroll"], timeout=60, text=True)
        (root / f"{k}-{i}.log").write_text(log)
        assert "history records=100000 slots=7" in log
        match = re.search(r"scroll count=300 median_us=([\d.]+) p95_us=([\d.]+) p99_us=([\d.]+)", log)
        assert match, log
        samples[k].append(list(map(float, match.groups())))
medians = {k: list(map(statistics.median, zip(*values))) for k, values in samples.items()}
gain = 1 - medians["candidate"][0] / medians["baseline"][0]
(root / "summary.json").write_text(json.dumps(dict(us=medians, gain=gain, rounds=samples), indent=2))
print(medians, gain)
if args.target:
    assert gain >= 0.20, gain
