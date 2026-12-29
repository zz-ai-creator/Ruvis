"""Time the Skia Vulkan renderer on Windows x64.

Run once per process using a decimal hardware adapter LUID. The ETW
interval includes the probe handshake. The child's init_us measures
only its own renderer construction. Neither measurement is a release gate.
"""
import argparse
import json
from pathlib import Path
import re
import subprocess
import sys
import threading

from gpu_probe import require_hardware


def skia_device(exe, luid, marker):
    with subprocess.Popen([exe, str(luid), "--probe-device"], stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, encoding="utf8") as probe:
        # Bound blocked reads and ensure a failed child never waits for input.
        timer = threading.Timer(20, probe.kill)
        timer.start()
        try:
            if probe.stdout.readline().strip() != "ready":
                raise RuntimeError("Missing device probe handshake")
            if marker:
                marker("create-start")
            print("start", file=probe.stdin, flush=True)
            response = probe.stdout.readline().strip()
            if marker:
                marker("create-stop")
            print("stop", file=probe.stdin, flush=True)
            match = re.fullmatch(r"init_us=(\d+) renderer=(.+)", response)
            if probe.wait() or not match:
                raise RuntimeError(f"Invalid device response {response!r}")
            require_hardware(match[2])
            return dict(adapter=match[2], luid=luid, us=dict(init_us=int(match[1])))
        finally:
            timer.cancel()
            if probe.poll() is None:
                probe.kill()


def main(marker=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("app", type=Path, metavar="EFFECT_MATRIX")
    parser.add_argument("luid", type=int)
    args = parser.parse_args()
    if sys.platform != "win32" or sys.maxsize != 2**63 - 1:
        parser.error("requires 64-bit Windows")
    print(json.dumps(skia_device(args.app.resolve(strict=True), args.luid, marker)))


if __name__ == "__main__":
    main()
