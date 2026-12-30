"""Select verified rust-skia release archives without enabling extra Cargo features."""
import hashlib
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import tomllib


VERSION = "0.157.0"
REVISION = "30669978c3f39a73e8a7"
WINDOWS = "x86_64-pc-windows-msvc"
WEB = "wasm32-unknown-emscripten"
UI = "jpegd-jpege-pdf-svg-textlayout-webpd-webpe"
# These are the published SDK supersets with WebP and SVG. Cargo still
# selects the libraries, and the browser uses the CPU renderer exclusively.
ARCHIVES = {
    WINDOWS: ("ganesh-jpegd-jpege-pdf-svg-textlayout-vulkan-webpd-webpe",
              "a2dbd247fb6c8145826d77fea4653f2e0ebbf6ed61fb4f5d17197e4d9ecf6ee7"),
    WEB: ("ganesh-gl-" + UI,
          "717f5439343aa227848881c985a3dea512fcbeef47409dba3b780a983b40a203"),
}


def prepare(mode, directory):
    targets = {"windows": [WINDOWS], "web": [WEB], "web-docs": [WINDOWS, WEB]}[mode]
    for target in targets:
        features, expected = ARCHIVES[target]
        url = (f"https://github.com/rust-skia/skia-binaries/releases/download/{VERSION}/"
               f"skia-binaries-{REVISION}-{target}-{features}.tar.gz")
        # Windows cross-rustdoc builds two skia-bindings packages. Its ICU
        # build dependency must get the host SDK, never the Emscripten one.
        path = directory / f"{REVISION}-{target}-{UI}.tar.gz"
        print(f"Fetching {url}", file=sys.stderr)
        subprocess.run(["curl", "-fsSL", "--retry", "3", "-o", str(path), url], check=True)
        with path.open("rb") as stream:
            if hashlib.file_digest(stream, "sha256").hexdigest() != expected:
                raise ValueError(f"Skia SDK checksum mismatch for {target}")
    if mode == "web-docs":
        path = directory / "{key}.tar.gz"
    # rust-skia strips a literal file://, including on Windows.
    return "file://" + path.as_posix()


if __name__ == "__main__":
    packages = tomllib.loads(Path("Cargo.lock").read_text("utf8"))["package"]
    if [p["version"] for p in packages if p["name"] == "skia-bindings"] != [VERSION]:
        raise SystemExit("Update the CI SDK pins to match skia-bindings in Cargo.lock")
    folder = Path(tempfile.mkdtemp(prefix="skia-", dir=os.environ["RUNNER_TEMP"]))
    print("SKIA_BINARIES_URL=" + prepare(sys.argv[1], folder))
