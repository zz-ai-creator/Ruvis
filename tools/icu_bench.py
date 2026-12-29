"""Compare Windows ICU deployments offline. No windows or GPU required.

python tools/icu_bench.py target/icu-rollout --out=target/icu-rollout/report
Use --mode bench or --mode compare to run each phase independently.
Opt into real Windows Grid windows with --mode desktop as a separate run.
"""
import argparse
import csv
import ctypes as c
from ctypes import wintypes as w
from datetime import datetime, timezone
import hashlib
import json
import math
import platform
import re
import statistics
import subprocess
import threading
import time
import zipfile
from pathlib import Path


REQUIRED = ("embedded", "full", "multilingual", "zh-en")
OPTIONAL = ("minimal", "cjk", "custom")
APPS = ("grid.exe", "language_layout.exe")
DATA = "icudtl.dat"
RUNS = 14


class ProcessCounters(c.Structure):
    """PROCESS_MEMORY_COUNTERS_EX, with pointer-sized byte counts."""
    _fields_ = [("cb", w.DWORD), ("PageFaultCount", w.DWORD)] + [
        (name, c.c_size_t) for name in (
            "PeakWorkingSetSize", "WorkingSetSize",
            "QuotaPeakPagedPoolUsage", "QuotaPagedPoolUsage",
            "QuotaPeakNonPagedPoolUsage", "QuotaNonPagedPoolUsage",
            "PagefileUsage", "PeakPagefileUsage", "PrivateUsage",
        )
    ]


