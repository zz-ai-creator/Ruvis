"""Release Settings acceptance. Raw native values are microseconds, web milliseconds."""
import argparse
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import re
import statistics
import subprocess
import threading
import time

p = argparse.ArgumentParser()
p.add_argument("exe", type=Path)
p.add_argument("adapters", nargs="+", type=int)
p.add_argument("--chrome")
p.add_argument("--rounds", type=int, default=5)
p.add_argument("--targets", action="store_true")
args = p.parse_args()
if not __debug__:
    raise RuntimeError("Run without Python -O")
assert args.rounds > 0 and len(set(args.adapters)) == len(args.adapters)
root = Path(os.environ.get("CARGO_TARGET_DIR", "target")).resolve()
out = root / "application-perf" / str(time.time_ns())
out.mkdir(parents=True)
print(out, flush=True)
rows = {}
renderers = {}
provisional = {}


def record(key, first, ready, samples):
    assert len(samples) == 120
    tail = sorted(samples[20:])
    rows.setdefault(key, []).append([first, ready, tail[49], tail[94]])
    print(key, first, ready, tail[94], flush=True)


def run(mode, adapter, i, verify=False):
    name = f"{mode}-{adapter}-{i}"
    cache = out / (f"verify-cache-{adapter}-{mode}" if verify else f"cache-{adapter}-{mode}")
    cache.mkdir(exist_ok=True)
    cmd = [str(args.exe.resolve()), "--application", mode, str(adapter)]
    pixels = out / (name + ".rgba")
    if verify:
        cmd.append(str(pixels))
    with (out / (name + ".log")).open("wb") as log:
        subprocess.run(cmd, env=dict(os.environ, RUVIS_PROGRAM_CACHE=str(cache)),
                       stdout=log, stderr=subprocess.STDOUT, check=True, timeout=45)
    lines = (out / (name + ".log")).read_text().splitlines()
    first, ready, *samples, end = lines
    assert first.startswith("first ") and ready.startswith("ready ")
    assert end.startswith("end 3840 ") and 0 < int(end.split()[2]) < 100
    assert all(s.startswith("sample ") for s in samples) and len(samples) == 120
    if mode != "software":
        renderer = ready.split(" ",4)[4]
        assert "ANGLE" in renderer and not re.search("swiftshader|llvmpipe|warp|software|Microsoft Basic", renderer, re.I)
        assert renderers.setdefault(adapter, renderer) == renderer
        assert len(set(renderers.values())) == len(renderers)
    used = int(first.split()[3])
    assert mode == "progressive" or not used
    if mode == "progressive":
        provisional.setdefault(adapter, []).append(used)
    if verify:
        if args.targets and mode == "progressive":
            assert used, "Did not exercise software handoff during pixel verification"
        return pixels.read_bytes()
    record(f"{mode}-{adapter}", int(first.split()[1])/1000, int(ready.split()[1])/1000,
           [int(s.split()[1])/1000 for s in samples])


def web():
    from playwright.sync_api import sync_playwright

    handler = partial(SimpleHTTPRequestHandler, directory=str(root / "settings"))
    with ThreadingHTTPServer(("127.0.0.1", 0), handler) as server, sync_playwright() as pw:
        threading.Thread(target=server.serve_forever, daemon=True).start()
        browser = pw.chromium.launch(executable_path=args.chrome)
        for i in range(args.rounds):
            for gpu in ([True, False] if i % 2 else [False, True]):
                page = browser.new_page(viewport={"width": 940, "height": 720})
                page.goto(f"http://127.0.0.1:{server.server_port}/?test" + ("&gpu" if gpu else ""))
                page.wait_for_function("!!window.probe")
                result = page.evaluate("""async () => {
                    const {api, send, startupMs} = probe;
                    const x=api.query(18)+10, y=api.query(19)+16;
                    send(2,x,y); send(3,x,y);
                    const times=[];
                    for(let i=0;i<120;i++){
                        await new Promise(requestAnimationFrame);
                        const t=performance.now();
                        send(4,430,400,32);
                        times.push(performance.now()-t);
                    }
                    return {startupMs,times,offset:api.query(6),stats:probe.stats||null};
                }""")
                result["renderer"] = page.locator("output").inner_text()
                result["browser"] = browser.version
                key = "webgl2" if gpu else "web-software"
                (out / f"{key}-{i}.json").write_text(json.dumps(result))
                assert result["offset"] == 3840 and bool(result["stats"]) == gpu, result["renderer"]
                if gpu:
                    assert not re.search("swiftshader|llvmpipe|warp|software|Microsoft Basic", result["renderer"], re.I)
                record(key, result["startupMs"], result["startupMs"], result["times"])
                page.close()
        browser.close()
        server.shutdown()


for i in range(args.rounds):
    run("software", 0, i)
    for adapter in args.adapters:
        for mode in (["progressive", "gpu"] if i % 2 else ["gpu", "progressive"]):
            run(mode, adapter, i)
for adapter in args.adapters:
    assert run("gpu", adapter, "verify", True) == run("progressive", adapter, "verify", True)
if args.chrome:
    web()
summary = {k: list(map(statistics.median, zip(*v))) for k, v in rows.items()}
(out / "results.json").write_text(json.dumps(dict(ms=summary, rounds=rows, adapters=renderers, provisional=provisional), indent=2))
print(summary)
if args.targets:
    assert all(any(v[:-1]) for v in provisional.values())
    for key, (first, ready, median, p95) in summary.items():
        assert p95 <= 1000/60, key
        if key.startswith("progressive"):
            assert first <= 100 and first < summary[key.replace("progressive","gpu")][0], key
