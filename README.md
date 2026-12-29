<p align="center"><img src="assets/branding/icon.svg" width="80" height="80" alt="Ruvis"></p>

# Ruvis

**A cross-platform UI and 2D graphics engine for Rust.**

<sub>Implemented by OpenAI Codex.</sub>

> [!TIP]
> **Building a native application? Start with [Ruvue](https://github.com/zz-ai-creator/Ruvue).**
>
> Write app logic in **Rust or JavaScript** and design your UI with Vue-inspired templates and CSS. Ruvue compiles supported **HTML tags and CSS** into native UI elements and styles that Ruvis renders in Rust, without a desktop WebView.
>
> Our goal is for the same HTML tags and CSS to produce **the same look in Ruvue as in Chrome**, from text wrapping and spacing to borders and shadows.
>
> **UI hot reload** lets you edit templates and styles in a running Rust app. Save to see changes without recompiling Rust or losing your Rust application state.
>
> [Explore Ruvue →](https://github.com/zz-ai-creator/Ruvue)

Build native apps, interactive graphics and editors, or use Ruvis as the rendering and input layer of a UI framework. Combine a retained UI tree, indexed vector objects and immediate drawing in one application.

**Our long-term goal is [visual parity with Chrome](docs/architecture.md#visual-parity-with-chrome).** We aim to match Chrome’s layout, text and 2D graphics pixel for pixel under equivalent rendering conditions.

[简体中文](README.zh-CN.md) · [Quick start](#run-settings) · [Guides](docs/README.md) · [Examples](crates/ruvis/examples) · [crates.io](https://crates.io/crates/ruvis) · [Published API](https://docs.rs/ruvis/latest/ruvis/)

## Showcase

| [Native UI](crates/ruvis/examples/settings.rs) | [Virtual grid](crates/ruvis/examples/gallery.rs#L35) |
| :--- | :--- |
| ![Settings with an SVG landscape, accent colors and switches](assets/showcase/settings.png) | ![Frozen headers and a selection around row 724313](assets/showcase/grid.png) |
| Edit text, change the accent or scroll through 100,000 events. | Explore a million rows × 100 columns with frozen headers and range selection. |
| **[Canvas2D](crates/ruvis/examples/gallery.rs#L115)** | **[Retained drawing](crates/ruvis/examples/gallery.rs#L178)** |
| ![Overlapping cyan and magenta gradient waveforms](assets/showcase/canvas.png) | ![Three isometric layers assembled from transformed vector groups](assets/showcase/drawing.png) |
| Stroke 84 paths with gradients and variable opacity. | Compose a tiled illustration from independently positioned groups. |
| **[Rich text](crates/ruvis/examples/gallery.rs#L260)** | **[Geometry and ink](crates/ruvis/examples/gallery.rs#L330)** |
| ![Formatted document with an inline waveform and highlighted word](assets/showcase/document.png) | ![Boolean shapes crossed by two variable-width pen strokes](assets/showcase/pen.png) |
| Shape styled paragraphs and position an inline object among glyphs. | Combine paths and vary stroke width with pressure and tilt samples. |

All six images are 880 × 566 software renders. [Reproduce the gallery](docs/showcase.md) with `python tools/showcase.py`. For interactive examples, run [Settings](#run-settings), [Grid](crates/ruvis/examples/grid.rs) or [Drawing](crates/ruvis/examples/drawing.rs).

## Capabilities

| Area | What you can build |
| --- | --- |
| [Layout](docs/layout.md) and [styling](docs/style-api.md) | Flexbox, grid, block and float layouts, constraints, rounded borders, gradients, shadows and clipping |
| [Motion](docs/motion.md) and [compositing](docs/application.md) | Keyframes, springs, transitions, alpha masks, blur, color matrices and blending. Scene layer filters require software rendering. |
| [Lists](docs/lists.md) and [grids](docs/grid.md) | Inertial scrolling, snapping, nested scrolling, recycled cells, variable tracks and frozen rows |
| [Text](docs/text.md) and [editing](docs/editor.md) · [Text engine and document editing](docs/text-engine.md) | Unicode shaping, fallback fonts, selection, undo, redo, single-line and multiline editing, IME composition |
| [Authoring](docs/authoring.md) · optional | Styled paragraphs, bidirectional navigation, font axes, visible-paragraph layout, path operations, pen strokes and image pyramids |
| [Images](docs/images.md) and [output](docs/authoring.md) | PNG, JPEG, SVG and WebP. Optional GIF, APNG, animated WebP and still AVIF. ICC conversion, vector SVG paths, raster page export and a print callback. |
| [Input](docs/devices.md) and [accessibility](docs/accessibility.md) | Keyboard, mouse, touch, pen, gestures, drag and drop, clipboard, focus, semantic roles and AccessKit |
| [Windows](docs/desktop.md) and [surfaces](docs/surfaces.md) | Multiple windows, dialogs, overlays, DPI changes and bitmap frames. Windows also supports child windows and [shared D3D11 textures](docs/textures.md). |

## Three ways to draw

| Model | State Ruvis keeps | Typical use |
| --- | --- | --- |
| [Scene](docs/architecture.md) | UI nodes, layout, events and damage | Forms, panels and application windows |
| [Drawing](docs/drawing.md) | Object IDs, spatial index, camera and tile cache | Diagrams, selection tools and zoomable editors |
| [Canvas2D](docs/canvas.md) | Current drawing state, paths and backing pixels | Charts, custom controls and freehand drawing |

A scene can host a Drawing viewport and a Canvas2D surface. They share [drawing primitives](docs/path-submission.md). Depending on the operation, the renderer submits geometry directly, composites a rasterized layer or uses software. [GPU diagnostics](docs/gpu-pipeline.md) explain how to tell them apart.

## Platform support

| Target | Software | Optional GPU backend |
| --- | --- | --- |
| Windows | Desktop | ANGLE D3D11 |
| Linux | Desktop | Experimental ANGLE Vulkan on X11 |
| macOS | Desktop | Experimental ANGLE Metal |
| Browser | WebAssembly + Canvas 2D | WebGL2 through the browser |

Desktop ANGLE libraries ship separately. The browser chooses its WebGL2 implementation. See [platform checks](docs/platforms.md), [deployment](docs/gles.md) and [limitations](docs/limitations.md).

## Performance

Windows x64, Core i7-11800H, release build, software rendering. These are the medians of five runs for each percentile. Offscreen times include updates and rendering, excluding window presentation.

| Workload | P50 | P95 |
| --- | ---: | ---: |
| Scroll a 100,000-event list · 880 × 566 | 0.32 ms | 0.36 ms |
| Scroll a million-row grid · 1080p | 3.22 ms | 5.37 ms |
| Reduce and plot 100,000 samples · 1080p | 6.73 ms | 9.05 ms |
| Update one object among 10,000 with periodic camera changes · 1080p | 0.08 ms | 10.66 ms |
| Update 16 of 512 shadowed panels · 1080p | 1.03 ms | 1.64 ms |
| Composite a 4K bitmap canvas after a small edit | 14.44 ms | 18.65 ms |

The desktop Settings example reached its first presentation in **71.68 ms** from entry into `main` and used a **26.8 MiB** idle working set. [Methods, raw timings and reproduction](docs/showcase.md#measurements)

## Run Settings

Use a recent stable Rust toolchain (1.96 or later for the examples) and installed system fonts. Linux desktop builds also require a window system and Fontconfig.

```sh
git clone https://github.com/zz-ai-creator/Ruvis.git
cd Ruvis
cargo run --locked -p ruvis --features desktop --example settings
```

Try **General** for text editing or **Notifications** for scrolling. Changes stay in memory. For a smaller starting point, see [your first scene and desktop counter](docs/start.md) or [run Settings in a browser](docs/web-settings.md).

## Choose a feature

This table describes the repository. The [published crate](https://crates.io/crates/ruvis) may expose fewer features.

| Cargo feature | Enables |
| --- | --- |
| Default (none) | Allocation-free `no_std` geometry and damage tracking with no dependencies |
| `ui-core` / `window` | Offscreen UI with text and RGBA buffers / native software windows |
| `text-input` / `large-editor` | [Text fields and large documents](docs/editor-runtime.md). `ui` and `desktop` include fields. Viewport layout requires an explicit opt-in. |
| `inspector` / `inspector-live` | Optional [offline reports](docs/inspector.md) / [live diagnostics and automation](docs/inspector-depth.md) · [Native Inspector and framework providers](docs/inspector-native.md). The listener and screenshots require separate opt-ins. |
| `svg` / `png` / `jpeg` / `webp` | Select individual image formats |
| `clipboard` / `clipboard-files` / `clipboard-image` | Native text / file lists / images |
| `accessibility` | Native AccessKit bridge |
| `ui` | Scene, Taffy, Parley, Drawing, Canvas2D and offscreen software rendering |
| `desktop` | Native windows, input, clipboard and accessibility |
| `skia-renderer` | Experimental [Skia scene backend](docs/skia-runtime.md) on Windows. Retained CPU rendering and explicit external surfaces. Enable it per scene with `set_skia_renderer(true)`. [Current validation](docs/skia-validation.zh-CN.md) |
| `gles` / `webgl2` | Optional desktop ANGLE / browser WebGL2 rendering |
| `authoring` / `media` | Document, graphics and export tools / animated formats and AVIF |
| `texture` / `texture-d3d11` | Shared frame protocol / Windows D3D11 import |

## Documentation and license

[Guides](docs/README.md) · [Framework integration](docs/integration.md) · [Profiling](docs/profiling.md) · [Contributing](CONTRIBUTING.md) · [MITNC-1.0 license](LICENSE)
