"""Reject retired renderer dependencies in Ruvis manifests, locks and resolved features."""
from pathlib import Path
import tomllib

RETIRED = {
    "ruvis-gles", "gl", "glow", "glutin", "glutin-winit", "gles", "egl", "libegl",
    "khronos-egl", "angle", "mozangle", "webgl", "webgl2", "d3d11", "texture-d3d11",
}
# Check these on direct Ruvis dependencies and the active target's normal
# graph. A consumer's lock can also include unrelated programs and build tools.
REPLACED = {"tiny-skia", "tiny-skia-path", "usvg", "svgtypes", "i_overlay",
            "ruvis-dwrite", "parley", "fontique", "swash", "resvg"}


def check_package(name, features, origin):
    if name.lower() in RETIRED:
        raise RuntimeError(f"{origin}: retired dependency {name}")
    for feature in features:
        key = feature.lower()
        if (key.startswith("win32_graphics_direct3d11")
                or (name in {"ruvis", "ruvis-skia", "skia-safe", "skia-bindings"}
                    and key in RETIRED | {"d3d"})
                or (name == "ruvis-skia" and key == "browser")
                or (name == "web-sys" and key.startswith("webgl"))):
            raise RuntimeError(f"{origin}: retired feature {name}/{feature}")


def check_manifest(manifest, origin):
    # Cargo.lock lists packages but not enabled features. Inspect optional,
    # target-specific and renamed dependencies even on other host platforms.
    name = manifest.get("package", {}).get("name", "")
    features = manifest.get("features", {})
    check_package(name, features, origin)
    aliases = {}
    for table in (manifest, manifest.get("workspace", {}), *manifest.get("target", {}).values()):
        for alias, spec in table.get("dependencies", {}).items():
            if isinstance(spec, str):
                spec = {}
            package = spec.get("package", alias)
            if name in {"ruvis", "ruvis-skia"} and package in REPLACED:
                raise RuntimeError(f"{origin}: obsolete rendering dependency {package}")
            aliases[alias] = package
            check_package(package, spec.get("features", []), origin)
    for members in features.values():
        for item in members:
            alias, _, flag = item.removeprefix("dep:").partition("/")
            alias = alias.removesuffix("?")
            check_package(aliases.get(alias, alias), [flag], origin)


def check_lock(lock, origin):
    for package in lock["package"]:
        check_package(package["name"], (), origin)


def read(path):
    with path.open("rb") as stream:
        return tomllib.load(stream)


def check_locked(root: Path):
    workspace = read(root / "Cargo.toml")
    check_manifest(workspace, "Cargo.toml")
    check_lock(read(root / "Cargo.lock"), "Cargo.lock")
    for member in workspace["workspace"]["members"] + workspace["workspace"].get("exclude", []):
        path = root / member / "Cargo.toml"
        check_manifest(read(path), path)
    # Standalone comparison programs have separate locks. Only include the
    # programs consuming Ruvis, not the independent third-party reference.
    for pattern in ("tools/*/Cargo.toml", "tools/*/*/Cargo.toml"):
        for path in root.glob(pattern):
            manifest = read(path)
            if "ruvis" in manifest.get("dependencies", {}) and "workspace" in manifest:
                check_manifest(manifest, path)
                lock = path.with_name("Cargo.lock")
                check_lock(read(lock), lock)
