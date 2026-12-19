"""Build the shared drawing example for browser verification."""
import os
import shutil
import subprocess
from pathlib import Path

target = Path(os.environ.get("CARGO_TARGET_DIR", "target")).resolve()
site = target / "path-frames"
site.mkdir(parents=True, exist_ok=True)
for feature in ("ui", "webgl2"):
    subprocess.run(
        ["cargo", "build", "--locked", "--release", "-p", "ruvis", "--example",
         "path_frames", "--target", "wasm32-unknown-unknown", "--features", feature],
        check=True,
    )
    shutil.copyfile(
        target / "wasm32-unknown-unknown/release/examples/path_frames.wasm",
        site / (feature + ".wasm"),
    )
for path in ("tools/path_frames/index.html", "tools/settings/webgl.js",
             "crates/ruvis-gles/src/quad.vert", "crates/ruvis-gles/src/quad.frag"):
    shutil.copy(path, site)
print(site)
