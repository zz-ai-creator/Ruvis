"""Alternate two Release scale test binaries. Raw times in ns, peak RSS in bytes on Windows."""
import argparse
import json
import re
import statistics
import subprocess
import sys
from pathlib import Path

def sample(binary):
    with subprocess.Popen([binary, "--nocapture"], stdout=subprocess.PIPE, text=True) as p:
        text = p.communicate(timeout=120)[0]
        if p.returncode:
            raise RuntimeError(text)
        peak = None
        if sys.platform == "win32":
            import ctypes as c
            from ctypes import wintypes as w

            class Counters(c.Structure):
                _fields_ = [("size", w.DWORD), ("faults", w.DWORD), ("peak", c.c_size_t),
                            ("rest", c.c_size_t * 7)]

            counters = Counters()
            if not c.windll.psapi.GetProcessMemoryInfo(w.HANDLE(int(p._handle)), c.byref(counters), c.sizeof(counters)):
                raise c.WinError()
            peak = counters.peak
    rows = re.findall(r"rows=(\d+) index_ns=(\d+) frame_ns p50=(\d+) p90=(\d+) p99=(\d+)", text)
    if [int(r[0]) for r in rows] != [1000, 10000, 100000, 1000000]:
        raise ValueError(text)
    result = {n: list(map(int, samples)) for n, *samples in rows}
    if peak is not None:
        result["peak_bytes"] = [peak]
    return result

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("report", type=Path)
    args = parser.parse_args()
    runs = {"baseline": [], "candidate": []}
    for i in range(10):
        for key in (list(runs)[::-1] if i % 2 else runs):
            runs[key].append(sample(getattr(args, key).resolve(strict=True)))
    medians = {k: {n: list(map(statistics.median, zip(*(r[n] for r in trials))))
                   for n in trials[0]} for k, trials in runs.items()}
    args.report.write_text(json.dumps(dict(medians=medians, runs=runs), indent=2))
    print(medians)

if __name__ == "__main__":
    main()
