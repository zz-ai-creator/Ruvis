"""Windows multi-session, DPI, wire cost and exact visual regression."""
from contextlib import ExitStack
import json
import os
from pathlib import Path
from statistics import median
import subprocess
import sys
import tempfile
from PIL import Image
from inspector import Client
from gpu_probe import require_hardware
from inspector_depth import analyze, compare, retry
from test_live_inspector import wait, window, user


def size(obj):
    return len(json.dumps(obj, separators=(",", ":"), ensure_ascii=False).encode())


def measure(secret):
    with Client(secret) as c:
        snapshot = retry(c, "snapshot")
        d = c.ask("delta")
        costs = []
        sizes = []
        for _ in range(16):
            d = c.ask("delta", since=d["revision"])
            assert not d["reset"] and not d["nodes"]["put"] and not d["draw"]["put"]
            costs.append(d["state"]["snapshotUs"])
            sizes.append(size(d))
        print("nodes", len(snapshot["nodes"]), "snapshot B", size(snapshot),
              "idle delta B", median(sizes), "snapshot us", median(costs))
        assert median(sizes) < size(snapshot)
        assert c.ask("delta", since=0)["reset"]
        t = c.ask("timeline")
        assert not c.ask("timeline", after=t["serial"])["frames"]


def run(exe, extra, folder):
    cmd = [sys.executable, str(Path(__file__).with_name("inspector.py"))]
    with ExitStack() as stack:
        apps, keys = {}, {}
        for scale in ("1", "1.25", "2"):
            proc = stack.enter_context(subprocess.Popen(
                [exe, *extra, "--capture", "--scale="+scale], stdout=subprocess.PIPE, text=True))
            stack.callback(lambda p=proc: p.kill() if p.poll() is None else None)
            keys[scale] = proc.stdout.readline().strip()
            apps[scale] = proc
            measure(keys[scale])
        batch = [dict(window=k, version=1, op="snapshot") for k in keys]
        batch += [dict(window="bad", version=1, op="timeline")]
        reply = subprocess.check_output(cmd+["sessions"], text=True,
            input="".join(json.dumps(r)+chr(10) for r in batch),
            env=dict(os.environ, RUVIS_INSPECTORS=json.dumps(keys)))
        assert not any(s in reply for s in keys.values())
        data = [json.loads(line) for line in reply.splitlines()]
        assert data[-1]["error"] == "unknownWindow"
        assert [r["result"]["scale"] for r in data[:-1]] == list(map(float, keys))
        if "--skia-gpu" in extra:
            for reply in data[:-1]:
                gpu = reply["result"]["frame"]["gpu"]
                assert gpu and not gpu["fallback"]
                require_hardware(gpu["renderer"])
        pattern = str(folder/"probe-{scale}.png")
        for k, secret in keys.items():
            env = dict(os.environ, RUVIS_INSPECTOR=secret)
            for op in ("--output", "--reference"):
                result = json.loads(subprocess.check_output(cmd+["capture", op, pattern], env=env))
                if op == "--reference":
                    assert result["comparison"]["exact"]
                    print(k, result["rect"], result["comparison"])
            with Image.open(pattern.format(scale=k)) as image:
                assert image.size == (int(560*float(k)), int(320*float(k)))
                changed = image.copy()
                changed.putpixel((0, 0), (0, 0, 0))
                assert compare(changed, image)["different"] == 1
            report = json.loads(subprocess.check_output(cmd+["report", "--seconds", "0"], env=env))
            assert "growth" in report
        bad = folder/"changed.png"
        changed.save(bad)
        result = subprocess.run(cmd+["capture", "--reference", str(bad)], env=env, capture_output=True)
        assert result.returncode == 1 and json.loads(result.stdout)["comparison"]["different"] == 1
        for proc in apps.values():
            user.PostMessageW(wait(lambda: window(proc.pid)), 0x10, 0, 0)
            assert proc.wait(6) == 0


def trends():
    frames = [dict(serial=i, present=20000 if i==7 else 1000, cache=dict(hits=3, misses=1),
                   lifecycle=[i, 0], causes=dict(work=[], events=[], capture=False, incomplete=False),
                   **{name: i if name == "textEntries" else None for name in
                      ("textEntries","pixelBytes","scratchBytes","imageBytes","glyphEntries","gpuBytes","atlasBytes")})
              for i in range(8)]
    report = analyze(frames)
    assert report["slowest"]["serial"] == 7 and report["presentUs"]["p50"] == 1000
    assert report["growth"]["textEntries"]["sustainedGrowth"] and report["hitRatio"] == .75
    assert report["mountDisposeDelta"] == [7, 0]


if __name__ == "__main__":
    trends()
    with tempfile.TemporaryDirectory(dir="target") as folder:
        run(sys.argv[1], sys.argv[2:], Path(folder))
    print("PASS")
