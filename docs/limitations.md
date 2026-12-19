# Unsupported and unverified capabilities

[Documentation](README.md) · [简体中文](limitations.zh-CN.md)

## Unsupported interfaces

| Area | Boundary | Available alternative |
| --- | --- | --- |
| Linux ANGLE windows | No native Wayland EGL surface | X11 with Vulkan, or software rendering |
| Native child surfaces | `surface-hwnd` requires Windows desktop | Composited bitmap frames |
| Shared hardware textures | Direct import requires D3D11 on the same adapter | CPU RGBA8 bitmap submission |
| Assistive text editing | Character-level operations need additional platform integration | Expose field semantics, value, selection behavior and keyboard access separately |

## Verification boundaries

A successful build proves compilation. A virtual Metal device, CPU Vulkan or software WebGL result applies to that device only. Verify physical GPU behavior on the deployment target. Native IME popup placement, late UI Automation subscriptions, display migration and driver reset also require system-level checks. The browser harness simulates composition and clipboard events. It cannot verify the system candidate window.

[Platform backends and runtime checks](platforms.md) · [WebAssembly and browser input](web-settings.md)
