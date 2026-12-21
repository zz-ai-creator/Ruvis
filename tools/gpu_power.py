"""Correlate D3D11 creation and DxgKrnl power IRPs on Windows x64.

Use a quiet system. The ETL is machine-wide and may contain sensitive data.
Only the derived JSON contains relative timestamps and anonymous adapter slots.
"""
import argparse
import ctypes as c
from datetime import datetime
import json
import os
from pathlib import Path
import subprocess
import sys
import time
import uuid
import xml.etree.ElementTree as ET

import d3d_start

PROVIDER = uuid.UUID("94885dce-032b-47ea-92f5-35668ec28561")


def child():
    reg = c.c_uint64()
    adv = c.WinDLL("advapi32.dll", winmode=0x800)
    status = adv.EventRegister(PROVIDER.bytes_le, None, None, c.byref(reg))
    if status:
        raise c.WinError(status)

    def mark(name):
        status = adv.EventWriteString(reg, 4, c.c_uint64(1), name)
        if status:
            raise c.WinError(status)

    try:
        d3d_start.main(mark)
    finally:
        adv.EventUnregister(reg)


def timeline(path):
    slots = {}
    samples = []
    start = None
    lost = None
    for _, event in ET.iterparse(path):
        event.tag = event.tag.split("}")[-1]
        if event.tag != "Event":
            continue
        provider = event.find("System/Provider")
        data = {x.get("Name"): x.text for x in event.findall("EventData/Data")}
        if "EventsLost" in data:
            lost = int(data["EventsLost"]) + int(data["BuffersLost"])
        if provider.get("Guid", "").lower() == "{" + str(PROVIDER) + "}":
            marker = event.findtext("Data")
            stamp = datetime.fromisoformat(event.find("System/TimeCreated").get("SystemTime"))
            if marker == "create-start" and start is None:
                start = stamp
                samples.append(dict(irp=[], requests=[]))
            elif marker == "create-stop" and start is not None:
                samples[-1]["interval_us"] = round((stamp - start).total_seconds() * 1e6)
                start = None
            else:
                raise ValueError("Unexpected marker sequence")
        elif (start is not None and provider.get("Name") == "Microsoft-Windows-DxgKrnl"
              and event.findtext("System/EventID") in ("236", "237")
              and "DevicePowerState" in data):
            stamp = datetime.fromisoformat(event.find("System/TimeCreated").get("SystemTime"))
            slot = slots.setdefault(data["AdapterHandle"], len(slots))
            key = "irp" if event.findtext("System/EventID") == "237" else "requests"
            samples[-1][key].append(dict(slot=slot, state=int(data["DevicePowerState"]),
                                         offset_us=round((stamp - start).total_seconds() * 1e6)))
        event.clear()
    if lost != 0 or start is not None:
        raise RuntimeError("Incomplete trace or missing ETW counters")
    return samples


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("luid", type=int)
    parser.add_argument("--angle", action="store_true", help="trace ANGLE eglInitialize instead of external D3D11 creation")
    parser.add_argument("--pairs", type=int, default=3)
    parser.add_argument("--idle", type=float, default=2)
    args = parser.parse_args()
    if args.pairs < 1 or args.idle < 0:
        parser.error("positive pairs and non-negative idle required")
    root = Path(os.environ.get("CARGO_TARGET_DIR", "target")).resolve()
    root = root / "gpu-power" / str(time.time_ns())
    root.mkdir(parents=True)
    print(root, flush=True)
    providers = "Microsoft-Windows-DxgKrnl 0x2000000000000200 5" + chr(10)
    providers += "{" + str(PROVIDER) + "} 0x1 5" + chr(10)
    (root / "providers.txt").write_text(providers, encoding="ascii")
    session = "RuvisPower-" + uuid.uuid4().hex
    system = Path(os.environ["SystemRoot"]) / "System32"
    logman = system / "logman.exe"
    rows = []
    subprocess.run([logman, "start", session, "-pf", "providers.txt", "-o", root / "power.etl",
                    "-ets"], cwd=root, check=True)
    try:
        for i in range(args.pairs * 2):
            if i % 2 == 0:
                time.sleep(args.idle)
            proc = subprocess.run([sys.executable, "-B", Path(__file__).resolve(), "--child",
                                   args.directory.resolve(), str(args.luid), *(["--angle"] if args.angle else [])], cwd=root,
                                  capture_output=True, text=True, timeout=30)
            if proc.returncode:
                raise RuntimeError(proc.stderr)
            rows.append(json.loads(proc.stdout))
    finally:
        subprocess.run([logman, "stop", session, "-ets"], cwd=root, check=True)
    subprocess.run([system / "tracerpt.exe", "power.etl", "-of", "XML", "-o", "power.xml",
                    "-y"], cwd=root, check=True, stdout=subprocess.DEVNULL)
    for i, (row, events) in enumerate(zip(rows, timeline(root / "power.xml"), strict=True)):
        row["etw"] = events
        row["idle_s"] = args.idle if i % 2 == 0 else 0
        print(row["us"]["egl_initialize" if args.angle else "create_device"], events["irp"])
    (root / "results.json").write_text(json.dumps(rows, indent=2), encoding="utf-8")


if __name__ == "__main__":
    if sys.argv[1:2] == ["--child"]:
        del sys.argv[1]
        child()
    else:
        main()
