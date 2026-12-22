"""Check the offline inspector example with a local Chrome and Playwright."""
import json
from pathlib import Path
import sys

from playwright.sync_api import sync_playwright

root = Path("target/inspector").resolve()
frames = json.loads((root / "frames.json").read_text(encoding="utf8"))
assert len(frames) == 3
with sync_playwright() as pw:
    browser = pw.chromium.launch(executable_path=sys.argv[1])
    page = browser.new_page(viewport={"width": 1440, "height": 850})
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.goto((root / "index.html").as_uri())
    assert page.locator("#tree button").count() == len(frames[0]["nodes"])
    page.select_option("#frame", index=1)
    bounds = page.locator("#map").bounding_box()
    draw = next(d for d in frames[1]["draw"] if d["id"] == frames[1]["capture"])
    x, y, right, bottom = draw["clip"]
    page.mouse.click(bounds["x"] + (x + right) * bounds["width"] / 1600,
                     bounds["y"] + (y + bottom) * bounds["height"] / 1000)
    assert json.loads(page.inner_text("#info"))["id"] == draw["id"]
    page.check("#damage")
    page.get_by_role("button", name="Frame", exact=True).click()
    assert json.loads(page.inner_text("#info"))["regions"] == frames[1]["regions"]
    page.select_option("#frame", index=2)
    page.get_by_role("button", name="Events", exact=True).click()
    details = json.loads(page.inner_text("#info"))
    assert details["capture"] is None and any(e["kind"] == "activate" for e in details["events"])
    page.get_by_role("button", name="Paint", exact=True).click()
    assert json.loads(page.inner_text("#info")) == frames[2]["draw"]
    page.set_input_files("#file", {"name":"bad.json","mimeType":"application/json","buffer":b"{}"})
    page.wait_for_selector("#error:not(:empty)")
    page.set_input_files("#file", root / "frames.json")
    page.wait_for_function("document.querySelector('#error').textContent === ''")
    page.get_by_role("button", name="Node", exact=True).click()
    page.select_option("#frame", index=1)
    page.locator("#tree button").first.click()
    assert json.loads(page.inner_text("#info"))["parent"] is None
    page.screenshot(path=root / "viewer.png")
    assert not errors, errors
    print(browser.version, "Inspector OK")
    browser.close()
