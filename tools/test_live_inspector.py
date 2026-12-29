"""Windows visible-desktop regression. Run separately for software and --skia-gpu."""
import ctypes as c
import json
import os
from pathlib import Path
import subprocess
import sys
import time
# Set the pointer-sized DPI context before any toolkit initializes user32.
c.windll.user32.SetProcessDpiAwarenessContext(c.c_void_p(-4))
from inspector import Client, App
from gpu_probe import require_hardware
from inspector_depth import Replica, analyze, capture, compare, query

user = c.windll.user32
gdi = c.windll.gdi32


def wait(probe):
    deadline = time.monotonic() + 6
    while time.monotonic() < deadline:
        try:
            result = probe()
            if result:
                return result
        except RuntimeError as exc:
            if str(exc) != "pending":
                raise
        time.sleep(.04)
    raise AssertionError(probe)


def window(pid):
    handles = []

    @c.WINFUNCTYPE(c.c_bool, c.c_void_p, c.c_void_p)
    def visit(hwnd, _):
        owner = c.c_ulong()
        user.GetWindowThreadProcessId(hwnd, c.byref(owner))
        if owner.value == pid and user.IsWindowVisible(hwnd):
            handles.append(hwnd)
        return True

    user.EnumWindows(visit, 0)
    return handles and handles[0]


def test(app, key):
    hwnd = wait(lambda: window(app.pid))
    user.SetForegroundWindow(hwnd)
    try:
        with Client(key.split(":")[0] + ":bad"):
            raise AssertionError("unauthenticated")
    except RuntimeError as e:
        assert str(e) == "unauthorized"
    with Client(key) as client:
        ask = client.ask
        for req, err in [({"version": 2}, "version"), ({"op": "write", "version": 1}, "operation"),
                         ({"version": 1, "op": "highlight", "node": "stale"}, "notDrawn")]:
            assert client.exchange(req)["error"] == err
        snap = wait(lambda: ask("snapshot"))
        gpu = snap["frame"]["gpu"]
        print("backend", gpu, "scale", snap["scale"], "issues", snap["diagnostics"])
        if "--skia-gpu" in sys.argv:
            assert gpu and gpu["renderer"] and not gpu["fallback"] and not gpu["readback"]
            require_hardware(gpu["renderer"])
        assert "Change color" not in json.dumps(snap)
        assert {"hidden", "zeroSize", "overflowCandidate"} <= {d["code"] for d in snap["diagnostics"]}
        button = next(n["id"] for n in snap["nodes"] if n["role"] == "Button")
        x, y, r, b = next(d["bounds"] for d in snap["draw"] if d["id"] == button)
        assert ask("locate", file="demo/Probe", line=1) == [button]
        replica = Replica()
        assert replica.read(client)["nodes"] == snap["nodes"]
        assert query(replica.read(client), {"component": "Button"})[0]["id"] == button
        if "--capture" in sys.argv:
            whole, meta = capture(client)
            crop, region = capture(client, button)
            assert region["rect"] == [x, y, r, b] and region["scale"] == snap["scale"]
            assert compare(crop, whole.crop(region["rect"]))["exact"]
            assert crop.getpixel((10, 10)) == (21, 84, 176)
            if gpu:
                assert ask("timeline")["frames"][-1]["readbackBytes"] == whole.width*whole.height*4
        else:
            assert client.exchange(dict(version=1, op="capture"))["error"] == "captureDenied"
        mid = (x+r)//2
        param = mid | (((y+b)//2) << 16)

        def pixel():
            dc = user.GetDC(hwnd)
            try:
                return gdi.GetPixel(dc, mid, y)
            finally:
                user.ReleaseDC(hwnd, dc)

        base = pixel()
        print("original", hex(base))
        assert base == 0xb05415
        assert ask("pick", x=mid, y=(y+b)//2) == button
        time.sleep(.5)
        ask("follow")
        point = (c.c_long * 2)(mid, (y+b)//2)
        assert user.ClientToScreen(hwnd, point)
        assert user.SetCursorPos(point[0]-8, point[1])
        assert user.SetCursorPos(*point)
        wait(lambda: pixel() == 0xffca00)
        assert wait(lambda: ask("snapshot"))["selection"] == button
        if "--capture" in sys.argv:
            highlighted, _ = capture(client, button)
            assert compare(crop, highlighted)["exact"]
        ask("clear")
        wait(lambda: pixel() == base)
        ask("highlight", node=button)
        wait(lambda: pixel() == 0xffca00)
    wait(lambda: pixel() == base)
    with Client(key) as client:
        replica = Replica()
        before = wait(lambda: replica.read(client))
        for msg in (0x200, 0x201, 0x202):
            user.PostMessageW(hwnd, msg, int(msg == 0x201), param)
        wait(lambda: pixel() == 0x9b397c)
        data = wait(lambda: client.ask("snapshot"))
        after = wait(lambda: replica.read(client))
        assert after["focus"] == button and before["focus"] != button
        assert after["nodes"] == data["nodes"] and after["draw"] == data["draw"]
        kinds = [e["kind"] for e in data["liveEvents"]]
        print("events", kinds)
        assert {"focus", "capture", "activate", "down", "up"} <= set(kinds)
        assert data["resources"]["imageBytes"] == 0
        # Let outstanding native focus and pointer redraws settle before testing idle.
        time.sleep(.6)
        t = client.ask("timeline")
        assert any(e["kind"] == "visual" and e["node"] == button
                   for f in t["frames"] for e in f["causes"]["events"])
        assert analyze(t["frames"], 1)["slowest"]
        if gpu:
            assert all(not f["readbackBytes"] for f in t["frames"])
        assert t["frames"] and t["frames"][-1]["glyphEntries"] is not None
        for _ in range(5):
            client.ask("snapshot")
            time.sleep(.09)
        print("serial",t["serial"],client.ask("timeline")["serial"])
        assert client.ask("timeline")["serial"] == t["serial"]
        import tkinter as tk
        root = tk.Tk()
        ui = App(root, client)
        root.update()
        assert ui.tree.exists(button)
        root.destroy()
    cmd = [sys.executable, str(Path(__file__).with_name("inspector.py")), "snapshot"]
    out = subprocess.check_output(cmd, env=dict(os.environ, RUVIS_INSPECTOR=key))
    assert json.loads(out)["version"] == 1
    for expected, code in [(1, 0), (0, 1)]:
        result = subprocess.run(cmd[:-1]+["assert", "--where", '{"role":"Button"}',
                                "--count", str(expected)], env=dict(os.environ, RUVIS_INSPECTOR=key),
                                capture_output=True)
        assert result.returncode == code and json.loads(result.stdout)["count"] == 1
    user.PostMessageW(hwnd, 0x10, 0, 0)
    assert app.wait(6) == 0
    print("PASS")


if __name__ == "__main__":
    old = (c.c_long * 2)()
    assert user.GetCursorPos(old)
    with subprocess.Popen(sys.argv[1:], stdout=subprocess.PIPE, text=True) as proc:
        try:
            test(proc, proc.stdout.readline().strip())
        finally:
            user.SetCursorPos(*old)
            if proc.poll() is None:
                proc.kill()
