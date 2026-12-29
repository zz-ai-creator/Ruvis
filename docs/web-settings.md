# WebAssembly and browser input

[Documentation](README.md) · [简体中文](web-settings.zh-CN.md)

Build the Skia CPU WebAssembly module and serve its directory over HTTP.

Activate the Emscripten SDK and put `emcc` on PATH. The tested toolchain uses Rust 1.100.1 and Emscripten 7.0.5. The build script creates a linker adapter under the target directory to match the Skia archive’s longjmp ABI. Serve matching `.mjs` and `.wasm` files together.

```sh
rustup target add wasm32-unknown-emscripten
python tools/settings/build.py
python -m http.server 8000 --bind 127.0.0.1 --directory target/settings
```

With a custom CARGO_TARGET_DIR, serve its settings subdirectory.
Open the [browser demo](http://127.0.0.1:8000/). Rust draws with Skia CPU. The host displays those pixels on Canvas 2D. Desktop Vulkan support does not apply to the browser.

Select General and edit Workspace name or Notes. For Chinese glyphs enter
the font family (for example Noto Sans CJK SC), select the corresponding local
font file and restart with the font before editing. Restart resets the scene.
A transparent textarea receives composition
and clipboard events. Its viewport position follows the painted caret including
wrapping and scrolling. The host converts UTF-16 composition positions to UTF-8
and passes monotonic browser time to the scene. The history view virtualizes
100,000 rows.

Install Playwright and Pillow and run
`python tools/settings/test.py /path/to/chrome` with optional trailing family
and font file arguments. The test captures browser frames and exercises
scrolling, selection and editing.
Clipboard events and IME composition are simulated.
Verify OS candidate placement separately by moving the caret in both fields,
starting composition, wrapping a line and scrolling at different browser zoom
levels. Confirm the popup tracks the insertion point without covering the line.

[Platform backends and runtime checks](platforms.md) · [Text editing and IME](editor.md)
