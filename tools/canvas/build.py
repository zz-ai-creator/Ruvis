"""Build the offscreen Canvas2D matrix for browser verification."""
import os
import sys
import shutil

from pathlib import Path

target = Path(os.environ.get("CARGO_TARGET_DIR", "target")).resolve()
site = target / "canvas"
site.mkdir(parents=True, exist_ok=True)
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from browser_build import build

build(site, "canvas_matrix")
for name in ['index.html', 'worker.js', '../settings/InterVariable.ttf', '../settings/Inter-LICENSE']:
    shutil.copy(Path(__file__).parent / name, site)
print(site)
