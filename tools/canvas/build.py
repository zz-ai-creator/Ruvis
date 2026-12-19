"""Build the offscreen Canvas2D matrix for browser verification."""
import os
import shutil
import subprocess
from pathlib import Path

target = Path(os.environ.get("CARGO_TARGET_DIR", "target")).resolve()
site = target / "canvas"
site.mkdir(parents=True, exist_ok=True)
for feature in ("ui", "webgl2"):
    subprocess.run(
        ["cargo", "build", "--locked", "--release", "-p", "ruvis", "--example",
         "canvas_matrix", "--target", "wasm32-unknown-unknown", "--features", feature],
        check=True,
    )
    shutil.copyfile(
        target / "wasm32-unknown-unknown/release/examples/canvas_matrix.wasm",
        site / (feature + ".wasm"),
    )
for path in ("tools/canvas/index.html", "tools/canvas/worker.js",
             "tools/settings/InterVariable.ttf", "tools/settings/Inter-LICENSE",
             "tools/settings/webgl.js",
             "crates/ruvis-gles/src/quad.vert", "crates/ruvis-gles/src/quad.frag"):
    shutil.copy(path, site)
print(site)
