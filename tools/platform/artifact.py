"""Stage only the tested platform probe and its provenance for Actions."""
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tarfile
import tomllib
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from icu_copy import copy_icu


def identity(version, number, attempt, target, sha):
    if not re.fullmatch(r"\d+\.\d+\.\d+", version) or min(number, attempt) < 1:
        raise ValueError("expected a release version and positive run counters")
    build = f"{version}.{number}"
    return build, f"Ruvis-{build}-{target}-{sha[:12]}-r{attempt}"


def stage(source, dest, web, meta):
    dest.mkdir(parents=True, exist_ok=False)
    if web:
        for name in ("platform_probe.wasm", "probe.html"):
            shutil.copyfile(source / name, dest / name)
    elif "windows" in meta["target"]:
        copy_icu(source, dest)
        shutil.copyfile(source / "platform_probe.exe", dest / "platform_probe.exe")
    else:
        # Actions ZIP downloads do not preserve executable permissions.
        with tarfile.open(dest / "platform_probe.tar.gz", "w:gz") as archive:
            archive.add(source / "platform_probe", arcname="platform_probe", recursive=False)
    for name in ("renderer.log", "LICENSE"):
        shutil.copyfile(name, dest / name)
    (dest / "build.json").write_text(json.dumps(meta, indent=2) + "\n", encoding="utf8")
    entries = []
    for path in sorted(dest.iterdir()):
        with path.open("rb") as data:
            digest = hashlib.file_digest(data, "sha256").hexdigest()
        entries.append(f"{digest}  {path.name}\n")
    (dest / "SHA256SUMS").write_text("".join(entries), encoding="ascii", newline="\n")


def archive(source, web, meta, runner_temp):
    # Cargo caches may restore any directory below target, including prior probes.
    dest = Path(tempfile.mkdtemp(prefix="ruvis-", dir=runner_temp)) / "probe"
    stage(source, dest, web, meta)
    return dest.resolve()


if __name__ == "__main__":
    env = os.environ
    web = env["PROBE"] == "web"
    version = tomllib.loads(Path("crates/ruvis/Cargo.toml").read_text("utf8"))["package"]["version"]
    toolchain = subprocess.check_output(["rustc", "-vV"], text=True)
    target = "wasm32-unknown-unknown" if web else re.search(r"^host: (.+)$", toolchain, re.M)[1]
    sha = env["GITHUB_SHA"]
    if subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip() != sha:
        raise SystemExit("Checkout differs from push")
    attempt = int(env["GITHUB_RUN_ATTEMPT"])
    build, name = identity(version, int(env["GITHUB_RUN_NUMBER"]), attempt, target, sha)
    meta = dict(version=version, build=build, revision=sha, ref=env["GITHUB_REF"],
                workflow=env["GITHUB_WORKFLOW"], run_id=env["GITHUB_RUN_ID"], attempt=attempt,
                target=target, rustc=toolchain, profile="debug", example="platform_probe",
                extra_features=[] if web else ["desktop"])
    root = Path("target")
    source = (root / target if web else root) / "debug/examples"
    dest = archive(source, web, meta, env["RUNNER_TEMP"])
    with open(env["GITHUB_OUTPUT"], "a", encoding="utf8") as out:
        print(f"name={name}", file=out)
        print(f"path={dest}", file=out)
