"""Compare isolated Cargo targets, with warm dependency downloads, in sequence."""
import os
from pathlib import Path
import subprocess
import time
import json

from verify import ROOT


def main():
    os.chdir(ROOT)
    out = ROOT / "target" / "verify-bench" / str(time.time_ns())
    out.mkdir(parents=True)
    print(out, flush=True)
    reference = None
    report = []
    for mode in ("baseline", "build-only"):
        target = str(out / mode)
        env = dict(os.environ, CARGO_TARGET_DIR=target, CARGO_BUILD_BUILD_DIR=target)
        for state in ("cold", "warm"):
            stages = {}
            for verb in (["check"] if mode == "baseline" else []) + ["build", "test"]:
                args = (["--test", "contract", "--test", "media_profile"]
                        if verb == "test" else ["--example", "platform_probe"])
                cmd = ["cargo", verb, "--locked", "-p", "ruvis", "--features", "desktop", *args]
                log = out / f"{mode}-{state}-{verb}.log"
                start = time.perf_counter()
                with log.open("wb") as f:
                    subprocess.run(cmd, env=env, stdout=f, stderr=subprocess.STDOUT, check=True)
                stages[verb] = round(time.perf_counter() - start, 3)
            tests = sorted(line for line in log.read_text(encoding="utf8", errors="replace").splitlines()
                           if line.startswith("test ") and " ... " in line)
            if not tests or (reference is not None and tests != reference):
                raise RuntimeError("test inventory mismatch")
            reference = tests
            print(mode, state, stages, len(tests), flush=True)
            report.append(dict(mode=mode, state=state, seconds=stages, tests=tests))
            (out / "report.json").write_text(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
