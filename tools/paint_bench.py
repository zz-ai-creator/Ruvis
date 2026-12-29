"""Compare two release builds of the same paint_bench workload."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
from statistics import median
import subprocess
import tempfile

from gpu_probe import require_hardware
from icu_copy import copy_icu


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path)
    parser.add_argument("--adapter", action="append", default=[])
    parser.add_argument("--rounds", type=int, default=3)
    args = parser.parse_args()
    if args.rounds < 1:
        parser.error("rounds must be positive")
    root = Path(__file__).resolve().parents[1] / "target"
    root.mkdir(exist_ok=True)
    out = Path(tempfile.mkdtemp(prefix="paint-", dir=root))
    print(out, flush=True)
    host = out / ("paint_bench.exe" if os.name == "nt" else "paint_bench")
    env = os.environ.copy()
    env.pop("RUVIS_BENCH_CAPTURE", None)
    builds = [args.before, args.after]
    if os.name == "nt":
        for build in builds:
            copy_icu(build.parent, out)
    report = {"builds": [hashlib.sha256(p.read_bytes()).hexdigest() for p in builds]}
    for adapter in ["software", *args.adapter]:
        cmd = [host] if adapter == "software" else [host, str(int(adapter))]
        rows = [[], []]
        hashes = []
        for turn in range(args.rounds + 1):
            for index in ([0, 1] if turn % 2 == 0 else [1, 0]):
                shutil.copy2(builds[index], host)
                if turn == 0:
                    path = out / f"{adapter}-{index}.rgba"
                    subprocess.run(cmd, check=True, env=dict(env, RUVIS_BENCH_CAPTURE=str(path)))
                    if path.stat().st_size != 4 * 180 * 128 * 128 * 4:
                        raise ValueError("incomplete frame capture")
                    hashes.append(hashlib.sha256(path.read_bytes()).hexdigest())
                    continue
                text = subprocess.check_output(cmd, text=True, env=env)
                batch = {}
                for line in text.splitlines():
                    fields, renderer = line.split(" renderer=")
                    if adapter != "software":
                        require_hardware(renderer)
                    record = dict(field.split("=") for field in fields.split())
                    name = record.pop("case")
                    batch[name] = dict(
                        {k: int(v) for k, v in record.items()}, renderer=renderer)
                if set(batch) != {"scene", "drawing", "canvas", "program"}:
                    raise ValueError("incomplete benchmark")
                rows[index].append(batch)
            if turn == 0 and hashes[0] != hashes[1]:
                raise ValueError(f"{adapter}: frame mismatch, captures retained")
        report[adapter] = {"sha256": hashes, "runs": rows}
        (out / "results.json").write_text(json.dumps(report, indent=2), encoding="utf8")
        for name in rows[0][0]:
            if len({r[name]["renderer"] for group in rows for r in group}) != 1:
                raise ValueError("renderer changed")
            print(adapter, name, [[median(r[name][k] for r in group)
                                   for k in ("p50_ns", "p95_ns", "upload", "atlas")]
                                  for group in rows], flush=True)


if __name__ == "__main__":
    main()
