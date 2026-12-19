# WebAssembly and browser input

[Documentation](README.md) · [简体中文](web-settings.zh-CN.md)

Build both WebAssembly modules and serve the generated directory over HTTP.

```sh
rustup target add wasm32-unknown-unknown
python tools/settings/build.py
python -m http.server 8000 --bind 127.0.0.1 --directory target/settings
```

With a custom CARGO_TARGET_DIR, serve its settings subdirectory.
Open [software](http://127.0.0.1:8000/) or [WebGL2](http://127.0.0.1:8000/?gpu).
The status line reports the selected backend and the renderer when available.
WebGL2 can run on software. Browser choice of ANGLE and GPU is outside the application.
The optional webgl2 feature reuses GLES batches, atlas updates and retained drawing.
The browser host imports are implemented in tools/settings/webgl.js. Presentation
does not read pixels back or stream a full software canvas each frame. Context
creation failure, unsupported drawing or context loss switches to Canvas software.
Desktop GLES uses its existing native driver.

Select General and edit Workspace name or Notes. For Chinese glyphs enter
the font family (for example Noto Sans CJK SC), select the corresponding local
font file and restart with the font before editing. Restart resets the scene.
Both modes use the same Rust editor. A transparent textarea receives composition
and clipboard events. Its viewport position follows the painted caret including
wrapping and scrolling. The host converts UTF-16 composition positions to UTF-8
and passes monotonic browser time to the scene. The history view virtualizes
100,000 rows.

Install Playwright and Pillow and run
`python tools/settings/test.py /path/to/chrome` with optional trailing family
and font file arguments. The test captures frames, reports full-image differences,
checks text and SVG regions, scrolls to the end, tests selection and editing,
and exercises fallback. Clipboard events and IME composition are simulated.
Verify OS candidate placement separately by moving the caret in both fields,
starting composition, wrapping a line and scrolling at different browser zoom
levels. Confirm the popup tracks the insertion point without covering the line.

[Platform backends and runtime checks](platforms.md) · [Text editing and IME](editor.md)
