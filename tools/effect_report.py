"""Summarize effect_matrix LUID logs and the --native WebGL2 log."""
import ast
import math
import statistics
import sys
from pathlib import Path


def summary(values):
    return (round(statistics.median(values), 4),
            round(sorted(values)[math.ceil(len(values) * 0.9) - 1], 4))


def report(path):
    lines = Path(path).read_text(encoding="utf-8-sig").splitlines()
    if lines[0].startswith("Some("):
        renderer = lines[0]
        rows = [list(map(int, s.split())) for s in lines[1:]]
        assert len(rows) == 52
        for i, (frame, _, _, upload, read, passes, diff, peak, _) in enumerate(rows):
            assert frame == i and passes > 0 and upload == diff == peak == 0
            assert read == (192 * 128 * 4 if i < 12 else 0)
        timed = [(r[1]/1e6, r[2]/1e6, r[8]/1e6) for r in rows[12:]]
    else:
        renderer, rows = ast.literal_eval(next(s for s in lines if s.startswith("['")))
        assert len(rows) == 52 and all(row[2] == 0 for row in rows)
        assert lines[-3:] == [f"Chrome RGB {i} 0" for i in (0, 104, 208)]
        timed = [(sw, gpu, finish) for sw, gpu, _, finish in rows[12:]]
    print(renderer)
    for label, values in zip(("software", "submit", "finish"), zip(*timed)):
        print(label, "median / p90 ms", *summary(values))
    return renderer, [summary(v) for v in zip(*timed)]


if __name__ == "__main__":
    for log in sys.argv[1:]:
        report(log)
