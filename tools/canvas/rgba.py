"""Five-way straight RGBA8 comparison, including transparent pixels."""
import base64
import json
import zlib
from functools import reduce

from PIL import Image, ImageChops

MODES = ("software", "gpu", "drawingSoftware", "drawingGpu")


def image(encoded, size):
    raw = zlib.decompress(base64.b64decode(encoded))
    assert len(raw) == size[0] * size[1] * 4
    return Image.frombytes("RGBA", size, raw)


def diff(a, b):
    delta = ImageChops.difference(a, b)
    channels = delta.split()
    union = reduce(ImageChops.lighter, channels)
    count = union.width * union.height - union.histogram()[0]
    return dict(different=count, peak=[c.getextrema()[1] for c in channels],
                alpha=union.width * union.height - channels[3].histogram()[0]), union


def compare(browser, site, port, random_only=False):
    from holdout import SEED, SECOND_SEED, SIZE, fixtures
    generated, digest = fixtures()
    second, second_digest = fixtures(SECOND_SEED)
    assert len({json.dumps(v) for batch in (generated, second)
                for cases in batch.values() for v in cases.values()}) == 600
    out = site / ("random-results" if random_only else "rgba-results")
    out.mkdir(exist_ok=True)
    report = dict(chrome=browser.version, frames={}, groups={})
    report.update(seed=SEED, fixtureSha256=digest)
    (out / "inputs.json").write_text(json.dumps(generated, indent=2))
    report.update(secondSeed=SECOND_SEED, secondFixtureSha256=second_digest)
    (out / "inputs-v2.json").write_text(json.dumps(second, indent=2))
    groups = [] if random_only else ["base", "1", "1.25", "1.5", "2"]
    batches = {"random": generated, "random-v2": second}
    groups.extend(f"{prefix}-{scale}" for prefix, batch in batches.items() for scale in batch)
    for group in groups:
        prefix, _, suite = group.rpartition("-")
        random_group = prefix in batches
        scale = 1 if group == "base" else float(suite)
        page = browser.new_page(device_scale_factor=scale)
        page.on("pageerror", lambda e: print(e, flush=True))
        if random_group:
            fixture = dict(size=SIZE, cases=batches[prefix][suite])
            page.add_init_script("window.holdout=" + json.dumps(fixture))
        page.goto(f"http://127.0.0.1:{port}/?extended&strikes&drawing&rgba={suite}")
        data = page.evaluate("window.results")
        assert data["scale"] == page.evaluate("devicePixelRatio") == scale
        page.close()
        size = (data["W"], data["H"])
        renderer = data["gpu"]["renderer"]
        assert renderer == report.setdefault("renderer", renderer) == data["drawingGpu"]["renderer"]
        assert "swiftshader" not in renderer.lower()
        if random_group:
            assert data["web"].keys() == batches[prefix][suite].keys()
            assert size == tuple(int(x*scale) for x in SIZE)
        else:
            assert len(data["web"]) == (197 if group == "base" else 16)
        assert all(data[k]["frames"].keys() == data["web"].keys() for k in MODES)
        rows = []
        for name, ref in data["web"].items():
            key = f"{group}-{name}"
            reference = image(ref, size)
            reference.save(out / f"{key}-chrome.png")
            frames = {}
            row = report["frames"][key] = {}
            rows.append(row)
            for mode in MODES:
                sample = data[mode]["frames"][name]
                actual = frames[mode] = image(sample.pop("pixels"), size)
                result, mask = diff(reference, actual)
                row[mode] = dict(sample, **result)
                actual.save(out / f"{key}-{mode}.png")
                mask.save(out / f"{key}-{mode}-diff.png")
            for a, b in (("software", "drawingSoftware"), ("gpu", "drawingGpu")):
                row[b]["vsCanvas"] = diff(frames[a], frames[b])[0]["different"]
        summary = dict(size=size, scale=scale, cases=len(rows))
        for mode in MODES:
            summary[mode] = dict(
                exact=sum(r[mode]["different"] == 0 for r in rows),
                different=sum(r[mode]["different"] for r in rows),
                alpha=sum(r[mode]["alpha"] for r in rows),
                peak=max(max(r[mode]["peak"]) for r in rows),
                vsCanvas=sum(r[mode].get("vsCanvas", 0) for r in rows),
            )
        report["groups"][group] = summary
        print(group, [(k, summary[k]["exact"], summary[k]["different"]) for k in MODES], flush=True)
        (out / "report.json").write_text(json.dumps(report, indent=2))
        if random_group:
            assert len(rows) == 75
            assert all(r["gpu"]["paths"] and r["drawingGpu"]["paths"]
                       and not r["drawingGpu"]["bitmapTiles"] for r in rows)
        elif group != "base":
            assert all(r["drawingGpu"]["tiles"] > 1 for r in rows)
            assert Image.open(out / f"{group}-transparent-chrome.png").getextrema() == ((0, 0),)*4
        else:
            assert all(r["drawingGpu"]["paths"] and not r["drawingGpu"]["bitmapTiles"] for r in rows)
    assert len(report["frames"]) == (600 if random_only else 861)
    report["totals"] = {}
    for mode in MODES:
        rows = [r[mode] for r in report["frames"].values()]
        report["totals"][mode] = dict(
            cases=len(rows), exact=sum(row["different"] == 0 for row in rows),
            different=sum(row["different"] for row in rows),
            peak=[max(row["peak"][i] for row in rows) for i in range(4)],
            alpha=sum(row["alpha"] for row in rows),
            gpuFrames=sum(bool(row["paths"]) for row in rows),
            vsCanvas=sum(row.get("vsCanvas", 0) for row in rows),
        )
    (out / "report.json").write_text(json.dumps(report, indent=2))
    print(report["chrome"], report["renderer"])
    return all(r[k]["different"] == 0 for r in report["frames"].values() for k in MODES)
