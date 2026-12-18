"""Build a relocatable demo under the Cargo target directory."""

import os
from pathlib import Path
import shutil
import subprocess

target = Path(os.environ.get("CARGO_TARGET_DIR", "target")).resolve()
site = target / "settings"
site.mkdir(exist_ok=True, parents=True)
for feature in ["ui", "webgl2"]:
    subprocess.run(
        [
            "cargo",
            "build",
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
        target / "wasm32-unknown-unknown/debug/examples/web_settings.wasm",
        site / (feature + ".wasm"),
    )
for name in ["index.html", "host.js", "webgl.js", "InterVariable.ttf", "Inter-LICENSE"]:
    shutil.copyfile(Path(__file__).with_name(name), site / name)
for name in ["quad.vert", "quad.frag"]:
    shutil.copyfile(Path("crates/ruvis-gles/src") / name, site / name)
print(site)
