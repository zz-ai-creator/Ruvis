"""Plan and time Ruvis checks. Run from the repository root with Python 3.11+."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import subprocess
import time
import sys

import feature_matrix as matrix

ROOT = matrix.ROOT
GROUPS = {
    "layout": ("flow grid rows scroll intersection resize", "block_controls block_flow grid intersection layout_boxes scene style effects2"),
    "input": ("input route preview devices drag_effects popup callbacks forms selection edit", "application devices edit forms password scene"),
    "text": ("text runs lcd edit selection", "edit password text_effects text_runs block_controls"),
    "drawing": ("drawing canvas authoring coverage paint layers primitives vector composition", "authoring canvas canvas_pipeline canvas_resources composition drawing graphics paint_resources path_submission pictures vector effects2"),
    "backend": ("backend gpu surface texture_surface environment", "media media_profile surface_bitmap surfaces texture texture_d3d11 composition effects2"),
}
PROFILES = {
    "layout": {"ui-core", "desktop"},
    "input": {p for p in matrix.PROFILES if p.startswith("clipboard")} | {"window", "accessibility", "desktop"},
    "text": {"text-input", "large-editor", "ui-core", "accessibility", "desktop"},
    "drawing": {"ui-core", "svg", "png", "jpeg", "webp", "desktop"},
    "backend": set(matrix.PROFILES),
}


def impact(paths):
    groups = set()
    for path in paths:
        if path.startswith("crates/ruvis/src/ui/"):
            name = path.split("/")[4].split(".")[0]
            found = {g for g, (src, _) in GROUPS.items() if name in src.split()}
        elif path.startswith("crates/ruvis/tests/"):
            found = {g for g, (_, tests) in GROUPS.items() if Path(path).stem in tests.split()}
        elif path.startswith(("crates/ruvis-gles/", "crates/ruvis/src/desktop/", "crates/ruvis-surface-win/")):
            found = {"backend", "input", "drawing"}
        elif path.startswith("crates/ruvis-dwrite/"):
            found = {"text", "backend"}
        else:
            return set()
        if not found:
            return set()
        groups.update(found)
    return groups


def plan(level, groups):
    jobs = {"minimal": "check --locked -p ruvis --no-default-features"}
    if level == 0:
        return jobs
    if level < 3 and not groups:
        level = 3
    if level < 3:
        tests = sorted({"contract"}.union(*(GROUPS[g][1].split() for g in groups)))
        jobs["focused"] = "test --locked -p ruvis --all-features --lib" + "".join(" --test " + t for t in tests)
        if level == 1:
            return jobs
        profiles = set().union(*(PROFILES[g] for g in groups))
    else:
        profiles = set(matrix.PROFILES)
        jobs.update({
            "workspace": "test --locked --workspace --all-features",
            "ui": "test --locked -p ruvis --features ui --tests",
            "desktop": "test --locked -p ruvis --features desktop,gles --tests",
            "editor-ui": "test --locked -p ruvis --features ui,large-editor --test edit",
            "editor-desktop": "test --locked -p ruvis --features desktop,gles,large-editor --test edit",
            "editor-access": "test --locked -p ruvis --features desktop,gles,large-editor --lib windowed_editor_offscreen_anchor_round_trip",
            "settings": "test --locked -p ruvis --features desktop --example settings",
            "lint": "clippy --locked -p ruvis --all-features --tests -- -D warnings",
            "desktop-lint": "clippy --locked -p ruvis --features desktop,gles --lib -- -D warnings",
            "docs": "test --locked -p ruvis --doc",
        })
    if "desktop" in profiles:
        profiles.update(p for p in matrix.PROFILES if "," in p)
    for i, name in enumerate(matrix.PROFILES):
        if name in profiles:
            jobs[f"profile-{i}"] = name
    if level == 4:
        jobs["window"] = "run --locked -p ruvis --features desktop --example settings -- --smoke"
        jobs["native-doc"] = "doc --locked -p ruvis --all-features --no-deps"
        jobs["web-doc"] = "doc --locked -p ruvis --features webgl2 --target wasm32-unknown-unknown --no-deps"
    return jobs


def git(*args):
    return subprocess.check_output(["git", *args], cwd=ROOT).decode().strip()


def changed(base):
    try:
        return (git("diff", "--name-only", "--no-renames", base, "--").splitlines() +
                git("ls-files", "--others", "--exclude-standard").splitlines())
    except subprocess.CalledProcessError:
        return []


def fingerprint(jobs, paths, env):
    digest = hashlib.sha256(json.dumps([jobs, env], sort_keys=True).encode())
    for path in sorted(set(paths)):
        f = ROOT / path
        digest.update(path.encode() + b"\0")
        digest.update(hashlib.sha256(f.read_bytes()).digest() if f.is_file() else b"missing")
    return digest.hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("level", nargs="?", default="L2", choices=["L0","L1","L2","L3","L4"])
    parser.add_argument("--module", choices=GROUPS, action="append")
    parser.add_argument("--base", default="HEAD")
    parser.add_argument("--plan", action="store_true")
    parser.add_argument("--compare", type=Path, help="prior verification report.json")
    args = parser.parse_args()
    os.chdir(ROOT)
    os.environ["PYTHONDONTWRITEBYTECODE"] = "1"
    level = int(args.level[1])
    groups = set(args.module or impact(changed(args.base)))
    if level in (1, 2) and not groups:
        level = 3
    jobs = plan(level, groups)
    print(f"L{level}", sorted(groups), flush=True)
    if args.plan:
        print(json.dumps(jobs, indent=2))
        return
    out = ROOT / "target" / "verification" / str(time.time_ns())
    out.mkdir(parents=True)
    print(out, flush=True)
    env = {k: os.getenv(k) for k in ("RUSTFLAGS", "RUSTDOCFLAGS", "CARGO_BUILD_TARGET",
           "CARGO_ENCODED_RUSTFLAGS", "RUVIS_PROBE_LAVAPIPE", "ImageVersion")}
    env.update(system=platform.platform(), rust=subprocess.check_output(["rustc","-vV"],text=True),
               cargo=subprocess.check_output(["cargo","-V"],text=True))
    key = fingerprint(jobs, git("-c","core.quotePath=false","ls-files","--cached","--others","--exclude-standard").splitlines(), env)
    report = dict(revision=git("rev-parse","HEAD"), level=level, fingerprint=key,
                  jobs=jobs, omitted=sorted(set(plan(4,set()))-jobs.keys()), stages=[])
    prior = {}
    if args.compare:
        previous = json.loads(args.compare.read_text(encoding="utf8"))
        if previous["fingerprint"] != key:
            raise SystemExit("different source, configuration or environment")
        prior = {s["name"]: s for s in previous["stages"]}
        if set(prior) != set(jobs):
            raise SystemExit("incomplete reference run")
    failed = False
    for name, command in jobs.items():
        start = time.perf_counter()
        log = out / (name + ".log")
        cmd = ([sys.executable,"-B","tools/feature_matrix.py",command] if name.startswith("profile-")
               else ["cargo", *command.split()])
        with log.open("wb") as f:
            rc = subprocess.run(cmd, stdout=f, stderr=subprocess.STDOUT).returncode
        lines = log.read_text(encoding="utf8",errors="replace").splitlines()
        tests = [line for line in lines if line.startswith("test ") and " ... " in line]
        elapsed = round(time.perf_counter()-start,3)
        report["stages"].append(dict(name=name, seconds=elapsed, code=rc, tests=tests))
        if prior:
            old = prior[name]
            if old["code"] or sorted(tests) != sorted(old["tests"]):
                failed = True
                print("Reference failure or changed test inventory:", name)
                report["stages"][-1]["inventory_mismatch"] = True
            report["stages"][-1]["delta_seconds"] = round(elapsed - old["seconds"], 3)
        (out / "report.json").write_text(json.dumps(report,indent=2),encoding="utf8")
        print(name, elapsed, rc, len(tests), flush=True)
        if rc:
            failed = True
            print("\n".join(lines[-30:]))
    raise SystemExit(int(failed))


if __name__ == "__main__":
    main()
