"""Windows real-window protocol check. Pass native client, demo executable and optionally --skia-gpu."""
import ctypes
import json
from pathlib import Path
import subprocess as sp
import sys
import tempfile
import time

from test_live_inspector import user, wait, window
from gpu_probe import require_hardware


def demo_window(pid):
    hwnd = window(pid)
    if not hwnd:
        return None
    title = ctypes.create_unicode_buffer(128)
    user.GetWindowTextW(hwnd, title, len(title))
    return hwnd if title.value == "Ruvis Live Probe" else None


def run(client, demo, backend, directory, write):
    args = [demo, "--framework", *backend]
    if write:
        args += ["--edits", "--capture"]
    with sp.Popen(args, stdout=sp.PIPE, encoding="utf-8") as app:
        try:
            key = app.stdout.readline()
            hwnd = wait(lambda: demo_window(app.pid))
            def cli(*args):
                return sp.run([client, *args], input=key, encoding="utf-8", stdout=sp.PIPE,
                              timeout=30, check=True).stdout
            with sp.Popen([client, "--stream"], stdin=sp.PIPE, stdout=sp.PIPE, encoding="utf-8") as stream:
                try:
                    stream.stdin.write(key)
                    def ask(op, error=None, **kw):
                        for _ in range(100):
                            stream.stdin.write(json.dumps(dict(version=1, op=op, **kw)) + "\n")
                            stream.stdin.flush()
                            reply = json.loads(stream.stdout.readline())
                            if reply.get("error") != "pending":
                                assert reply.get("error") == error, (op, reply.get("error"))
                                return reply.get("result")
                            time.sleep(.03)
                        raise TimeoutError(op)
                    base = ask("snapshot")
                    gpu = base["frame"]["gpu"] or {}
                    print("renderer", gpu.get("renderer"), "edits", write)
                    if backend:
                        assert gpu["renderer"] and not gpu["fallback"]
                        require_hardware(gpu["renderer"])
                    h = next(n["id"] for n in base["nodes"] if n["role"] == "Button")
                    def node():
                        return next(n for n in ask("snapshot")["nodes"] if n["id"] == h)
                    if write:
                        for name, value in [("width", 186), ("height", 44), ("padding", 5),
                                            ("color", 0x57ACAB), ("opacity", .5)]:
                            ask("override", property=name, node=h, value=value)
                        n = node()
                        assert n["box"]["size"] == [186, 44] and n["opacity"] == .5
                        assert n["box"]["padding"] == [5]*4
                        ask("undo")
                        assert node()["opacity"] == 1
                        ask("restore")
                        assert node()["box"]["size"] == [220, 56]
                        ask("capture")
                        image = ask("pixels")
                        assert len(image["rgb"]) == 6*base["size"][0]*base["size"][1]
                        ask("override", property="width", node=h, value=155)
                        assert node()["box"]["size"][0] == 155
                        frames = ask("timeline")["frames"]
                        assert frames and all("isolations" in f for f in frames)
                        print("frames", len(frames), "layers", sum(len(f["isolations"]) for f in frames))
                    else:
                        ask("override", "editDenied", property="width", node=h, value=155)
                        ask("capture", "captureDenied")
                finally:
                    stream.stdin.close()
                assert stream.wait(10) == 0
            report = json.loads(cli("--dump"))
            assert next(n for n in report["snapshot"]["nodes"] if n["id"] == h)["box"]["size"] == [220, 56]
            trace = directory / f"{write}.trace"
            cli("--record", trace, "--samples", "2")
            assert key.strip() not in trace.read_text(encoding="utf8")
            data = json.loads(cli("--open", trace, "--sample", "0", "--analyze", "--baseline", trace))
            assert data["comparison"]["added"] == 0
            for page in ["render", "performance", "memory"]:
                image = directory / f"{write}-{page}.png"
                cli("--open", trace, "--sample", "1", "--page", page, "--save", image)
                assert image.read_bytes().startswith(b"\x89PNG")
            assert demo_window(app.pid) == hwnd
            assert user.PostMessageW(hwnd, 16, 0, 0)
            try:
                assert app.wait(10) == 0
            except sp.TimeoutExpired:
                print("WM_CLOSE timeout, HWND alive", bool(user.IsWindow(hwnd)))
                raise
        finally:
            if app.poll() is None:
                app.kill()


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as folder:
        for enabled in [False, True]:
            run(sys.argv[1], sys.argv[2], sys.argv[3:], Path(folder), enabled)
    print("PASS")
