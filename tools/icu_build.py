"""Build and stage a Windows application with its selected Skia ICU data."""
import argparse
import hashlib
import json
import os
import re
from pathlib import Path
import shutil
import subprocess
import tempfile
import tomllib

from icu_copy import copy_icu
from locale_packs import stage_locales


def selection(metadata, profile=None, languages=None):
    if not isinstance(metadata, dict) or metadata.keys() - {"delivery", "profile", "languages"}:
        raise ValueError("unknown [package.metadata.ruvis.icu] setting")
    if metadata.get("delivery", "external") != "external":
        raise ValueError("only external ICU data is supported")
    if profile is None and languages is None:
        profile = metadata.get("profile")
        languages = metadata.get("languages")
    if languages is not None:
        if not isinstance(languages, list) or not languages or not all(
            isinstance(tag, str) and tag.strip() and "," not in tag for tag in languages
        ):
            raise ValueError("expected a non-empty list of language tags")
        if profile not in (None, "custom"):
            raise ValueError("choose a profile or a language list")
        return {"RUVIS_ICU_PROFILE": "custom", "RUVIS_ICU_LANGUAGES": ",".join(tag.strip() for tag in languages)}
    if profile not in (None, "full", "multilingual", "zh-en", "cjk", "minimal"):
        raise ValueError("invalid ICU profile or missing language list")
    return {"RUVIS_ICU_PROFILE": profile or "zh-en"}


def check_data(path, profile):
    # Match the exact contract compiled into this target. An older Cargo
    # cache may still contain another configuration of the same package.
    source = (path.parent / "icu.rs").read_text(encoding="utf-8")
    expected = re.search(r"HASH: .*? = (\[.*?\]);", source)
    size = re.search(r"LENGTH: u64 = (\d+);", source)
    if not expected or not size or f'PROFILE: &str = "{profile}";' not in source:
        raise ValueError("wrong Ruvis ICU build metadata")
    expected_hash = bytes(json.loads(expected[1]))
    if path.stat().st_size != int(size[1]) or hashlib.sha256(path.read_bytes()).digest() != expected_hash:
        raise ValueError(f"corrupted Ruvis ICU data in {path}")
    return expected_hash


def stage(manifest, destination, target, example, options, flags, *, locales_dir=None, locales=None):
    if locales_dir is None and example:
        candidate = manifest.parent / "examples" / target / "locales"
        if candidate.is_dir():
            locales_dir = candidate
    if locales is not None and locales_dir is None:
        raise ValueError("specify --locales-dir for the application's translation sources")
    env = dict(os.environ)
    for key in ("RUVIS_ICU_PROFILE", "RUVIS_ICU_LANGUAGES"):
        env.pop(key, None)
    env.update(options)
    command = ["cargo", "build", "--locked", "--release", "--manifest-path", str(manifest),
               "--example" if example else "--bin", target,
               "--message-format=json-render-diagnostics", *flags]
    result = subprocess.run(command, env=env, stdout=subprocess.PIPE, check=True)
    exe = None
    packages = set()
    generated = {}
    for line in result.stdout.splitlines():
        row = json.loads(line)
        if row["reason"] == "build-script-executed":
            data = Path(row["out_dir"]) / "icudtl.dat"
            generated.setdefault(row["package_id"], set()).add(data)
        if row["reason"] == "compiler-artifact":
            crate = row["target"]["name"]
            if crate == "ruvis" and "ui-core" in row["features"]:
                packages.add(row["package_id"])
            if crate in ("skia_safe", "skia_bindings") and "embed-icudtl" in row["features"]:
                raise ValueError(f"{crate} enabled embed-icudtl via another dependency")
            if crate == target and row["executable"]:
                exe = Path(row["executable"])
    packs = {path for p in packages for path in generated.get(p, ())}
    if not exe or exe.suffix != ".exe" or len(packages) != 1 or len(packs) != 1:
        raise ValueError("expected one Windows executable and one Ruvis ICU package")
    data = packs.pop()
    expected = check_data(data, options["RUVIS_ICU_PROFILE"])
    if "RUVIS_ICU_LANGUAGES" in options:
        actual = (data.parent / "icu.languages").read_text(encoding="utf-8")
        if actual != options["RUVIS_ICU_LANGUAGES"]:
            raise ValueError("wrong custom ICU language selection")
    destination.mkdir(parents=True, exist_ok=True)
    copy_icu(data.parent, destination)
    if hashlib.sha256((destination / data.name).read_bytes()).digest() != expected:
        raise ValueError("staged ICU data does not match this executable")
    final = destination / exe.name
    if not final.exists() or not exe.samefile(final):
        with tempfile.TemporaryDirectory(dir=destination) as tmp:
            staged = Path(tmp) / exe.name
            shutil.copy2(exe, staged)
            staged.replace(final)
    files = [final, destination / data.name]
    if locales_dir is not None:
        files.extend(stage_locales(locales_dir, destination / "locales", locales))
    return {"configuration": options, "files": {
        f.relative_to(destination).as_posix(): {"bytes": f.stat().st_size, "sha256": hashlib.sha256(f.read_bytes()).hexdigest()}
        for f in files
    }}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--manifest-path", type=Path, default=Path("Cargo.toml"))
    parser.add_argument("--dest", type=Path, required=True)
    targets = parser.add_mutually_exclusive_group(required=True)
    targets.add_argument("--bin")
    targets.add_argument("--example")
    choose = parser.add_mutually_exclusive_group()
    choose.add_argument("--profile", choices=["full", "multilingual", "zh-en", "cjk", "minimal"])
    choose.add_argument("--languages", help="comma-separated tags such as en,zh-Hans,ja")
    parser.add_argument("--locales-dir", type=Path, help="application translation JSON directory")
    parser.add_argument("--locales", help="UI packs to ship, e.g. zh-CN,zh-TW,en-US (independent of ICU)")
    parser.add_argument("--features")
    parser.add_argument("--target-dir", type=Path)
    args = parser.parse_args()
    manifest = args.manifest_path.resolve()
    package = tomllib.loads(manifest.read_text(encoding="utf-8")).get("package", {})
    if not package:
        parser.error("specify the application package Cargo.toml, not a virtual workspace")
    metadata = package.get("metadata", {}).get("ruvis", {}).get("icu", {})
    languages = args.languages.split(",") if args.languages is not None else None
    try:
        options = selection(metadata, args.profile, languages)
        flags = []
        if args.features:
            flags.extend(["--features", args.features])
        if args.target_dir:
            flags.extend(["--target-dir", str(args.target_dir)])
        locales = args.locales.split(",") if args.locales is not None else None
        receipt = stage(manifest, args.dest, args.bin or args.example, bool(args.example), options, flags,
                        locales_dir=args.locales_dir, locales=locales)
        print(json.dumps(receipt, indent=2))
    except (ValueError, OSError, subprocess.CalledProcessError) as exc:
        parser.error(str(exc))


if __name__ == "__main__":
    main()
