"""Build a matched Emscripten module and browser loader for one Ruvis example."""

import os
from pathlib import Path
import shutil
import subprocess
import sys

TOOLS = Path(__file__).resolve().parent
TARGET = "wasm32-unknown-emscripten"
# The prebuilt Emscripten Skia SDK includes WebP. Match its feature set
# explicitly here and in the browser docs, independently of the native UI.
SDK_FEATURES = ("ui", "skia-safe/textlayout", "skia-webp")
SITES = {"settings", "canvas", "path-frames", "editor-matrix", "effect-matrix"}


def install_module(site, src):
    script = ".mjs" if src.with_suffix(".mjs").is_file() else ".js"
    for ext, suffix in [(script, ".mjs"), (".wasm", ".wasm")]:
        source = src.with_suffix(ext)
        destination = site / ("ui" + suffix)
        if source.resolve() != destination.resolve():
            shutil.copyfile(source, destination)
    shutil.copyfile(TOOLS / "settings/runtime.js", site / "runtime.js")
    # A reused Cargo output may still contain the retired generated module.
    # Only remove known regular files in a managed site after installation.
    target = Path(os.environ.get("CARGO_TARGET_DIR", "target")).resolve()
    if site.name in SITES and site.resolve() == target / site.name:
        for name in ("webgl2.wasm", "webgl2.mjs", "webgl.js"):
            obsolete = site / name
            if not obsolete.is_symlink() and obsolete.is_file():
                obsolete.unlink()


def build(site, example, *, release=True, extra=()):
    """Keep CPU-only builds free of browser graphics context requirements."""
    target = Path(os.environ.get("CARGO_TARGET_DIR", "target")).resolve()
    site.mkdir(exist_ok=True, parents=True)
    profile = "release" if release else "debug"
    features = [*SDK_FEATURES, *extra]
    linker = target / ("skia-link.exe" if sys.platform == "win32" else "skia-link")
    source = TOOLS / "skia_link.rs"
    if not linker.exists() or linker.stat().st_mtime_ns < source.stat().st_mtime_ns:
        subprocess.run(["rustc", "--edition=2024", str(source), "-o", str(linker)], check=True)
    args = [
        "cargo", "rustc", "--locked", "-p", "ruvis", "--example", example,
        "--target", TARGET, "--features", ",".join(features),
        *(["--release"] if release else []), "--", f"-Clinker={linker}", "-Cpanic=abort",
    ]
    flags = [
        "-sDEFAULT_TO_CXX=1", "-fexceptions", "-lunwind-legacyexcept",
        "-sSUPPORT_LONGJMP=emscripten", "-sASSERTIONS=0",
        "-sMODULARIZE=1", "-sEXPORT_ES6=1",
        "-sEXPORTED_RUNTIME_METHODS=HEAPU8", "-sALLOW_MEMORY_GROWTH=1",
        "-sGL_ENABLE_GET_PROC_ADDRESS=0",
        "-sSTACK_SIZE=4194304", "-sNO_EXIT_RUNTIME=1", "-sENVIRONMENT=web,worker",
    ]
    subprocess.run(args + ["-Clink-arg=" + f for f in flags], check=True)
    install_module(site, target / TARGET / profile / "examples" / example)
