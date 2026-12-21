"""Run a repeatable hardware gate with a private cache per adapter and run."""
import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import time

from effect_report import report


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
    cache = folder / "programs"
    env = dict(os.environ, RUVIS_PROGRAM_CACHE=str(cache))
    rows = {}
    for name in ("cold", "disk", "prewarm", "repair", "device", "device-cold"):
        env["RUVIS_PROGRAM_CACHE"] = str(folder/"worker" if name=="prewarm" else cache)
        if name == "device-cold":
            env["RUVIS_PROGRAM_CACHE"] = str(folder / "device-worker")
        if name == "repair":
            # Damage one private fixture file. Never touch the user's cache.
            victim = next(cache.glob("ruvis-*.bin"))
            victim.write_bytes(b"truncated")
        args = [app, str(luid), "--startup"]
        if name.startswith("device"):
            args.append("--prepare-device")
        if name == "prewarm":
            args.append("--prewarm")
        log = folder / (name + ".log")
        err = run(args, log, env)
        if name=="prewarm":
            require("warm=[0, 4]" in err, err)
        if name == "device":
            require("device=[4, 0]" in err, err)
        if name == "device-cold":
            require("device=[0, 4]" in err, err)
        renderer, timings = report(log)
        hits, links = map(int, re.search(r"initial=\[(\d+), (\d+)\]", err).groups())
        require((hits, links) == {"cold": (0,4), "disk": (4,0), "prewarm": (4,0),
                                 "repair": (3,1), "device": (4,0), "device-cold": (4,0)}[name], err)
        row = {k:int(v) for k,v in re.findall(r"(\w+_us|scratch|approx_peak)=(\d+)", err)}
        if name=="prewarm":
            row["worker_us"]=int(re.search(r"warm=.* us=(\d+)",err).group(1))
        row.update(renderer=renderer, timings=timings, hits=hits, links=links,
                   blur_us=[float(t) for t in re.findall(r"median_us=([0-9.]+)", err)])
        require(row["scratch"] <= 128000000 and len(row["blur_us"]) == 2, err)
        require(row["scratch"] > 0 and "programs=[4, 0]" in err, err)
        if name.startswith("device"):
            row["inclusive_us"] = row["prepare_us"] + row["init_us"] + row["first_us"]
        rows[name] = row
    return rows


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("app", type=Path)
    parser.add_argument("adapters", nargs="+", type=int)
    parser.add_argument("--chrome")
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
            if rows["cold"]["first_us"] >= 200000 or rows["disk"]["init_us"] >= 30000:
                failures.append((key, "startup"))
        if rows["disk"]["timings"][2][0] >= rows["disk"]["timings"][0][0]:
            failures.append((key, "GPU slower than paired software"))
        if args.baseline:
            ref = previous[key]["disk"]
            if rows["disk"]["timings"][2][0] > ref["timings"][2][1]:
                failures.append((key, "median above baseline p90"))
    if args.chrome:
        log=root/"web.log"
        run([sys.executable,"-B","tools/effect_matrix.py",args.chrome,"--native"],log,os.environ)
        renderer,timings=report(log)
        require(not re.search("swiftshader|llvmpipe|warp|software",renderer,re.I),renderer)
        run([sys.executable,"-B","tools/effect_matrix.py",args.chrome,"--transparent"],root/"alpha.log",os.environ)
        data["web:"+renderer]=timings
        if args.baseline and timings[1][0] > previous["web:"+renderer][1][1]:
            failures.append((renderer, "WebGL submission median above baseline p90"))
    (root/"results.json").write_text(json.dumps(data,indent=2))
    require(not failures, failures)


if __name__ == "__main__":
    main()
