"""Compare two independently built release checkpoints.rs test executables."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import statistics
import subprocess


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("base", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    programs = {"base": args.base.resolve(), "candidate": args.candidate.resolve()}
    hashes = {name: hashlib.sha256(path.read_bytes()).hexdigest()
              for name, path in programs.items()}
    if len(set(hashes.values())) != 2:
        raise SystemExit("Identical executables. Check source and Cargo build directories.")
    results = []
    for pair in range(6):
        for name in list(programs)[::1 if pair % 2 == 0 else -1]:
            log = subprocess.check_output(
                [programs[name], "--ignored", "--nocapture", "--test-threads=1",
                 "--exact", "dispersed_resizes"], encoding="utf8", timeout=120)
            rows = [dict((k, int(x)) for k, x in re.findall(r"(\w+)=(\d+)", line))
                    for line in log.splitlines() if "records=" in line]
            if "1 passed" not in log or [r["records"] for r in rows] != [100000, 1000000]:
                raise RuntimeError(log)
            results.extend(dict(version=name, pair=pair, **r) for r in rows)
    args.output.write_text(json.dumps(dict(sha256=hashes, samples=results), indent=2),
                           encoding="utf8")
    for n in (100000, 1000000):
        for name in programs:
            group = [s for s in results if s["records"] == n and s["version"] == name]
            print(n, name, {k: statistics.median(s[k] for s in group)
                            for k in ("p50", "p99", "max", "sum", "peak", "compactions")})


if __name__ == "__main__":
    main()
