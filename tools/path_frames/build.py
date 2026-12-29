"""Build the shared drawing example for browser verification."""
import os
import sys
import shutil

from pathlib import Path

target = Path(os.environ.get("CARGO_TARGET_DIR", "target")).resolve()
site = target / "path-frames"
site.mkdir(parents=True, exist_ok=True)
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from browser_build import build

build(site, "path_frames")
for name in ['index.html']:
    shutil.copy(Path(__file__).parent / name, site)
print(site)
