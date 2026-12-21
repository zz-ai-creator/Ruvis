"""Build a relocatable demo under the Cargo target directory."""

import os
import sys
from pathlib import Path
import shutil
import subprocess

profile = "release" if "--release" in sys.argv else "debug"
target = Path(os.environ.get("CARGO_TARGET_DIR", "target")).resolve()
site = target / "settings"
site.mkdir(exist_ok=True, parents=True)
for feature in ["ui", "webgl2"]:
    subprocess.run(
        [
            "cargo",
            "build",
            *(["--release"] if profile == "release" else []),
            "--locked",
            "-p",
            "ruvis",
            "--example",
            "web_settings",
            "--target",
            "wasm32-unknown-unknown",
            "--features",
            feature,
        ],
        check=True,
    )
    shutil.copyfile(
        target / f"wasm32-unknown-unknown/{profile}/examples/web_settings.wasm",
        site / (feature + ".wasm"),
    )
for name in ["index.html", "host.js", "webgl.js", "InterVariable.ttf", "Inter-LICENSE"]:
    shutil.copyfile(Path(__file__).with_name(name), site / name)
for name in ["quad.vert", "quad.frag"]:
    shutil.copyfile(Path("crates/ruvis-gles/src") / name, site / name)
print(site)
