"""Check the actual Vulkan renderer and both native platform probe results."""
import argparse
from pathlib import Path
import re


def require_hardware(renderer):
    if "Skia Vulkan (" not in renderer or re.search(
            r"swiftshader|llvmpipe|lavapipe|softpipe|warp|software|Microsoft Basic|\bcpu\b",
            renderer, re.I):
        raise ValueError(f"Expected a hardware Vulkan device, got {renderer!r}")


def stages(log):
    return [(key, int(us)) for key, us in
            re.findall(r"^skia_gpu ([a-z-]+) (\d+) us$", log, re.M)]


def check_contexts(log, reused):
    # Device preparation creates no Ganesh context. Each real window or
    # offscreen renderer creates exactly one, even on a shared device.
    expected = []
    for shared in reused:
        expected.extend(["reuse" if shared else "initialize", "create-context"])
    actual = [stage for stage, _ in stages(log)
              if stage in ("initialize", "reuse", "create-context")]
    if actual != expected:
        raise ValueError(f"Unexpected device and context events {actual}, expected {expected}")


def check_platform(log, device):
    # Window exposure can deliver another frame before close takes effect.
    # Require an independent full readback after every renderer announcement.
    records = [line for line in log.splitlines()
               if line.startswith(("renderer=", "window renderer=", "verified "))]
    if len(records) < 4 or not records[0].startswith("renderer="):
        raise ValueError("Expected matching offscreen and window probes, both pixel-verified")
    renderer = records[0].removeprefix("renderer=")
    for i in range(0, len(records), 2):
        if i and records[i] != f"window renderer={renderer}":
            raise ValueError(f"Expected window on {renderer!r}, got {records[i]!r}")
        if i + 1 == len(records) or records[i + 1] != "verified 15360 RGB pixels":
            raise ValueError(f"Missing full readback for {records[i]!r}")
    if device == "lavapipe":
        if ("Skia Vulkan (" not in renderer or ", software)" not in renderer
                or not re.search("llvmpipe|lavapipe", renderer, re.I)):
            raise ValueError(f"Expected the software Vulkan diagnostic, got {renderer!r}")
    else:
        require_hardware(renderer)
    return renderer


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("log", type=Path)
    parser.add_argument("--device", choices=("default", "lavapipe"), default="default")
    args = parser.parse_args()
    print(args.device, check_platform(args.log.read_text(encoding="utf8"), args.device))
