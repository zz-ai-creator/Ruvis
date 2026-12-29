Ruvis is a retained-mode UI engine for Rust. Keep a scene between frames,
dispatch input to it and apply changes to individual nodes.

[Guides](https://github.com/zz-ai-creator/Ruvis/tree/main/docs) ·
[Examples](https://github.com/zz-ai-creator/Ruvis/tree/main/crates/ruvis/examples)

## Choose a feature

| Feature | Entry point | Use |
| --- | --- | --- |
| Default | [`Rect`], [`Damage`] | Dependency-free `no_std` pixel geometry and dirty regions |
| `ui-core` | `ui::Scene` | Layout, text, software drawing, raw RGBA images and semantic state |
| `window` | `desktop` | Native software windows including `ui-core` |
| `svg`, `png`, `jpeg`, `webp` | `ui::Image` | Independent format selection |
| `clipboard`, `clipboard-files`, `clipboard-image` | `desktop::SystemClipboard` | Text and optional file lists or images |
| `accessibility` | `desktop` | Native AccessKit bridge |
| `ui` | `ui::Scene` | Layout, text editing, input, accessibility and software rasterization with `std` |
| `authoring` | `ui` | Document, graphics and export tools |
| `animation` | `ui::media::Animation` | GIF and animated WebP via Skia. Includes `webp` and `ui-core`. |
| `apng`, `avif` | `ui::media::Animation` | Add APNG or still AVIF. Each includes `animation`. |
| `media` | `ui::media::Animation` | Complete preset with `ui`, `apng` and `avif` |
| `desktop` | `desktop` | Native windows, event dispatch and presentation |
| `skia-gpu` | `ui::SkiaGpuRenderer` and `desktop` | Optional Skia Ganesh rendering on Vulkan 1.1 |
| `texture` | `texture` | Standalone slot ownership protocol with a caller-provided `SyncBackend`. No texture import. |

Desktop windows use software by default. With `skia-gpu` enabled, call
`scene.prefer_skia_gpu(true)` before opening the window. Check the presented
frame’s `gpu_renderer` and `gpu_fallback`. For offscreen work, keep a
`SkiaGpuRenderer` on the creating thread. Its `render` method updates
`Scene::pixels()` only when readback is requested. See the
[Skia GPU guide](https://github.com/zz-ai-creator/Ruvis/blob/main/docs/skia-gpu.md).

The documentation on docs.rs shows Windows APIs by default. For browser builds,
enable `ui` with the Emscripten target. Only Skia CPU is supported in browsers.
See the [platform guide](https://github.com/zz-ai-creator/Ruvis/blob/main/docs/platforms.md)
for runtime requirements.

## Track a repaint

```rust
use ruvis::{Damage, Rect};

let mut dirty = Damage::new(100, 80);
dirty.invalidate(Rect::new(-5, 10, 40, 90).unwrap());
assert_eq!(dirty.take().unwrap().edges(), [0, 10, 40, 80]);
assert_eq!(dirty.take(), None);
```

## Render an interactive scene

Enable `ruvis = { version = "0.2.0", features = ["ui"] }`.
Render once to resolve hit targets. An activation returns the control handle.
The application decides what changes to apply before the next render.

```rust
# #[cfg(feature = "ui")]
# fn example() {
# #[cfg(windows)] include!(concat!(env!("CARGO_MANIFEST_DIR"),"/build_support/doctest.rs"));
use ruvis::ui::{taffy::prelude::*, Change, Ink, Input, Role, Scene, Visual};

let mut scene = Scene::new(160, 64, 1.0).unwrap();
let button = scene.append(
    scene.root(),
    Style {
        size: Size { width: length(120.), height: length(40.) },
        ..Default::default()
    },
    Visual::Panel(Ink::Accent, 6.),
).unwrap();
scene.control(button, "Save", Role::Button).unwrap();
scene.render().unwrap();

scene.dispatch(Input::Down(10, 12));
assert_eq!(scene.dispatch(Input::Up(10, 12)), Some(button));
scene.apply(vec![Change::Accent(0x6244ce)]).unwrap();
let frame = scene.render().unwrap();
assert!(frame.damage.is_some());
assert_eq!(scene.pixels()[20 * 160 + 60] & 0xffffff, 0x6244ce);
# }
# fn main() {
#     #[cfg(feature = "ui")]
#     example();
# }
```