def save(path, value):
    path.write_text(json.dumps(value, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


def digest(path):
    with path.open("rb") as stream:
        return {"bytes": path.stat().st_size, "sha256": hashlib.file_digest(stream, "sha256").hexdigest()}


def orders(names):
    """Rotated Williams rows, reversing odd-sized blocks to balance carry-over."""
    n = len(names)
    first = [i // 2 if i % 2 == 0 else n - (i + 1) // 2 for i in range(n)]
    rows = [[names[(i + offset) % n] for i in first] for offset in range(n)]
    if n % 2:
        rows += [row[::-1] for row in rows]
    return [rows[i % len(rows)] for i in range(RUNS)]


def stats(values):
    values = sorted(values)
    return {"n": len(values), "p50": statistics.median(values),
            "p99": values[math.ceil(len(values) * 0.99) - 1], "max": values[-1]}


def timeout(deadline):
    remaining = deadline - time.monotonic()
    if remaining <= 0:
        raise TimeoutError("Stopped before the five-minute budget")
    return min(30, remaining)


def run(exe, arg, deadline, memory=None, first_callback=False):
    limit = timeout(deadline)
    start = time.perf_counter_ns()
    with subprocess.Popen([str(exe), arg], cwd=exe.parent,
                          stdout=subprocess.PIPE, stderr=subprocess.PIPE) as proc:
        if first_callback:
            # Grid flushes one line from its first successful present callback.
            # Time includes Windows process launch, input setup and pipe delivery.
            watchdog = threading.Timer(limit, proc.kill)
            watchdog.start()
            try:
                line = proc.stdout.readline()
                first_us = (time.perf_counter_ns() - start) // 1000
                output, errors = proc.communicate()
            finally:
                watchdog.cancel()
                watchdog.join()
            if not line.startswith(b"renderer=software viewport=1920x1080 "):
                raise RuntimeError(f"expected Grid CPU frame: {line!r} {errors!r}")
        else:
            try:
                output, errors = proc.communicate(timeout=limit)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.communicate()
                raise
        duration = (time.perf_counter_ns() - start) // 1000
        if proc.returncode:
            raise RuntimeError(f"{exe} {arg} exited {proc.returncode}: {errors.decode(errors='replace')}")
        record = {"pid": proc.pid, "launch_to_exit_us": duration, "stderr": errors.decode(errors="replace")}
        if first_callback:
            record.update(first_callback_us=first_us, renderer=line.decode().strip())
        if memory:
            # The process handle keeps the OS high-water marks available after exit.
            counters = ProcessCounters()
            counters.cb = c.sizeof(counters)
            if not memory(int(proc._handle), c.byref(counters), counters.cb):
                raise c.WinError(c.get_last_error())
            if not counters.PeakWorkingSetSize or not counters.PeakPagefileUsage:
                raise RuntimeError(f"{exe}: unavailable process peak counters")
            record.update(peak_ws_bytes=counters.PeakWorkingSetSize,
                          peak_private_commit_bytes=counters.PeakPagefileUsage)
    return record, output.decode("utf-8")


def desktop(paths, out, deadline):
    memory = c.WinDLL("psapi", use_last_error=True).GetProcessMemoryInfo
    memory.argtypes = (w.HANDLE, c.POINTER(ProcessCounters), w.DWORD)
    memory.restype = w.BOOL
    observations = []
    for index, order in enumerate([list(REQUIRED), *orders(list(REQUIRED))[:8]]):
        for name in order:
            row, text = run(paths[name] / "grid.exe", "--bench", deadline, memory, True)
            frames = list(csv.DictReader(text.splitlines()))
            counts = {phase: sum(f["phase"] == phase for f in frames)
                      for phase in ("scroll", "single", "batch")}
            if counts != {"scroll": 120, "single": 60, "batch": 100}:
                raise RuntimeError(f"unexpected frame counts: {counts}")
            observations.append(dict(row, variant=name, warmup=index == 0, frames=frames))
        print(f"grid round {index}/8: {' '.join(order)}", flush=True)
    save(out / "desktop-raw.json", observations)
    summary = {}
    for name in REQUIRED:
        rows = [r for r in observations if r["variant"] == name and not r["warmup"]]
        summary[name] = {key: stats(r[key] for r in rows) for key in
                         ("first_callback_us", "peak_ws_bytes", "peak_private_commit_bytes")}
        for phase in ("scroll", "single", "batch"):
            summary[name][phase] = {
                key: stats(float(frame[key]) for r in rows for frame in r["frames"]
                           if frame["phase"] == phase)
                for key in ("interval_ms", "paint_ms", "present_ms", "layout_ms")
            }
    save(out / "desktop.json", summary)


def benchmark(paths, out, deadline):
    memory = c.WinDLL("psapi", use_last_error=True).GetProcessMemoryInfo
    memory.argtypes = (w.HANDLE, c.POINTER(ProcessCounters), w.DWORD)
    memory.restype = w.BOOL
    trials = []
    started = time.monotonic()
    try:
        for index, order in enumerate([list(paths), *orders(list(paths))]):
            for position, name in enumerate(order):
                record, text = run(paths[name] / "language_layout.exe", "--bench", deadline, memory)
                data = json.loads(text)
                if any(len(data[k]) != 100 for k in ("local_us", "all_us")):
                    raise ValueError(f"{name}: expected 100 samples for each operation")
                if data["main_to_first_frame_us"] < data["first_render_us"]:
                    raise ValueError(f"{name}: invalid first frame timing")
                trials.append(dict(record, **data, variant=name, round=index,
                                   position=position, warmup=index == 0))
            print(f"round {index}/{RUNS}: {' '.join(order)}", flush=True)
    finally:
        elapsed = time.monotonic() - started
        save(out / "raw.json", trials)
    summary = {
        "elapsed_s_including_warmup": elapsed,
        "method": "Fresh CPU processes. First frame starts at main entry. Frame samples include text changes, apply and render.",
        "memory": "GetProcessMemoryInfo after process exit: PeakWorkingSetSize and PeakPagefileUsage in bytes.",
        "quantiles": "Median and nearest-rank p99, excluding round 0. Local and all pool 100 updates per process.",
        "variants": {},
    }
    for name in paths:
        rows = [r for r in trials if not r["warmup"] and r["variant"] == name]
        summary["variants"][name] = {
            key: stats(r[key] for r in rows)
            for key in ("main_to_first_frame_us", "first_render_us", "launch_to_exit_us",
                        "peak_ws_bytes", "peak_private_commit_bytes")
        }
        for key in ("local_us", "all_us"):
            summary["variants"][name][key] = stats(t for r in rows for t in r[key])
    save(out / "summary.json", summary)


def packages(paths, out):
    out.mkdir(exist_ok=True)
    # Look for exact uncompressed ICU data, including trimmed distributions.
    sources = {name: (path / DATA).read_bytes() for name, path in paths.items() if name != "embedded"}
    result = {}
    for name, path in paths.items():
        sidecars = [] if name == "embedded" else [DATA]
        files = {key: digest(path / key) for key in [*APPS, *sidecars]}
        for app in APPS:
            binary = (path / app).read_bytes()
            files[app]["exact_data_offsets"] = {key: binary.find(data) for key, data in sources.items()}
            files[app]["icu_common_header_offset"] = binary.find(sources["full"][:20])
        bundles = {}
        for bundle, apps in (("grid", APPS[:1]), ("language_layout", APPS[1:]), ("both", APPS)):
            members = [*apps, *sidecars]
            archive = out / f"{name}-{bundle}.zip"
            with zipfile.ZipFile(archive, "w") as z:
                for key in members:
                    info = zipfile.ZipInfo(key)
                    z.writestr(info, (path / key).read_bytes(), zipfile.ZIP_DEFLATED, compresslevel=9)
            bundles[bundle] = {
                "members": members, "delivery_bytes": sum(files[key]["bytes"] for key in members),
                "zip": dict(digest(archive), file=archive.name),
            }
        result[name] = {"files": files, "bundles": bundles}
    return result


def pixels(reference, actual, rows=()):
    from PIL import Image, ImageChops

    with Image.open(reference) as a, Image.open(actual) as b:
        if a.size != b.size:
            raise ValueError(f"{actual}: {a.size} != {b.size}")
        channels = ImageChops.difference(a.convert("RGBA"), b.convert("RGBA")).split()
        maximum = channels[0]
        for channel in channels[1:]:
            maximum = ImageChops.lighter(maximum, channel)
        total = a.width * a.height - maximum.histogram()[0]
        remaining = total
        changes = []
        for row in rows:
            x, y, width, height = (int(row[k]) for k in ("x", "y", "box_width", "box_height"))
            region = maximum.crop((x, y, x + width, y + height))
            count = width * height - region.histogram()[0]
            if count:
                changes.append({"language": row["language"], "index": row["index"],
                                "different_pixels": count, "peak_channel": region.getextrema()[1]})
                remaining -= count
        return {"size": a.size, "different_pixels": total, "changed_rows": changes,
                "outside_text_boxes": remaining, "peak_channel": maximum.getextrema()[1],
                "bbox": maximum.getbbox()}


def read_metrics(path):
    with path.open(encoding="utf-8", newline="") as stream:
        return list(csv.DictReader(stream, delimiter="\t", quoting=csv.QUOTE_NONE))


def compare(paths, out, deadline):
    import PIL

    result = {"pillow": PIL.__version__, "reference": "embedded", "variants": {}}
    images = ("page.png", "local.png", "all.png", "grid.png")
    reference = out / "embedded"
    for name, path in paths.items():
        directory = out / name
        directory.mkdir(exist_ok=True)
        record, stdout = run(path / "language_layout.exe", f"--out={directory}", deadline)
        redraw = {label: {"different_pixels": int(count), "peak_channel": int(peak)}
                  for label, count, peak in re.findall(
                      r"(local|all) different_pixels=(\d+) peak_channel=(\d+)", stdout)}
        if set(redraw) != {"local", "all"}:
            raise RuntimeError(f"{name}: missing full redraw comparison: {stdout}")
        grid, _ = run(path / "grid.exe", f"--snapshot={directory / 'grid.png'}", deadline)
        rows = read_metrics(directory / "metrics.tsv")
        baseline = read_metrics(reference / "metrics.tsv")
        changes = []
        for a, b in zip(baseline, rows, strict=True):
            if a != b:
                changes.append({"index": b["index"], "language": b["language"],
                                "before_after": {k: [a[k], b[k]] for k in a if a[k] != b[k]}})
        result["variants"][name] = {
            "language_capture": record, "grid_capture": grid,
            "files": {key: digest(directory / key) for key in (*images, "metrics.tsv")},
            "vs_fresh_scene": redraw,
            "vs_embedded": {key: pixels(reference / key, directory / key,
                                        () if key == "grid.png" else baseline) for key in images},
            "metrics_rows": len(rows), "metrics_changes": changes,
        }
    save(out / "comparison.json", result)
    return result["variants"]


def assert_equivalence(comparisons, packages):
    """Do not count an external file alongside an embedded table as a saving."""
    for name, package in packages.items():
        for app in APPS:
            offsets = package["files"][app]["exact_data_offsets"]
            if name == "embedded":
                if offsets["full"] < 0:
                    raise ValueError(f"{app} baseline does not contain the original data")
            elif any(offset >= 0 for offset in offsets.values()):
                raise ValueError(f"{name}/{app} still contains an ICU package")
        row = comparisons[name]
        if not row["metrics_rows"]:
            raise ValueError(f"{name}: empty typography fixture")
        if any(info["different_pixels"] for info in row["vs_fresh_scene"].values()):
            raise ValueError(f"{name}: partial redraw differs from fresh render")
        if name == "zh-en":
            if any(change["language"] not in {"th", "lo", "my", "km"} for change in row["metrics_changes"]):
                raise ValueError("unexpected typography change for a retained language")
            for filename, rendering in row["vs_embedded"].items():
                if rendering["outside_text_boxes"] or any(
                    change["language"] not in {"th", "lo", "my", "km"}
                    for change in rendering["changed_rows"]
                ):
                    raise ValueError(f"unexpected pixel changes in {filename}")
            if "cjk" in comparisons and row["files"] != comparisons["cjk"]["files"]:
                raise ValueError("zh-en and cjk must produce identical captures")
        if name in ("full", "multilingual"):
            if row["metrics_changes"] or any(
                info["different_pixels"] for info in row["vs_embedded"].values()
            ):
                raise ValueError(f"{name}: full-dictionary text or grid regression, see comparison.json")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", nargs="?", type=Path, default=Path("target/icu-rollout"))
    parser.add_argument("--out", type=Path)
    parser.add_argument("--mode", choices=("bench", "compare", "all", "desktop"), default="all")
    args = parser.parse_args()
    deadline = time.monotonic() + 270
    root = args.root.resolve(strict=True)
    out = (args.out or root / "report").resolve()
    out.mkdir(parents=True, exist_ok=True)
    paths = {key: root / key for key in (*REQUIRED, *OPTIONAL)
             if key in REQUIRED or (root / key).is_dir()}
    if (paths["embedded"] / DATA).exists():
        parser.error("The embedded baseline must be staged without external icudtl.dat")
    for name, path in paths.items():
        for filename in (*APPS, *(() if name == "embedded" else (DATA,))):
            if not (path / filename).is_file() or not (path / filename).stat().st_size:
                parser.error(f"Missing or empty {path / filename}")
    manifest = {"started_utc": datetime.now(timezone.utc).isoformat(), "root": str(root),
                "platform": platform.platform(), "python": platform.python_version(),
                "skipped": [k for k in OPTIONAL if k not in paths],
                "inputs": {k: {f: digest(p / f) for f in (*APPS, DATA) if (p / f).is_file()}
                           for k, p in paths.items()}}
    save(out / f"{args.mode}-inputs.json", manifest)
    if args.mode == "desktop":
        desktop(paths, out, deadline)
        return
    if args.mode != "compare":
        benchmark(paths, out, deadline)
    if args.mode != "bench":
        images = compare(paths, out, deadline)
        bundles = packages(paths, out / "packages")
        save(out / "packages.json", bundles)
        assert_equivalence(images, bundles)
    print(f"Report: {out}")


if __name__ == "__main__":
    main()
