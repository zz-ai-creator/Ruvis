"""Compare real first presentations. Keep diagnostic readback out of timed runs."""
import argparse
import json
import math
import os
from pathlib import Path
import re
import statistics
import subprocess
import time

from gpu_probe import check_contexts, require_hardware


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
    # Exercise loader failure in just this child. Keep the system loader intact.
    missing = root / "no-vulkan"
    missing.mkdir()
    p = subprocess.run([args.app.resolve(), str(args.adapters[0]), "--window",
                        "--expect-missing-skia-gpu", "--verify-frame"], cwd=missing,
                       env=dict(os.environ, RUVIS_DISABLE_VULKAN="1"), capture_output=True, timeout=60)
    (missing / "stdout.log").write_bytes(p.stdout)
    (missing / "stderr.log").write_bytes(p.stderr)
    require(p.returncode == 0 and b"renderer=None" in p.stdout, p.stderr)
    report = {}
    renderers = set()
    for luid in args.adapters:
        folder = root / str(luid)
        folder.mkdir()
        def run(name, *flags, trace=False):
            stage = folder / name
            stage.mkdir()
            env = os.environ.copy()
            env.pop("RUVIS_SKIA_GPU_TRACE", None)
            if trace:
                env["RUVIS_SKIA_GPU_TRACE"] = "1"
            p = subprocess.run([args.app.resolve(), str(luid), "--window", *flags],
                               cwd=stage, capture_output=True, timeout=60, env=env)
            (stage / "stdout.log").write_bytes(p.stdout)
            (stage / "stderr.log").write_bytes(p.stderr)
            rows = re.findall(rb"window=(\d+) first_us=(\d+) size=(\[\d+, \d+\]) renderer=(.+)", p.stdout)
            expected = [0, 1, 2] if "--multi" in flags else [0]
            require(p.returncode == 0 and sorted(int(r[0]) for r in rows) == expected, stage)
            devices = set()
            for idx, elapsed, size, renderer in rows:
                sw = "--software" in flags or int(idx) == 1
                if sw:
                    require(renderer.strip() == b"None", stage)
                else:
                    require_hardware(renderer.decode())
                    devices.add(renderer.strip())
            require(len(devices) == int("--software" not in flags), stage)
            return next((int(us), size.decode(), gpu.decode().strip())
                        for i, us, size, gpu in rows if i == b"0")

        verify = "--verify-frame"
        _, dims, renderer = run("reference", "--sync", verify, trace=True)
        check_contexts((folder / "reference/stderr.log").read_text(), [False])
        require(renderer not in renderers, renderer)
        renderers.add(renderer)
        ref = (folder / "reference/first-0.rgba").read_bytes()
        w, h = json.loads(dims)
        require(len(ref) == w * h * 4 and len(ref) > 0, folder)
        for name, flags in [("prepared", []), ("multi", ["--multi"])]:
            require(run(name, *flags, verify, trace=True)[1:] == (dims, renderer), name)
            log = (folder / name / "stderr.log").read_text()
            check_contexts(log, [True, True] if flags else [True])
            for idx in ([0, 2] if flags else [0]):
                require((folder / name / f"first-{idx}.rgba").read_bytes() == ref, name)
        run("basic", "--basic", trace=True)
        log = (folder / "basic/stderr.log").read_text()
        check_contexts(log, [True])
        require("skia_gpu effects " not in log, log)
        run("software", "--software", verify, trace=True)
        require("skia_gpu " not in (folder / "software/stderr.log").read_text(), "software opened Vulkan")
        if luid == args.adapters[0]:
            require((folder / "software/first-0.rgba").read_bytes() ==
                    (missing / "first-0.rgba").read_bytes(), "fallback differs from software")

        samples = {}
        for i in range(args.rounds):
            for state in ("first", "repeat"):
                for mode in (("auto", "sync") if i % 2 else ("sync", "auto")):
                    key = state + "-" + mode
                    name = f"{key}-{i}"
                    flags = ["--sync"] if mode == "sync" else []
                    us, size, gpu = run(name, *flags)
                    require((size, gpu) == (dims, renderer), name)
                    samples.setdefault(key, []).append(us)
            samples.setdefault("software", []).append(run(f"sw-{i}", "--software")[0])
        report[renderer] = {k: dict(samples_us=v, median_us=statistics.median(v),
                                    p90_us=sorted(v)[math.ceil(.9 * len(v)) - 1])
                            for k, v in samples.items()}
        print(renderer, dims, report[renderer], flush=True)
        (root / "results.json").write_text(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
