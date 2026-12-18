"""Stage an ANGLE pair from a single trusted Chrome distribution for CI only."""
from pathlib import Path
import ctypes
import hashlib
import shutil
import sys

chrome = Path(sys.argv[1]).resolve()
dest = Path(sys.argv[2]).resolve()
root = chrome.parent
if sys.platform == "darwin":
    # Hosted Chrome archives can omit the outer .app directory.
    root = next(parent for parent in chrome.parents if parent.name == "Contents")
suffix = {"win32": ".dll", "linux": ".so", "darwin": ".dylib"}[sys.platform]
for egl in sorted(root.rglob("libEGL" + suffix)):
    gles = egl.with_name("libGLESv2" + suffix)
    if gles.is_file():
        for lib in (gles, egl):
            print(lib.name, hashlib.sha256(lib.read_bytes()).hexdigest())
            shutil.copyfile(lib, dest / lib.name)
        # Check the standard public exports independently of GPU availability.
        libraries = [ctypes.CDLL(str(dest / lib.name)) for lib in (gles, egl)]
        for library, entry in zip(libraries, ("glGetString", "eglGetProcAddress")):
            getattr(library, entry)
            print("Resolved", entry)
        break
else:
    raise SystemExit("Missing matched ANGLE libraries")
