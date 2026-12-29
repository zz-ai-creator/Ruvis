"""Alternate two paint_stress executables under a single host name."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

from gpu_probe import require_hardware
from icu_copy import copy_icu

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("before", type=Path)
parser.add_argument("after", type=Path)
parser.add_argument("--adapter", action="append", default=[])
parser.add_argument("--cases", type=int, choices=range(6), nargs="+", default=[0, 1, 2, 4])
parser.add_argument("--frames", type=int, default=64)
parser.add_argument("--rounds", type=int, default=2)
args = parser.parse_args()
if args.frames < 2 or args.rounds < 1:
    parser.error("request at least two frames and one round")
target = Path(os.environ.get("CARGO_TARGET_DIR", "target")).resolve()
target.mkdir(parents=True, exist_ok=True)
out = Path(tempfile.mkdtemp(prefix="paint-pairs-", dir=target))
host = out / ("stress.exe" if os.name == "nt" else "stress")
print(out, flush=True)
builds = [args.before, args.after]
hashes = [hashlib.sha256(p.read_bytes()).hexdigest() for p in builds]
if len(set(hashes)) != 2:
    parser.error("both builds have identical bytes")
if os.name == "nt":
    for build in builds:
        copy_icu(build.parent, out)
env = os.environ.copy()
env.pop("RUVIS_STRESS_OUTPUT", None)
results = []
failed = False
for width in (1920, 3840):
    for adapter in ["software", *args.adapter]:
        cmd = [host, str(width), str(args.frames)]
        if adapter != "software":
            cmd.append(str(int(adapter)))
        for case in args.cases:
            env["RUVIS_STRESS_CASE"] = str(case)
            pair = []
            for turn in range(args.rounds):
                for idx in ([0, 1] if turn % 2 == 0 else [1, 0]):
                    shutil.copy2(builds[idx], host)
                    process = subprocess.run(cmd, env=env, capture_output=True, text=True)
                    row = dict(width=width, adapter=adapter, case=case, build=idx, turn=turn)
                    if process.returncode:
                        row.update(error=process.stderr, status=process.returncode)
                    else:
                        fields, renderer = process.stdout.strip().split(" renderer=")
                        if adapter != "software":
                            require_hardware(renderer)
                        row.update({k: int(v) for k, v in (s.split("=") for s in fields.split())})
                        row.update(renderer=renderer)
                    pair.append(row)
            same = (all("hash" in r for r in pair)
                    and len({(r["renderer"], r["hash"]) for r in pair}) == 1)
            failed |= not same
            results.append(dict(exact=same, runs=pair))
            (out / "report.json").write_text(
                json.dumps(dict(binaries=hashes, results=results), indent=2), encoding="utf8")
            print(width, adapter, case, same, [r.get("p50_us") for r in pair], flush=True)
if failed:
    raise SystemExit("Renderer, execution or pixel mismatch. See report.json.")
