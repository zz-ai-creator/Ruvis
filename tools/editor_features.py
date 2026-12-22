"""Measure the same frame example with shared prebuilt dependencies."""
from pathlib import Path
import argparse
import json
import os
import subprocess
import time

root = Path(__file__).resolve().parents[1]
target = Path(os.environ.get("CARGO_TARGET_DIR", root / "target"))
exe = target / "release/examples" / ("frame.exe" if os.name == "nt" else "frame")
profiles = ["window", "window,text-input", "window,large-editor"]


def build(features):
    cmd = ["cargo", "build", "--locked", "-p", "ruvis", "--release",
           "--example", "frame", "--no-default-features", "--features", features]
    start = time.perf_counter()
    subprocess.run(cmd, cwd=root, check=True)
    return round(time.perf_counter() - start, 3)


if __name__ == "__main__":
    os.chdir(root)
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--reverse", action="store_true", help="Build largest first")
    args = parser.parse_args()
    for features in reversed(profiles) if args.reverse else profiles:
        seconds = build(features)
        size = exe.stat().st_size
        warm = build(features)
        subprocess.run([exe], check=True, timeout=30)
        print(json.dumps(dict(features=features, bytes=size, build_s=seconds,
                              warm_s=warm)), flush=True)
