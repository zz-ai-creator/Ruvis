"""List Ruvis dependency closures per target and preset without compiling Skia."""
import argparse
import json
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
TARGETS = ("x86_64-pc-windows-msvc", "x86_64-unknown-linux-gnu", "aarch64-apple-darwin")
PROFILES = (
    "core", "texture", "ui-core", "svg", "ui", "window", "desktop", "vulkan",
    "skia-gpu", "authoring", "animation", "apng", "avif", "media", "inspector-live", "all",
)


def tree(target, profile, edges):
    args = ["cargo", "tree", "--locked", "--offline", "-p", "ruvis", "--target", target,
            "-e", edges, "--prefix", "depth", "--format", "|{p}|{f}"]
    if profile == "all":
        args.append("--all-features")
    else:
        args.append("--no-default-features")
        if profile != "core":
            args.extend(["--features", profile])
    output = subprocess.check_output(args, cwd=ROOT, text=True, encoding="utf-8")
    packages = {}
    direct = set()
    for line in output.splitlines():
        depth, package, features = line.split("|", 2)
        if int(depth) == 0:
            continue
        name, version, *_ = package.split()
        key = f"{name} {version}"
        if int(depth) == 1:
            direct.add(key)
        active = features.removesuffix(" (*)").strip()
        packages.setdefault(key, set()).update(f for f in active.split(",") if f and f != "(*)")
    return direct, {key: sorted(flags) for key, flags in sorted(packages.items())}


def inspect(target, profile):
    direct, normal = tree(target, profile, "normal")
    combined_direct, combined = tree(target, profile, "normal,build")
    return {
        "direct": sorted(direct),
        "normal": normal,
        "additional_build_roots": sorted(combined_direct - direct),
        "additional_build_packages": sorted(combined.keys() - normal.keys()),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target", action="append", help="Rust target triple, repeatable")
    parser.add_argument("--profile", action="append", choices=PROFILES)
    parser.add_argument("--json", type=Path, help="write resolved packages and features")
    args = parser.parse_args()
    result = {}
    print("target profile direct normal additional-build")
    for target in args.target or TARGETS:
        profiles = result[target] = {}
        for profile in args.profile or PROFILES:
            group = profiles[profile] = inspect(target, profile)
            print(target, profile, len(group["direct"]), len(group["normal"]),
                  len(group["additional_build_packages"]), flush=True)
    if args.json:
        args.json.parent.mkdir(exist_ok=True, parents=True)
        args.json.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
