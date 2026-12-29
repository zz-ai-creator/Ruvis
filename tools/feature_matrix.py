"""Check optional UI features in independent Cargo invocations."""
import os
from pathlib import Path
import subprocess
import sys

from backend_contract import REPLACED, check_locked, check_package

ROOT = Path(__file__).resolve().parents[1]
NATIVE_GPU = {"ruvis-skia", "ash", "ash-window"}
MEDIA_FEATURES = {
    "animation": {"animation"},
    "apng": {"animation", "apng"},
    "avif": {"animation", "avif"},
    "media": {"animation", "apng", "avif", "media"},
    "apng,avif": {"animation", "apng", "avif"},
}


def profiles(windows):
    clipboard = {"winit", "clipboard-win" if windows else "arboard"}
    # arboard uses image on Linux and macOS for the optional bitmap clipboard.
    bitmap = clipboard if windows else clipboard | {"image"}
    desktop = bitmap | {"accesskit", "roxmltree"}
    return {
        "ui-core": set(),
        "text-input": set(),
        "large-editor": set(),
        "window": {"winit"},
        "svg": {"roxmltree"},
        "png": set(),
        "jpeg": set(),
        "webp": set(),
        "ui": {"roxmltree"},
        "clipboard": clipboard,
        "clipboard-files": clipboard,
        "clipboard-image": bitmap,
        "accessibility": {"winit", "accesskit"},
        "window,svg,png,clipboard-files,accessibility": clipboard | {"accesskit", "roxmltree"},
        "desktop": desktop,
        "vulkan": {"winit"} | NATIVE_GPU,
        "skia-gpu": desktop | NATIVE_GPU,
        "texture": set(),  # Generic lease protocol, independent of rendering.
        "animation": set(),
        "apng": {"image", "png"},
        "avif": {"avif-rust"},
        "media": {"roxmltree", "image", "png", "avif-rust"},
        "apng,avif": {"image", "png", "avif-rust"},
    }


target = os.getenv("CARGO_BUILD_TARGET")
PROFILES = profiles("windows" in target if target else sys.platform == "win32")


def check(features, expected, *, tree_only=False):
    flags = ["--locked", "-p", "ruvis", "--no-default-features", "--features", features]
    tree = subprocess.check_output(
        ["cargo", "tree", *flags, "-e", "normal", "--prefix", "none", "--format", "{p}|{f}"],
        cwd=ROOT, text=True, encoding="utf-8",
    )
    check_tree(features, expected, tree)
    print(features, flush=True)
    if tree_only:
        return
    suites = ["texture"] if features == "texture" else ["media_profile", "contract"]
    if features in MEDIA_FEATURES:
        suites.append("media")
    if "roxmltree" in expected:
        suites.append("svg")
    args = [arg for suite in suites for arg in ("--test", suite)]
    subprocess.run(["cargo", "test", *flags, *args], cwd=ROOT, check=True)


def check_tree(features, expected, tree):
    # Only normal dependencies matter here. Dev tools may have their own stack.
    lines = [line.partition("|") for line in tree.splitlines() if line]
    names = {package.split()[0] for package, _, _ in lines}
    if features == "texture":
        if names != {"ruvis"}:
            raise RuntimeError(f"texture: expected only the generic Ruvis protocol, got {names}")
        return
    enabled = {}
    for package, _, flags in lines:
        name = package.split()[0]
        active = flags.removesuffix("(*)").strip().split(",") if flags.strip() else []
        # Every version matters, including duplicate windows-sys entries.
        if name in {"skia-safe", "skia-bindings"} and "embed-icudtl" in active:
            raise RuntimeError(f"{features}: {name} would embed Windows ICU data")
        check_package(name, active, features)
        enabled.setdefault(name, set()).update(active)
    if "positions" in enabled.get("roxmltree", set()):
        raise RuntimeError(f"{features}: SVG preflight does not use XML source ranges")
    if "softbuffer" in enabled:
        surface = enabled["softbuffer"]
        required = {"x11", "x11-dlopen", "wayland", "wayland-dlopen"}
        if not required <= surface or surface & {"kms", "drm"}:
            raise RuntimeError(f"{features}: unexpected softbuffer backends {surface}")
    skia = enabled.get("skia-safe", set())
    if "textlayout" not in skia:
        raise RuntimeError(f"{features}: Skia textlayout is required")
    if ("svg" in skia) != ("roxmltree" in expected):
        raise RuntimeError(f"{features}: unexpected Skia SVG configuration {skia}")
    # Skia's SDK can include JPEG even when the Ruvis codec is disabled.
    if features in {"jpeg", "ui", "media", "desktop", "skia-gpu"} and "jpeg" not in skia:
        raise RuntimeError(f"{features}: Skia JPEG is required")
    webp = {"webp", "webp-encode", "webp-decode"}
    has_webp = features in {"webp", "ui", "desktop", "skia-gpu"} or features in MEDIA_FEATURES
    if skia & webp != (webp if has_webp else set()):
        raise RuntimeError(f"{features}: unexpected Skia WebP configuration {skia}")
    if "ruvis" in enabled:
        ruvis = enabled["ruvis"]
        if ruvis & MEDIA_FEATURES.keys() != MEDIA_FEATURES.get(features, set()):
            raise RuntimeError(f"{features}: unexpected media configuration {ruvis}")
        if features in MEDIA_FEATURES:
            if ("ui" in ruvis) != (features == "media") or ("png" in ruvis) != ("png" in expected):
                raise RuntimeError(f"{features}: unexpected image preset {ruvis}")
            if "image" in expected and enabled.get("image") != {"png"}:
                raise RuntimeError(f"{features}: expected only PNG support in image")
        if ("webp" in ruvis) != has_webp:
            raise RuntimeError(f"{features}: unexpected Ruvis WebP configuration {ruvis}")
        if ("vulkan" in ruvis) != ("ruvis-skia" in expected):
            raise RuntimeError(f"{features}: unexpected Ruvis Vulkan configuration {ruvis}")
        if ("desktop" in ruvis) != (features in {"desktop", "skia-gpu"}):
            raise RuntimeError(f"{features}: unexpected desktop configuration {ruvis}")
    if ("vulkan" in skia) != ("ruvis-skia" in expected) or ("vulkan" in skia and "ganesh" not in skia):
        raise RuntimeError(f"{features}: unexpected native Skia backend {skia}")
    if "ruvis-skia" in expected:
        driver = enabled.get("ruvis-skia", set())
        if "native" not in driver:
            raise RuntimeError(f"{features}: unexpected Skia driver features {driver}")
    forbidden = ({"roxmltree", "arboard", "clipboard-win", "accesskit", "winit", "avif-rust"} | NATIVE_GPU) - expected
    forbidden.update(REPLACED | {"image-webp"})
    if "image" not in expected:
        forbidden.update({"image", "zune-jpeg", "moxcms"})
    if expected - names or names & forbidden:
        raise RuntimeError(f"{features}: missing {expected - names}, unexpected {names & forbidden}")


if __name__ == "__main__":
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("profile", nargs="?", choices=PROFILES)
    parser.add_argument("--tree-only", action="store_true", help="check resolved dependencies without running target binaries")
    args = parser.parse_args()
    check_locked(ROOT)
    for profile, required in PROFILES.items():
        if args.profile is None or args.profile == profile:
            check(profile, required, tree_only=args.tree_only)
