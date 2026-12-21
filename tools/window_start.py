"""Compare real first presentations. Keep diagnostic readback out of timed runs."""
import argparse
import json
import math
import os
from pathlib import Path
import re
import shutil
import statistics
import subprocess
import time


def require(ok, message):
    if not ok:
        raise RuntimeError(message)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("app", type=Path)
    parser.add_argument("adapters", nargs="+", type=int)
    parser.add_argument("--rounds", type=int, default=5)
    args = parser.parse_args()
    require(args.rounds >= 1, "positive rounds required")
    root = Path(os.environ.get("CARGO_TARGET_DIR", "target")).resolve() / "window-start" / str(time.time_ns())
    root.mkdir(parents=True)
    print(root, flush=True)
    # A separate executable directory guarantees no private ANGLE libraries.
    missing = root / "no-angle"
    missing.mkdir()
    isolated = missing / "probe.exe"
    shutil.copyfile(args.app, isolated)
    p = subprocess.run([isolated, str(args.adapters[0]), "--window", "--expect-missing-angle",
                        "--verify-frame"], cwd=missing, capture_output=True, timeout=60)
    require(p.returncode == 0 and b"renderer=None" in p.stdout, p.stderr)
    report = {}
    renderers = set()
    for luid in args.adapters:
        folder = root / str(luid)
        folder.mkdir()
        def run(name, cache, *flags, trace=False):
            stage = folder / name
            stage.mkdir()
            env = dict(os.environ, RUVIS_PROGRAM_CACHE=str(folder / cache))
            env.pop("RUVIS_ANGLE_TRACE", None)
            if trace:
                env["RUVIS_ANGLE_TRACE"] = "1"
            p = subprocess.run([args.app.resolve(), str(luid), "--window", *flags],
                               cwd=stage, capture_output=True, timeout=60, env=env)
            (stage / "stdout.log").write_bytes(p.stdout)
            (stage / "stderr.log").write_bytes(p.stderr)
            rows = re.findall(rb"window=(\d+) first_us=(\d+) size=(\[\d+, \d+\]) renderer=(.+)", p.stdout)
            expected = [0, 1, 2] if "--multi" in flags else [0]
            require(p.returncode == 0 and sorted(int(r[0]) for r in rows) == expected, stage)
            for idx, elapsed, size, renderer in rows:
                sw = "--software" in flags or int(idx) == 1
                require((renderer.strip() == b"None") if sw else b"Direct3D11" in renderer, stage)
            return next((int(us), size.decode(), gpu.decode().strip())
                        for i, us, size, gpu in rows if i == b"0")

        verify = "--verify-frame"
        _, dims, renderer = run("reference", "disk", "--sync", verify)
        require(renderer not in renderers, renderer)
        renderers.add(renderer)
        ref = (folder / "reference/first-0.rgba").read_bytes()
        for name, flags in [("prepared", []), ("multi", ["--multi"])]:
            run(name, name + "-cache", *flags, verify, trace=True)
            log = (folder / name / "stderr.log").read_text()
            require(log.count("angle context ") == (3 if flags else 2), name)
            for idx in ([0, 2] if flags else [0]):
                require((folder / name / f"first-{idx}.rgba").read_bytes() == ref, name)
        run("basic", "basic-cache", "--basic", trace=True)
        log = (folder / "basic/stderr.log").read_text()
        require(log.count("angle context ") == 2 and "angle effects " not in log, log)
        run("software", "no-cache", "--software", trace=True)
        require("angle " not in (folder / "software/stderr.log").read_text(), "software opened ANGLE")

        samples = {}
        for i in range(args.rounds):
            for state in ("cold", "disk"):
                for mode in (("auto", "sync") if i % 2 else ("sync", "auto")):
                    key = state + "-" + mode
                    name = f"{key}-{i}"
                    flags = ["--sync"] if mode == "sync" else []
                    us, size, gpu = run(name, "disk" if state == "disk" else name + "-cache", *flags)
                    require((size, gpu) == (dims, renderer), name)
                    samples.setdefault(key, []).append(us)
            samples.setdefault("software", []).append(run(f"sw-{i}", "no-cache", "--software")[0])
        report[renderer] = {k: dict(samples_us=v, median_us=statistics.median(v),
                                    p90_us=sorted(v)[math.ceil(.9 * len(v)) - 1])
                            for k, v in samples.items()}
        print(renderer, dims, report[renderer], flush=True)
        (root / "results.json").write_text(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
