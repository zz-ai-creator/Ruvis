"""Real sequential Windows launches with independent contexts and a software controller."""
import argparse
import json
import os
from pathlib import Path
import re
import statistics
import subprocess
import time

p = argparse.ArgumentParser(description=__doc__)
p.add_argument("exe", type=Path)
p.add_argument("adapters", nargs="+", type=int)
p.add_argument("--rounds", type=int, default=5)
p.add_argument("--progressive", action="store_true", help="also test runtime software-to-GPU handoff")
a = p.parse_args()
if not __debug__ or a.rounds < 1 or len(set(a.adapters)) != len(a.adapters):
    raise ValueError("Use assertions, positive rounds and distinct adapters")
root = Path(os.environ.get("CARGO_TARGET_DIR", "target")).resolve() / "device-lifetime" / str(time.time_ns())
root.mkdir(parents=True)
print(root, flush=True)
report = {}
for adapter in a.adapters:
    cache = root / str(adapter)
    cache.mkdir()
    samples = {}
    names = set()
    phases = {}

    first_visible = {}

    def run(mode, retention, gap, delay, i, progressive=False):
        path = root / f"{adapter}-{mode}-{i}.log"
        env = dict(os.environ, RUVIS_PROGRAM_CACHE=str(cache), RUVIS_ANGLE_TRACE="1")
        flags = ["--progressive"] if progressive else []
        with path.open("wb") as f:
            subprocess.run([a.exe.resolve(), str(adapter), "--lifetime", str(retention), str(gap), str(delay), *flags],
                           cwd=root, stdout=f, stderr=subprocess.STDOUT, env=env, timeout=45, check=True)
        log = path.read_text()
        hw = [s.split(" ", 5) for s in log.splitlines() if s.startswith("hardware ")]
        assert [s[1] for s in hw] == ["1", "2"], path
        for s in hw:
            names.add(s[5])
            assert "ANGLE" in s[5] and not re.search("swiftshader|warp|software|Microsoft Basic", s[5], re.I)
        assert len(names) == 1
        assert int(hw[1][3]) > 0 and int(hw[1][4]) == 0, path
        if progressive:
            assert log.count("angle create-context ") == 3, path
            assert "provisional 1 " in log and "provisional 2 " not in log, path
            assert log.index("provisional 1 ") < log.index("hardware 1 "), path
        else:
            assert log.count("angle create-context ") == 2, path
        reuse = int(retention > gap)
        assert log.count("angle initialize ") == 2 - reuse, path
        if progressive:
            assert log.count("angle reuse ") == reuse + 1, path
        else:
            assert log.count("angle reuse ") == reuse, path
        second = log.split("hardware 1 ", 1)[1]
        marks = {k: int(v) for k, v in re.findall(r"^angle ([a-z-]+) ([0-9]+) us$", second, re.M)}
        assert {"create-context", "bind", "quad", "mesh", "fill", "effects"} <= marks.keys(), path
        assert ("reuse" in marks) == bool(reuse), path
        assert ("initialize" in marks) == (not reuse), path
        phases.setdefault(mode, []).append(marks)
        assert log.count("software ") == delay * 2, path
        if delay:
            assert log.index("software 1 ") < log.index("angle libraries "), path
            assert log.index("software 2 ") < log.rindex("angle create-context "), path
        visible = re.search(r"^(?:provisional|software|hardware) 1 (\d+)", log, re.M)
        first_visible.setdefault(mode, []).append(int(visible[1])/1000)
        samples.setdefault(mode, []).append([int(s[2]) / 1000 for s in hw])

    run("expire", 60, 250, 0, 0)
    run("demand", 5000, 20, 2, 0)
    for i in range(a.rounds):
        for keep in ([False, True] if i % 2 == 0 else [True, False]):
            run("keep" if keep else "release", 5000 if keep else 0, 20, 0, i)
    if a.progressive:
        for i in range(a.rounds):
            for enabled in ([False, True] if i % 2 == 0 else [True, False]):
                run("progressive" if enabled else "direct", 5000, 20, 0, i, enabled)
    name = names.pop()
    assert name not in report
    medians = {key: list(map(statistics.median, zip(*values))) for key, values in samples.items()}
    report[name] = dict(ms=medians, rounds=samples, second_us=phases, first_visible_ms=first_visible)
    print(name, medians, flush=True)
    (root / "results.json").write_text(json.dumps(report, indent=2))
