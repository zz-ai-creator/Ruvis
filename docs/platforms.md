# Platform backends and runtime checks

[Documentation](README.md) · [简体中文](platforms.zh-CN.md)

The default crate provides geometry without a window system. Enable `desktop` for a software window. The optional `gles` feature includes desktop support and loads ANGLE at runtime. A normal desktop application opts in with `Scene::prefer_angle(true)`. Check the actual renderer in the presented frame. The probe fails on fallback.

## Windows MSVC runtime

The final executable selects the C runtime (CRT). For an installer, keep Rust's default dynamic CRT and account for the runtime on the destination machine. A portable build can opt into the static CRT. UI compilation, rendering backend, release profile and size optimization remain independent choices.

Build from separate, clean application shells. For the portable build only, set `$env:RUSTFLAGS = '-C target-feature=+crt-static'` before building. If the application already sets Rust flags, integrate the option there. Use the same explicit target for both builds so host tools retain their own settings.

```powershell
cargo build --locked --target x86_64-pc-windows-msvc -p ruvis --features desktop --example settings
$exe = 'target/x86_64-pc-windows-msvc/debug/examples/settings.exe'
dumpbin /dependents $exe
& $exe --smoke
```

Inspect each binary before rebuilding. The smoke test presents a window, repaints a switch and verifies resizing. A static executable can still load system DLLs. Check runtime-loaded libraries such as ANGLE independently, and test the complete package on a clean destination system.

## Native

Run each command in a separate build directory when testing library isolation.

```sh
cargo check -p ruvis --no-default-features
cargo run -p ruvis --example platform_probe --features desktop
cargo run -p ruvis --example platform_probe --features desktop -- --window
cargo build -p ruvis --example platform_probe --features gles
# Install the trusted EGL and GLES libraries beside the executable first.
cargo run -p ruvis --example platform_probe --features gles
cargo run -p ruvis --example platform_probe --features gles -- --window
```

The same 160 × 96 scene renders three overlapping opaque rectangles. The first mode reads the retained canvas. The window mode requires a presentation callback, requests diagnostic readback for GLES and closes after checking every RGB pixel. Neither method captures the final desktop compositor.

| Target | Requested backend | Matching libraries | Scope |
| --- | --- | --- | --- |
| Windows | ANGLE D3D11 | libEGL.dll and libGLESv2.dll | HWND and offscreen |
| Linux | ANGLE Vulkan | libEGL.so and libGLESv2.so | Experimental Xlib and offscreen. Wayland surfaces are unsupported. |
| macOS | ANGLE Metal | libEGL.dylib and libGLESv2.dylib | Experimental layer-backed AppKit view and offscreen |

Use one ANGLE build for the target CPU, with EGL platform extensions and GLES 3. Linux needs a Vulkan loader, an ICD and an X11-enabled build for windows. macOS needs Metal and a valid view layer on the main thread. Check indirect dependencies with ldd or otool, install any required runtime libraries, and sign nested libraries with the application on macOS. Retain upstream notices. DXGI adapter selection and D3D11 shared textures remain Windows-only. Native non-Windows text uses raster layers.

The [workflow](../.github/workflows/platforms.yml) separates checking, linking and execution. Its staging tool looks for a matched pair in a test browser installation and prints hashes. Availability varies by distribution. This is a CI input, not a redistributable package or a source build of ANGLE. Missing libraries, unsupported surfaces, known software adapters and renderer mismatches fail the strict probe. The release gate requires API documentation and Release platforms on the same commit. Hosted Windows and Linux check and link GLES. Native software, hosted macOS GLES, Linux CPU Vulkan and both browser tests still run. Dispatch [Hardware rendering](../.github/workflows/hardware.yml) on a trusted ref for each dedicated self-hosted runner labelled ruvis-gpu and Windows, Linux or macOS. Use an interactive desktop with Python and Bash, plus the system Vulkan loader and vulkaninfo on x86-64 Linux. Keep both offscreen and window renderer logs. Release checks alone do not certify GPU hardware. Cross-checking Rust code alone does not verify linkage, signing or execution.

## Interpret the renderer log

Linux CI stages the system Vulkan loader beside the executable under both `libvulkan.so.1` and `libvulkan.so`. Verify loader discovery before diagnosing the driver. The dedicated Lavapipe job builds a debug probe with `RUVIS_PROBE_LAVAPIPE=1` and verifies CPU Vulkan. Keep the normal probes strict. Microsoft Basic Render Driver, llvmpipe and SwiftShader cannot establish hardware acceleration. An Apple Paravirtual result covers the virtual Metal device only.

## Browser

```sh
cargo build -p ruvis --example platform_probe --target wasm32-unknown-unknown
python tools/platform/browser.py /path/to/chrome target/wasm32-unknown-unknown/debug/examples/platform_probe.wasm
```

The runner embeds WebAssembly and the existing GLES fill shaders in a local page. Canvas 2D displays a reference raster computed by the WebAssembly fixture. WebGL2 draws commands exported from that same fixture and validates RGBA readback with the row order reversed. The browser owns the graphics implementation and may use software. Even a renderer string mentioning ANGLE does not qualify as a native ANGLE result.

This probe covers geometry, opaque fills and readback. For retained scenes, editing, text, SVG, scrolling and context loss, run [Browser Settings](web-settings.md). Browser accessibility and system IME candidate placement need separate verification.

[WebAssembly and browser input](web-settings.md) · [Windows GLES and ANGLE D3D11](gles.md) · [Unsupported and unverified capabilities](limitations.md)
