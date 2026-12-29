"""Check Vulkan startup, prepared device handoff and steady state per adapter.

Each sample is a fresh process. The repeat sample leaves system driver caches
intact. Prepared devices must be reused by the corresponding renderer.
"""
import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import time

from effect_report import report
from gpu_probe import require_hardware


def require(ok, message):
    if not ok:
        raise RuntimeError(message)


def run(command, log, env):
    with log.open("wb") as out, log.with_suffix(".err").open("wb") as err:
        subprocess.run(command, stdout=out, stderr=err, env=env, timeout=240, check=True)
    return log.with_suffix(".err").read_text()


def desktop(app, luid, root):
    folder = root / str(luid)
    folder.mkdir()
    rows = {}
    for name in ("cold", "repeat", "prewarm", "device", "device-repeat"):
        env = os.environ.copy()
        prepared = name.startswith("device")
        args = [app, str(luid), "--startup"]
        if prepared:
            args.append("--prepare-device")
        if name == "prewarm":
            args.append("--prewarm")
        log = folder / (name + ".log")
        err = run(args, log, env)
        renderer, timings = report(log)
        require_hardware(renderer)
        if rows:
            require(renderer == rows["cold"]["renderer"], "Vulkan adapter changed")
        require(re.findall(r"display_reused=(true|false)", err) == [str(prepared).lower()], err)
        row = {k: int(v) for k, v in re.findall(r"(\w+_us|scratch|approx_peak)=(\d+)", err)}
        if name == "prewarm":
            row["worker_us"] = int(re.search(r"warm=.* us=(\d+)", err).group(1))
        row.update(renderer=renderer, timings=timings, display_reused=prepared,
                   blur_us=[float(t) for t in re.findall(r"median_us=([0-9.]+)", err)])
        require(0 < row["scratch"] <= 128000000 and len(row["blur_us"]) == 2, err)
        if prepared:
            row["inclusive_us"] = row["prepare_us"] + row["init_us"] + row["first_us"]
        rows[name] = row
    return rows


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("app", type=Path)
    parser.add_argument("adapters", nargs="+", type=int)
    parser.add_argument("--baseline", type=Path)
    parser.add_argument("--startup-targets", action="store_true")
    args = parser.parse_args()
    require(__debug__, "Run without Python -O so exact checks remain active")
    root = Path(os.environ.get("CARGO_TARGET_DIR","target")).resolve()/"gpu-start"/str(time.time_ns())
    root.mkdir(parents=True)
    print(root, flush=True)
    data = {}
    failures = []
    previous = json.loads(args.baseline.read_text()) if args.baseline else {}
    for adapter in args.adapters:
        rows = desktop(args.app.resolve(),adapter,root)
        key = rows["cold"]["renderer"]
        require(key not in data, "duplicate renderer")
        data[key] = rows
        if args.startup_targets:
            if rows["cold"]["first_us"] >= 200000 or rows["repeat"]["init_us"] >= 30000:
                failures.append((key, "startup"))
        if rows["repeat"]["timings"][2][0] >= rows["repeat"]["timings"][0][0]:
            failures.append((key, "GPU slower than paired software"))
        if args.baseline:
            ref = previous[key]["repeat"]
            if rows["repeat"]["timings"][2][0] > ref["timings"][2][1]:
                failures.append((key, "median above baseline p90"))
    (root/"results.json").write_text(json.dumps(data,indent=2))
    require(not failures, failures)


if __name__ == "__main__":
    main()
