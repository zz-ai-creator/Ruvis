import os, sys, threading, io
from PIL import Image, ImageChops
from pathlib import Path
from http.server import ThreadingHTTPServer, SimpleHTTPRequestHandler
from playwright.sync_api import sync_playwright

site = Path(os.environ.get("CARGO_TARGET_DIR", "target")).resolve() / "settings"


class Handler(SimpleHTTPRequestHandler):
    def __init__(self, *a, **kw):
        super().__init__(*a, directory=str(site), **kw)

    def log_message(self, *a):
        pass


server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
threading.Thread(target=server.serve_forever, daemon=True).start()
with sync_playwright() as pw:
    browser = pw.chromium.launch(
        executable_path=sys.argv[1], headless=True, args=["--enable-unsafe-swiftshader"]
    )
    errors = []
    images = []
    for mode in ["", "&gpu"]:
        page = browser.new_page(viewport={"width": 940, "height": 720})
        page.on("pageerror", lambda e: errors.append(e.stack))
        page.goto(f"http://127.0.0.1:{server.server_port}/?test" + mode)

        page.wait_for_function("!!window.probe", timeout=15000)

        print(page.locator("output").inner_text(), flush=True)

        def q(k):
            return page.evaluate("k=>probe.api.query(k)", k)

        def read(k=5):
            return page.evaluate("k=>probe.read(k)", k)

        def point(x, y):
            b = page.locator("canvas").bounding_box()
            return b["x"] + x * b["width"] / 880, b["y"] + y * b["height"] / 566

        def click(i):
            n = 10 + 4 * i
            page.mouse.click(*point(q(n) + 10, q(n + 1) + 16))

        assert bool(page.evaluate("probe.stats")) == bool(mode)
        page.add_style_tag(content="main{width:880px;margin:0}")
        images.append(
            Image.open(io.BytesIO(page.locator("canvas").screenshot())).convert("RGB")
        )
        images[-1].save(site / ("gpu.png" if mode else "software.png"))
        if mode:
            a, b = images
            diff = ImageChops.difference(a, b)
            print(
                "pixel delta",
                sum(n for n, rgb in diff.getcolors(1000000) if rgb != (0, 0, 0)),
                diff.getextrema(),
                flush=True,
            )
            for area in [(30, 165, 55, 190), (63, 165, 186, 190)]:
                assert len(b.crop(area).getcolors(10000)) > 10
                assert diff.crop(area).getbbox() is None
        if len(sys.argv) == 4:
            page.fill("#family", sys.argv[2])
            page.set_input_files("#font", sys.argv[3])
            page.click("#reload")
            page.wait_for_function(
                "document.querySelector('#reload').dataset.ready==='true'"
            )
        click(0)

        click(4)
        assert q(0) == 1 and read() == "Studio"
        page.keyboard.press("Control+a")
        page.keyboard.type("Hello")
        assert read() == "Hello"
        press = page.keyboard.press
        press("Home")
        x = q(1)
        press("Shift+ArrowRight")
        assert read(4) == "H" and q(1) > x
        rect = page.locator("textarea").bounding_box()
        expected = point(q(1), q(2))
        assert abs(rect["x"] - expected[0]) < 1 and abs(rect["y"] - expected[1]) < 1

        def clipboard(kind, value=""):
            return page.evaluate(
                """([kind,value])=>{
                const dt=new DataTransfer();
                if(value)dt.setData("text/plain",value);
                document.querySelector("textarea").dispatchEvent(new ClipboardEvent(kind,{clipboardData:dt,cancelable:true}));
                return dt.getData("text/plain");
            }""",
                [kind, value],
            )

        assert clipboard("copy") == "H"
        assert clipboard("cut") == "H" and read() == "ello"
        clipboard("paste", "H")
        assert read() == "Hello"
        press("Delete")
        assert read() == "Hllo"
        press("Control+z")
        assert read() == "Hello"
        press("Control+y")
        assert read() == "Hllo"
        press("End")

        def ime(kind, text):
            page.evaluate(
                """([kind,data])=>document.querySelector("textarea").dispatchEvent(
                new CompositionEvent("composition"+kind,{data}))""",
                [kind, text],
            )

        ime("start", "")
        ime("update", "中")
        print(
            "preedit",
            q(7),
            read(),
            q(0),
            page.evaluate("document.activeElement.tagName"),
        )
        assert q(7) == 1 and read() == "Hllo"
        ime("end", "")
        assert not q(7) and read() == "Hllo"
        ime("start", "")
        ime("update", "你好")
        ime("end", "你好")
        assert read() == "Hllo你好"
        press("Backspace")
        assert read() == "Hllo你"
        press("Control+a")
        press("Backspace")
        session = page.context.new_cdp_session(page)

        def anchor():
            page.evaluate(
                "()=>new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(()=>resolve(1))))"
            )
            rect = page.locator("textarea").bounding_box()
            x, y = point(q(1), q(2))
            bottom = point(q(1), q(2) + q(3))[1]
            assert (
                abs(rect["x"] - x) < 0.1
                and abs(rect["y"] - y) < 0.1
                and abs(rect["y"] + rect["height"] - bottom) < 0.1
            ), (rect, x, y, bottom)
            assert page.evaluate(
                "document.activeElement.scrollTop===0 && document.activeElement.wrap==='off'"
            )

        style = page.add_style_tag(
            content="main{margin:98px 0 0 55px;width:673px}body{height:1800px}"
        )
        page.evaluate("scrollTo(0,61)")
        anchor()
        start_x = q(1)
        session.send(
            "Input.imeSetComposition",
            {"text": "zhong", "selectionStart": 5, "selectionEnd": 5},
        )
        assert q(7) == 1 and read() == ""
        anchor()
        assert q(1) > start_x
        session.send("Input.insertText", {"text": "中"})
        assert read() == "中" and q(7) == 0, read()
        press("Control+a")
        page.keyboard.type("Selection")
        page.mouse.move(*point(q(26) + 11, q(27) + 20))
        page.mouse.down()
        page.mouse.move(*point(q(26) + 170, q(27) + 20), steps=5)
        page.mouse.up()
        print("drag", read(4))
        assert read(4) == "Selection"
        page.keyboard.press("Tab")
        assert q(0) == 2
        page.keyboard.type("Row")
        top = q(2)
        press("Enter")
        page.keyboard.type("Two")
        assert read() == "Row\nTwo" and q(2) > top
        page.keyboard.insert_text(" word" * 25)
        anchor()
        session.send(
            "Input.imeSetComposition",
            {"text": "pinyin", "selectionStart": 6, "selectionEnd": 6},
        )
        anchor()
        page.evaluate("scrollTo(0,84)")
        anchor()
        session.send("Input.insertText", {"text": "好"})
        assert read().endswith("好")
        style.evaluate("el=>el.remove()")
        page.evaluate("scrollTo(0,0)")
        press("Shift+Tab")
        assert q(0) == 1
        click(2)
        page.mouse.move(*point(430, 400))
        page.mouse.wheel(0, 320)
        page.wait_for_timeout(200)
        assert q(6) == 320
        page.evaluate("probe.send(4,430,400,4000000)")
        print("last", q(6), page.evaluate("probe.stats"))
        assert q(6) > 3100000
        if mode:
            assert page.evaluate(
                "probe.stats.calls>0 && probe.stats.instances>probe.stats.calls && probe.stats.uploads>0"
            )
            page.add_style_tag(content="main{width:920px}")
            page.evaluate("probe.resize()")
            assert page.evaluate(
                "!!probe.stats && document.querySelector('canvas').width===920"
            )
            page.add_style_tag(content="main{width:880px}")
            page.evaluate("probe.resize()")
            page.evaluate(
                "document.querySelector('canvas').getContext('webgl2').getExtension('WEBGL_lose_context').loseContext()"
            )
            page.wait_for_function("!probe.stats", timeout=5000)
            assert q(6) > 3100000
            click(0)
            click(4)
            assert read() == "Selection"
        page.add_style_tag(content="main{width:920px}")
        page.evaluate("probe.resize()")
        assert page.evaluate("document.querySelector('canvas').width") == 920
        assert not errors, errors
        page.close()
    page = browser.new_page()
    page.add_init_script(
        """const get=HTMLCanvasElement.prototype.getContext;
        HTMLCanvasElement.prototype.getContext=function(kind,...args){return kind==='webgl2'?null:get.call(this,kind,...args)}"""
    )
    page.goto(f"http://127.0.0.1:{server.server_port}/?test&gpu")
    page.wait_for_function("!!window.probe", timeout=10000)
    assert "WebGL2 unavailable" in page.locator("output").inner_text()
    print("fallback passed")
    browser.close()
