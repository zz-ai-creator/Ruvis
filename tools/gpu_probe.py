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
    rows = re.findall(r"^(window )?renderer=(.+)$", log, re.M)
    if ([label for label, _ in rows] != ["", "window "]
            or len(set(name for _, name in rows)) != 1
            or log.splitlines().count("verified 15360 RGB pixels") != 2):
        raise ValueError("Expected matching offscreen and window probes, both pixel-verified")
    renderer = rows[0][1]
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
