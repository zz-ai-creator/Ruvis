"""Check cross-window dispatch with synthetic Win32 messages on a desktop."""
import ctypes
from ctypes import wintypes
from pathlib import Path
import subprocess
import sys
import time


def verify(binary):
    user = ctypes.windll.user32
    user.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))
    user.FindWindowW.restype = wintypes.HWND
    process = subprocess.Popen([str(binary)], stdout=subprocess.PIPE, stderr=subprocess.STDOUT)

    def find(name):
        handle = user.FindWindowW(None, "Transfer · " + name)
        if handle:
            pid = wintypes.DWORD()
            user.GetWindowThreadProcessId(wintypes.HWND(handle), ctypes.byref(pid))
            if pid.value == process.pid:
                return wintypes.HWND(handle)
        return None

    source = target = None
    try:
        for _ in range(100):
            source, target = find("North"), find("South")
            if source and target:
                break
            time.sleep(0.05)
        if not source or not target:
            raise RuntimeError("The two transfer windows did not open")
        gap = round(430 * user.GetDpiForWindow(source) / 96)
        for index, window in enumerate([source, target]):
            if not user.SetWindowPos(window, 0, 30 + gap * index, 80, 0, 0, 0x0015):
                raise ctypes.WinError()
        time.sleep(0.5)

        def point(window, x, y):
            scale = user.GetDpiForWindow(window) / 96
            p = wintypes.POINT(round(x * scale), round(y * scale))
            if not user.ClientToScreen(window, ctypes.byref(p)):
                raise ctypes.WinError()
            if not user.ScreenToClient(source, ctypes.byref(p)):
                raise ctypes.WinError()
            return ((p.y & 0xffff) << 16) | (p.x & 0xffff)

        start = point(source, 40, 28)
        finish = point(target, 98, 76)
        # Keep move and down adjacent. No movement of the user's physical cursor.
        for message, buttons, pos in [
            (0x200, 0, start),
            (0x201, 1, start),
            (0x200, 1, point(source, 66, 28)),
            (0x200, 1, finish),
            (0x202, 0, finish),
        ]:
            if not user.PostMessageW(source, message, buttons, pos):
                raise ctypes.WinError()
        time.sleep(0.25)
    finally:
        for window in (source, target):
            if window:
                user.PostMessageW(window, 0x10, 0, 0)
        try:
            output = process.communicate(timeout=6)[0]
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()
            raise
    if process.returncode or output.strip() != b"South: Received North":
        raise RuntimeError((process.returncode, output))
    print(output.decode().strip())


if __name__ == "__main__":
    verify(Path(sys.argv[1]).resolve(strict=True))
