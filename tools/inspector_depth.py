"""Pure client-side inspection. No template evaluation or application commands."""
from collections import Counter
from math import ceil
import time


class Replica:
    """Reconstruct a complete v1 snapshot from per-connection updates."""
    def __init__(self):
        self.revision = None
        self.rows = {"nodes": {}, "draw": {}}
        self.order = {}

    def read(self, client):
        patch = client.ask("delta", since=self.revision)
        state = patch["state"]
        for table, rows in self.rows.items():
            change = patch[table]
            if patch["reset"]:
                rows.clear()
            for key in change["remove"]:
                del rows[key]
            rows.update((row["id"], row) for row in change["put"])
            if "order" in change:
                self.order[table] = change["order"]
            state[table] = [rows[k] for k in self.order[table]]
        self.revision = patch["revision"]
        return state


def analyze(frames, budget=16667):
    """Durations are inclusive microseconds. Present includes layout and paint."""
    if budget <= 0:
        raise ValueError("budget must be positive")
    costs = sorted(f["present"] for f in frames if f["present"] is not None)
    quantiles = {f"p{p}": costs[ceil(len(costs)*p/100)-1] if costs else None
                 for p in (50, 90, 95, 99, 100)}
    slow = []
    repeated = Counter()
    growth = {}
    cache = Counter()
    mounts = None
    work = {}
    for frame in frames:
        cache.update(frame["cache"])
        for entry in frame["causes"]["work"]:
            work.setdefault(entry["node"], Counter()).update({
                "measures": entry["measures"], "uploadBytes": entry["uploadBytes"]})
        for e in frame["causes"]["events"]:
            repeated[(e["node"], e["kind"])] += 1
        if frame["present"] is not None and frame["present"] > budget:
            slow.append({"serial": frame["serial"], "us": frame["present"],
                         "capture": frame["causes"]["capture"]})
    for name in ("pixelBytes", "scratchBytes", "textEntries", "glyphEntries", "imageBytes",
                 "gpuBytes", "atlasBytes"):
        values = [frame[name] for frame in frames if frame[name] is not None]
        if values:
            growth[name] = dict(start=values[0], end=values[-1], peak=max(values),
                                delta=values[-1]-values[0],
                                sustainedGrowth=len(values) >= 8 and len(values)==len(frames)
                                and all(a <= b for a, b in zip(values, values[1:]))
                                and len(set(values)) >= 4)
    if frames:
        mounts = [b-a for a, b in zip(frames[0]["lifecycle"], frames[-1]["lifecycle"])]
    lookups = cache["hits"] + cache["misses"]
    return dict(samples=len(costs), budgetUs=budget, presentUs=quantiles, slow=slow,
                slowest=max(slow, key=lambda s: s["us"], default=None),
                repeated=[dict(node=k[0], kind=k[1], count=n)
                          for k, n in repeated.most_common(20) if n > 1],
                incomplete=any(f["causes"]["incomplete"] for f in frames),
                work=work, cache=cache, hitRatio=cache["hits"]/lookups if lookups else None,
                growth=growth, mountDisposeDelta=mounts)


def flame(canvas, frame):
    """Aggregated inclusive stage costs, not sampled call stacks."""
    canvas.delete("all")
    if not frame or not frame["present"]:
        canvas.create_text(12, 24, anchor="w", text="Waiting for a presentation", fill="white")
        return
    width = max(1, canvas.winfo_width()-16)

    def bar(key, elapsed, left, row, color):
        w = width*elapsed/frame["present"]
        top = 8+row*32
        canvas.create_rectangle(left, top, left+w, top+30, fill=color, outline="#10243b")
        if w > 52:
            canvas.create_text(left+5, top+15, anchor="w", fill="#10243b",
                               text=f"{key} {elapsed} µs" if w > 126 else key)
        return left+w

    bar("Present", frame["present"], 8, 0, "#9ec6ff")
    left = 8
    for key, color, children in [("layout", "#51ddcf", ("textLayout", "collect")),
                                 ("paint", "#ffbb62", ("textPaint",)), ("swap", "#bbacff", ())]:
        start = left
        left = bar(key, frame[key], left, 1, color)
        for child in children:
            start = bar(child, frame["phases"][child], start, 2, "#d3e7ec")


def query(data, where):
    supported = {"id", "kind", "role", "visible", "disabled", "pointer", "parent",
                 "component", "file", "line", "issue", "focused", "drawn"}
    if not isinstance(where, dict) or where.keys()-supported:
        raise ValueError("unsupported filter")
    drawings = {r["id"]: r for r in data["draw"]}
    flags = {}
    for issue in data["diagnostics"]:
        flags.setdefault(issue["node"], []).append(issue["code"])
    matches = []
    for row in data["nodes"]:
        k = row["id"]
        item = dict(row, **row.get("source", {}), focused=k == data["focus"],
                    drawn=k in drawings, draw=drawings.get(k), issues=flags.get(k, []))
        if all(v in item["issues"] if field == "issue" else item.get(field) == v
               for field, v in where.items()):
            matches.append(item)
    return matches


def retry(client, op):
    end = time.monotonic()+5
    while True:
        try:
            return client.ask(op)
        except RuntimeError as exc:
            if str(exc) != "pending" or time.monotonic() >= end:
                raise
            time.sleep(.025)


def capture(client, node=None):
    from PIL import Image
    client.ask("capture", **({"node": node} if node else {}))
    info = retry(client, "pixels")
    x, y, r, b = info["rect"]
    rgb = bytes.fromhex(info.pop("rgb"))
    return Image.frombytes("RGB", (r-x, b-y), rgb), info


def compare(image, reference):
    from PIL import ImageChops
    if image.size != reference.size:
        return dict(exact=False, expectedSize=reference.size, actualSize=image.size)
    diff = ImageChops.difference(image.convert("RGB"), reference.convert("RGB"))
    peak = [hi for _, hi in diff.getextrema()]
    r, g, b = diff.split()
    zero = ImageChops.lighter(r, ImageChops.lighter(g, b)).histogram()[0]
    return dict(exact=not any(peak), peak=peak, bbox=diff.getbbox(),
                different=image.width*image.height-zero)
