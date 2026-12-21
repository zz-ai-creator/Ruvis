"""Run the existing desktop effect gates in alternating order, keeping failed observations."""
import argparse
import json
import re
import os
from pathlib import Path
import statistics
import subprocess
import sys
import time

p = argparse.ArgumentParser(description=__doc__)
p.add_argument("base", type=Path)
p.add_argument("candidate", type=Path)
p.add_argument("reference", type=Path)
p.add_argument("adapters", nargs="+", type=int)
p.add_argument("--trace", action="store_true", help="record ANGLE driver phases separately")
p.add_argument("--pairs", type=int, default=2)
a = p.parse_args()
if not __debug__ or a.pairs < 2 or a.pairs % 2:
    p.error("Enable assertions and use an even number of pairs")
root = Path(os.environ.get("CARGO_TARGET_DIR", "target")).resolve() / "device-pairs" / str(time.time_ns())
root.mkdir(parents=True)
print(root, flush=True)
runs = []
series = {}
for pair in range(a.pairs):
    for label in (["base", "candidate"] if pair % 2 == 0 else ["candidate", "base"]):
        log = root / f"{pair}-{label}.log"
        with log.open("wb") as out:
            result = subprocess.run([sys.executable, "-B", str(Path(__file__).with_name("gpu_start.py")),
                                     str(getattr(a, label)), *map(str, a.adapters),
                                     "--startup-targets", "--baseline", str(a.reference)],
                                    stdout=out, stderr=subprocess.STDOUT,
                                    env=dict(os.environ, RUVIS_ANGLE_TRACE="1") if a.trace else None)
        path = Path(log.read_text().splitlines()[0]) / "results.json"
        runs.append(dict(label=label, code=result.returncode, path=str(path)))
        (root / "runs.json").write_text(json.dumps(runs, indent=2))
        # An incomplete probe cannot participate in a paired comparison.
        data = json.loads(path.read_text())
        if series and series.keys() != data.keys():
            raise ValueError("Device identity changed")
        for device, row in data.items():
            # Resolve by renderer identity rather than relying on JSON ordering.
            folders = [path.parent / str(adapter) for adapter in a.adapters]
            folder, = [f for f in folders if (f / "disk.log").read_text().splitlines()[0] == device]
            lines = (folder / "disk.log").read_text().splitlines()[13:]
            assert len(lines) == 40
            finish = sorted(int(line.split()[-1]) / 1e6 for line in lines)
            phases = {}
            if a.trace:
                phases = dict(re.findall(r"^angle ([a-z-]+) (\d+) us$", (folder / "disk.err").read_text(), re.M))
                assert "initialize" in phases
            values = [row["disk"]["init_us"]/1000, row["cold"]["first_us"]/1000,
                      row["disk"]["timings"][2][0], row["device"]["prepare_us"]/1000,
                      row["device"]["init_us"]/1000, finish[35], finish[37], finish[-1]]
            if a.trace:
                values.append(int(phases["initialize"]) / 1000)
            series.setdefault(device, {}).setdefault(label, []).append(values)
        print(pair, label, result.returncode, flush=True)
summary = {device: {key: list(map(statistics.median, zip(*samples))) for key, samples in groups.items()}
           for device, groups in series.items()}
(root / "summary.json").write_text(json.dumps(dict(columns_ms=["disk_init", "cold_first", "steady",
    "worker", "prepared_open", "steady_p90", "steady_p95", "steady_max"] +
    (["egl_initialize"] if a.trace else []), samples=series, medians=summary), indent=2))
sys.exit(int(any(run["code"] for run in runs)))
