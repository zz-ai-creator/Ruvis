"""Build a relocatable demo under the Cargo target directory."""

import os
import sys
from pathlib import Path
import shutil


profile = "release" if "--release" in sys.argv else "debug"
target = Path(os.environ.get("CARGO_TARGET_DIR", "target")).resolve()
site = target / "settings"
site.mkdir(exist_ok=True, parents=True)
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from browser_build import build

build(site, "web_settings", release=profile == "release")
for name in ['index.html', 'host.js', 'InterVariable.ttf', 'Inter-LICENSE']:
    shutil.copy(Path(__file__).parent / name, site)
print(site)
