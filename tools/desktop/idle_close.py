"""Check that the last Windows client exits without an extra input message."""
import ctypes
from ctypes import wintypes
import subprocess
import sys
import time

user = ctypes.WinDLL("user32", use_last_error=True)
user.FindWindowExW.argtypes = [wintypes.HWND, wintypes.HWND, wintypes.LPCWSTR, wintypes.LPCWSTR]
user.FindWindowExW.restype = wintypes.HWND
user.GetWindowThreadProcessId.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.DWORD)]
user.PostMessageW.argtypes = [wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM]
user.IsWindow.argtypes = [wintypes.HWND]


def find(pid):
    handle = None
    while True:
        handle = user.FindWindowExW(None, handle, None, "Ruvis idle close")
        if not handle:
            return None
        owner = wintypes.DWORD()
        user.GetWindowThreadProcessId(handle, ctypes.byref(owner))
        if owner.value == pid:
            return handle


def check(exe, count):
    with subprocess.Popen([exe, "--idle-close"], stderr=subprocess.PIPE) as child:
        try:
            deadline = time.monotonic() + 10
            while not (hwnd := find(child.pid)):
                if child.poll() is not None or time.monotonic() >= deadline:
                    raise RuntimeError("Window failed to open")
                time.sleep(.02)
            time.sleep(.6)
            for _ in range(count):
                if not user.PostMessageW(hwnd, 0x20A, (120 << 16), 0):
                    raise ctypes.WinError(ctypes.get_last_error())
                time.sleep(.025)
            time.sleep(.25)
            start = time.monotonic()
            if not user.PostMessageW(hwnd, 0x10, 0, 0):
                raise ctypes.WinError(ctypes.get_last_error())
            try:
                child.wait(3)
            except subprocess.TimeoutExpired:
                print(count, "timeout, HWND alive", bool(user.IsWindow(hwnd)), flush=True)
                return False
            elapsed = time.monotonic() - start
            output = child.stderr.read()
            print(count, child.returncode, round(elapsed * 1000, 2), "ms", flush=True)
            return child.returncode == 0 and b"presented" in output and b"returned" in output
        finally:
            if child.poll() is None:
                child.kill()
                child.wait()


if __name__ == "__main__":
    results = [check(sys.argv[1], n) for n in (0, 1, 7, 48)]
    sys.exit(0 if all(results) else 1)
