"""Rotate fresh Vulkan processes. Diagnostic only, always run gpu_start.py separately."""
import argparse
import json
import math
import os
import re
import statistics
import time
from pathlib import Path

from gpu_start import report, require, run
from gpu_probe import check_contexts, require_hardware, stages


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("apps", type=Path, nargs="+")
    parser.add_argument("--adapters", type=int, nargs="+", required=True)
    parser.add_argument("--cycles", type=int, default=1,
                        help="complete rotations of every build through every position")
    args = parser.parse_args()
    require(args.cycles > 0, "Positive rotation count required")
    require(__debug__, "Do not disable pixel assertions")
    apps = [p.resolve(strict=True) for p in args.apps]
    require(len(apps) >= 2 and len(set(apps)) == len(apps), "Provide distinct builds")
    require(len({p.name for p in apps}) == 1, "Use identical executable names")
    require(len(set(args.adapters)) == len(args.adapters), "Duplicate adapter")
    root = Path(os.environ.get("CARGO_TARGET_DIR", "target")).resolve()
    root = root / "gpu-compare" / str(time.time_ns())
    root.mkdir(parents=True)
    print(root, flush=True)
    samples = {str(app): {key: [] for key in args.adapters} for app in apps}
    renderers = {}
    for turn in range(len(apps) * args.cycles):
        offset = turn % len(apps)
        for app in apps[offset:] + apps[:offset]:
            for adapter in args.adapters:
                folder = root / f"{turn}-{apps.index(app)}-{adapter}"
                folder.mkdir()
                env = dict(os.environ, RUVIS_SKIA_GPU_TRACE="1")
                log = folder / "frames.log"
                err = run([app, str(adapter), "--startup"], log, env)
                renderer, timings = report(log)
                require(renderers.setdefault(adapter, renderer) == renderer, "Adapter changed")
                require_hardware(renderer)
                require("initial=[0, 0]" in err and "display_reused=false" in err, err)
                # A second context is created by the recovery test after timing.
                startup = err.split("submit_us=", 1)[0]
                check_contexts(startup, [False])
                row = {k: int(re.search(k + r"=(\d+)", err)[1])
                       for k in ("init_us", "submit_us", "first_us")}
                row.update({key + "_us": us for key, us in stages(startup)})
                row["wait_us"] = row["first_us"] - row["submit_us"]
                row["total_us"] = row["init_us"] + row["first_us"]
                row["finish_ms"] = timings[2][0]
                row["finish_p90_ms"] = timings[2][1]
                samples[str(app)][adapter].append(row)
    require(len(set(renderers.values())) == len(args.adapters), "Duplicate renderer")
    medians = {app: {key: {k: statistics.median(row[k] for row in rows)
                           for k in rows[0]} for key, rows in by_device.items()}
               for app, by_device in samples.items()}
    # Compute percentiles on per-process totals, never sum phase percentiles.
    p90 = {app: {key: {k: sorted(row[k] for row in rows)[math.ceil(.9 * len(rows)) - 1]
                       for k in rows[0]} for key, rows in by_device.items()}
           for app, by_device in samples.items()}
    data = dict(renderers=renderers, samples=samples, medians=medians, p90=p90)
    (root / "results.json").write_text(json.dumps(data, indent=2), encoding="utf-8")
    print(json.dumps(medians, indent=2))


if __name__ == "__main__":
    main()
