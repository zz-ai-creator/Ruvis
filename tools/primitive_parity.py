"""Run on Windows with installed Chrome, Pillow and Playwright. Require exact RGB."""
import argparse
import json
import subprocess
from pathlib import Path

from PIL import Image, ImageChops
from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parents[1]

HTML = """
<!doctype html><style>
body{margin:0;color:#242424;background:white}
body>*{position:absolute;box-sizing:border-box;left:16px;font:400 14px/20px "Segoe UI";
margin:0;border:0;padding:0;appearance:none;border-radius:4px}
span{top:12px;width:200px}
button{top:44px;width:120px;height:32px;font-weight:600;color:white;background:#0f6cbd;
display:flex;align-items:center;justify-content:center}
input{top:92px;width:240px;height:32px;color:inherit;background:white;
border:1px solid #616161;padding:0 10px}
input::placeholder{color:#707070;opacity:1}
</style><span>Sample text</span><button onclick="this.dataset.used='yes'">Apply</button>
<input aria-label="Name" placeholder="Name">
"""


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--process-scale", action="store_true")
    process = parser.parse_args().process_scale
    mode = "process" if process else "emulated"
    out = ROOT / "target/parity" / mode
    out.mkdir(parents=True, exist_ok=True)
    subprocess.run(["cargo", "run", "--locked", "-p", "ruvis", "--features", "ui",
                    "--example", "primitive_parity", "--", str(out)], cwd=ROOT, check=True)
    report = []
    with sync_playwright() as pw:
        for scale in [1, 1.25, 2]:
            args = [f"--force-device-scale-factor={scale}"] if process else []
            browser = pw.chromium.launch(channel="chrome", args=args)
            page = browser.new_page(viewport={"width": 320, "height": 160},
                                    device_scale_factor=scale)
            page.set_content(HTML)
            border = page.locator("input").evaluate("e=>getComputedStyle(e).borderLeftWidth")
            assert page.evaluate("devicePixelRatio") == scale
            page.evaluate("document.fonts.ready")
            for state in ["rest", "filled"]:
                if state == "filled":
                    page.keyboard.press("Tab")
                    page.keyboard.press("Enter")
                    assert page.locator("button").get_attribute("data-used") == "yes"
                    page.keyboard.press("Tab")
                    page.keyboard.type("Alice")
                    assert page.locator("input").input_value() == "Alice"
                    page.locator("input").blur()
                name = f"{scale}-{state}.png"
                page.screenshot(path=out / ("chrome-" + name))
                a, b = [Image.open(out / (prefix + name)).convert("RGB")
                        for prefix in ("chrome-", "native-")]
                assert a.size == b.size
                diff = ImageChops.difference(a, b)
                for region, top, bottom in [("text", 0, 40), ("button", 40, 84),
                                             ("input", 84, 160)]:
                    crop = diff.crop((0, int(top*scale), a.width, int(bottom*scale)))
                    colors = crop.getcolors(crop.width * crop.height)
                    changed = sum(n for n, color in colors if color != (0, 0, 0))
                    peak = max(v for _, v in crop.getextrema())
                    report.append(dict(mode=mode, border=border, chrome=browser.version, scale=scale, state=state,
                                       region=region, changed=changed, peak=peak,
                                       bbox=crop.getbbox()))
                    print(scale, state, region, changed, peak, crop.getbbox())
            page.close()
            browser.close()
    (out / "report.json").write_text(json.dumps(report, indent=2), encoding="utf8")
    return int(any(row["changed"] for row in report))


if __name__ == "__main__":
    raise SystemExit(main())
