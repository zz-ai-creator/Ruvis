# Platform backends and runtime checks

[Documentation](README.md) · [简体中文](platforms.zh-CN.md)

The default crate provides geometry without a window system. Enable `desktop` for a software window. The optional `skia-gpu` feature includes desktop support. Request Skia Ganesh on Vulkan 1.1 with `scene.prefer_skia_gpu(true)`. Inspect `Stats::gpu_renderer` and `gpu_fallback` on the presented frame. See [Skia GPU deployment](skia-gpu.md).

Desktop requirements in the table apply only when requesting Vulkan. CPU windows need no Vulkan driver.

| Target | Runtime | Window requirements |
| --- | --- | --- |
| Windows | System `vulkan-1.dll` and a Vulkan driver | Win32 surface. Only Windows supports DXGI LUID selection. |
| Linux | `libvulkan.so.1` and a driver manifest | Xlib, XCB or Wayland surface extension matching the active display |
| macOS | `libvulkan.dylib` and a portability driver such as MoltenVK | Metal surface on an AppKit view on the main thread |
| Browser | Skia CPU through Emscripten | Canvas 2D for pixel display |

## Windows MSVC runtime

The final executable selects the C runtime (CRT). For an installer, keep Rust's default dynamic CRT and account for the runtime on the destination machine. A portable build can opt into the static CRT. UI compilation, rendering backend, release profile and size optimization remain independent choices.

Build from separate, clean application shells. For the portable build only, set `$env:RUSTFLAGS = '-C target-feature=+crt-static'` before building. If the application already sets Rust flags, integrate the option there. Use the same explicit target for both builds so host tools retain their own settings.

```powershell
cargo build --locked --target x86_64-pc-windows-msvc -p ruvis --features desktop --example settings
$exe = 'target/x86_64-pc-windows-msvc/debug/examples/settings.exe'
dumpbin /dependents $exe
& $exe --smoke
```

Inspect each binary before rebuilding. The smoke test presents a window, repaints a switch and verifies resizing. A static executable can still load system DLLs. Check the Vulkan loader and driver separately on a clean destination system.

## Native

Use separate build directories when checking feature isolation. Install a Vulkan 1.1 driver before the GPU probes. The loader check resolves entry points. Device creation and presentation run in the following two commands.

```sh
cargo check --locked -p ruvis --no-default-features
cargo run --locked -p ruvis --example platform_probe --features desktop
cargo run --locked -p ruvis --example platform_probe --features desktop -- --window
cargo build --locked -p ruvis --example platform_probe --features skia-gpu
python tools/platform/stage.py
cargo run --locked -p ruvis --example platform_probe --features skia-gpu
cargo run --locked -p ruvis --example platform_probe --features skia-gpu -- --window
```

The [probe](../crates/ruvis/examples/platform_probe.rs) draws three overlapping opaque rectangles and checks all 15,360 RGB pixels. Offscreen mode reads the retained canvas. Window mode requires a presentation callback and enables diagnostic readback. Capture the client area separately to include the desktop compositor.

Keep both GPU logs in execution order. Use `python tools/gpu_probe.py renderer.log` on their combined output to check matching renderers and both pixel checks. For an interactive grid run `cargo run --locked -p ruvis --features skia-gpu --example grid -- --skia-gpu`. On Windows run `cargo run --locked -p ruvis --features skia-gpu --example skia_gpu -- --verify` for the [interactive renderer check](../crates/ruvis/examples/skia_gpu.rs).

## Interpret the renderer log

The native window requires presentation on the selected graphics queue, swapchain support and a compatible RGBA8 or BGRA8 UNORM format. An offscreen pass alone leaves these requirements untested. Verify the driver manifest and loader discovery first. Distribute required notices and sign nested libraries on macOS.

The [platform workflow](../.github/workflows/platforms.yml) builds and links the GPU probes on hosted Windows and Linux. It runs software desktop probes on all three systems, Vulkan through MoltenVK on macOS, a separate Linux CPU Vulkan diagnostic and two browser suites. The regular release gate requires both API documentation and Release platforms on the same commit.

Only the CPU diagnostic sets `RUVIS_ALLOW_SOFTWARE_VULKAN=1`. Select the Lavapipe manifest with `VK_DRIVER_FILES` and verify its paired logs with `python tools/gpu_probe.py renderer.log --device lavapipe`. The override permits CPU devices alongside other available adapters. Keep software results and virtualized adapters separate from physical hardware.

For hardware acceptance, dispatch [Hardware rendering](../.github/workflows/hardware.yml) on a trusted revision for a dedicated self-hosted runner labelled `ruvis-gpu` and Windows, Linux or macOS. Use an interactive desktop with Python, Bash and the platform Vulkan runtime. Linux also needs `vulkaninfo`. Keep both renderer logs, adapter and driver details. Historical ANGLE records cover the previous backend.

## Browser

```sh
cargo build --locked -p ruvis --example platform_probe --target wasm32-unknown-unknown
python tools/platform/browser.py /path/to/chrome target/wasm32-unknown-unknown/debug/examples/platform_probe.wasm
```

The dependency-free fixture checks three Canvas 2D fills and 15,360 opaque RGBA pixels. It covers geometry, fills and readback only.

For retained UI use [Browser Settings](web-settings.md) with `wasm32-unknown-emscripten`. The browser host displays Skia CPU pixels. Check text, input and scrolling separately from the geometry probe.

[WebAssembly and browser input](web-settings.md) · [Skia GPU deployment](skia-gpu.md) · [Unsupported and unverified capabilities](limitations.md)
