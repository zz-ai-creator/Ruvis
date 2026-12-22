"""Windows visible-desktop regression. Run separately for software and --gles."""
import ctypes as c
import json
import os
from pathlib import Path
import subprocess
import sys
import time
from inspector import Client, App

user = c.windll.user32
user.SetProcessDpiAwarenessContext(-4)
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
        if "--gles" in sys.argv:
            assert gpu and gpu["renderer"] and not gpu["fallback"] and not gpu["readback"]
        assert "Change color" not in json.dumps(snap)
        assert {"hidden", "zeroSize", "overflowCandidate"} <= {d["code"] for d in snap["diagnostics"]}
        button = next(n["id"] for n in snap["nodes"] if n["role"] == "Button")
        x, y, r, b = next(d["bounds"] for d in snap["draw"] if d["id"] == button)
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
        ask("clear")
        wait(lambda: pixel() == base)
        ask("highlight", node=button)
        wait(lambda: pixel() == 0xffca00)
    wait(lambda: pixel() == base)
    with Client(key) as client:
        for msg in (0x200, 0x201, 0x202):
            user.PostMessageW(hwnd, msg, int(msg == 0x201), param)
        wait(lambda: pixel() == 0x9b397c)
        data = wait(lambda: client.ask("snapshot"))
        kinds = [e["kind"] for e in data["liveEvents"]]
        print("events", kinds)
        assert {"focus", "capture", "activate", "down", "up"} <= set(kinds)
        assert data["resources"]["imageBytes"] == 0
        # Let outstanding native focus and pointer redraws settle before testing idle.
        time.sleep(.6)
        t = client.ask("timeline")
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
