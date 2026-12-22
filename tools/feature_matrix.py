"""Check optional UI features in independent Cargo invocations."""
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]
PROFILES = {
    "ui-core": set(),
    "text-input": set(),
    "large-editor": set(),
    "window": {"winit"},
    "svg": {"resvg"},
    "png": {"png"},
    "jpeg": {"image", "zune-jpeg"},
    "webp": {"image", "image-webp"},
    "clipboard": {"winit", "arboard"},
    "clipboard-files": {"winit", "arboard"},
    "clipboard-image": {"winit", "arboard"},
    "accessibility": {"winit", "accesskit"},
    "window,svg,png,clipboard-files,accessibility": {"winit", "arboard", "accesskit", "resvg", "png"},
    "desktop": {"winit", "arboard", "accesskit", "resvg", "png", "image", "zune-jpeg", "image-webp"},
}


def check(features, expected):
    flags = ["--locked", "-p", "ruvis", "--no-default-features", "--features", features]
    tree = subprocess.check_output(
        ["cargo", "tree", *flags, "-e", "normal", "--prefix", "none"],
        cwd=ROOT, text=True, encoding="utf-8",
    )
    names = {line.split()[0] for line in tree.splitlines() if line}
    forbidden = {"resvg", "arboard", "accesskit", "winit"} - expected
    if "image" not in expected and "clipboard-image" not in features:
        forbidden.update({"image", "image-webp", "zune-jpeg", "moxcms"})
    if expected - names or names & forbidden:
        raise RuntimeError(f"{features}: missing {expected - names}, unexpected {names & forbidden}")
    print(features, flush=True)
    subprocess.run(
        ["cargo", "test", *flags, "--test", "media_profile", "--test", "contract"],
        cwd=ROOT, check=True,
    )


if __name__ == "__main__":
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("profile", nargs="?", choices=PROFILES)
    selected = parser.parse_args().profile
    for profile, required in PROFILES.items():
        if selected is None or selected == profile:
            check(profile, required)
