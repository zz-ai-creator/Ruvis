# Desktop event loop and windows

[Documentation](README.md) · [简体中文](desktop.zh-CN.md)

Use `desktop::run_interactive` for activation and presentation callbacks. Use `run_with_frame` to drain application changes before rendering. Keep blocking I/O and decoding on workers. Send a bounded batch through `Wake::update`. Success indicates queue admission. Inspect the presented scene for the visible result.

`desktop::run_with_frame` runs `before_render: impl FnMut(&mut Scene) + 'static` after window resize and before layout and paint. Read input and appearance and write styles for this frame. Geometry still reflects the previous layout. The callback does not schedule another frame. Only a successful presentation triggers `on_present`. Run `cargo run --features desktop --example frame` to verify pointer and keyboard focus changes.

## Request Skia GPU presentation

Enable `skia-gpu` and call `scene.prefer_skia_gpu(true)` before entering the loop. Software remains the default. Inspect `gpu_renderer`, `gpu_fallback` and `provisional` in the presentation callback. `set_skia_gpu_readback(true)` updates the CPU-visible scene for diagnostics and can delay presentation. `vk_present_time` includes the window image acquisition, GPU submission and presentation call on the host. It is part of `swap_time`. See [Vulkan requirements](skia-gpu.md).

Windows can prepare the device while the host opens the window. `set_skia_gpu_prewarm(false)` disables that preparation. `set_skia_gpu_start_delay(n)` defers startup by `n` successful software presentations without scheduling redraws. `set_skia_gpu_retention(duration)` keeps a device between windows for up to 30 seconds, with zero as the default. After `request_skia_gpu_reset()` schedule a redraw.

## Multiple windows

Declare windows in owner-first order at startup. Wake handles address individual windows. Closing an owner closes descendants. Windows uses native ownership. Other platforms use host lifecycle and modal input routing. Transparency requests go to the window manager. RGB software buffers cannot guarantee per-pixel desktop transparency. Request a native drag during an active press. AccessKit exposes nested roles, values, disabled, expanded and selected states with focus and activation actions. Character-level assistive editing needs additional integration.

See [window ownership](../crates/ruvis/examples/windows.rs) and [frame callbacks](../crates/ruvis/examples/frame.rs).

## Native state and close decisions

Use `run_windows_with_events(specs, handler)` for one or more windows. The handler receives `(&Wake, DesktopEvent)` on the UI thread. Store a cloned wake by `window_index()`. Indices are stable for this run and never recycled. A dynamic window created by `open_window` gets its own wake. `Opened` precedes the first presentation. Use the window's `presented` callback to confirm a successful frame.

The desktop-shell capability uses the Windows multi-window event loop. Queue commands with `Wake::shell` and receive `DesktopEvent::Shell`. Popup items are shared immutable IDs, labels and enabled flags. Zero denotes a separator. A notification icon belongs to its native window, uses a 32×32 RGBA8 buffer, and is withdrawn on removal or owner shutdown. Explorer restart triggers a registration attempt. Only popup choices, dismissal, left clicks and shell operation results enter the window stream. Commands do not open files or execute external actions.

The desktop-frame capability adds outer size, optional physical client origin and monitor identity. IDs belong to the current event loop and can change after disconnection. On Windows, monitor work area edges and physical pointer position are sampled with the observation. Pointer motion alone does not generate window state events. Use an explicit query to refresh idle windows. The Windows Frame command requests an optional position and/or outer size in physical pixels without activating the window. The OS may constrain or defer the change. Confirm actual geometry through observations.

`Changed` reports observed state changes on native move, resize, focus, scale, theme and occlusion events or window commands. A command can complete asynchronously. Call `query_window()` for a fresh `Snapshot` even when hidden or minimized. Queue acceptance does not guarantee a reply after destruction. A monitor hot-plug alone may require another query. Positions are physical desktop coordinates of the outer frame. Sizes are physical client pixels. Minimized coordinates and zero dimensions should not be saved as restore bounds. A missing platform value stays `None`. Monitor indices describe one enumeration and can change. `WindowCommand::Monitor` takes a logical offset from the selected monitor's physical origin.

Native close requests and `request_close()` deliver `CloseRequested(id)`. Return `Allow`, `Cancel` or `Defer`. For a deferred decision, call `resolve_close(id, allow)` on the same wake. Repeated requests coalesce until resolved. Foreign, repeated and stale replies have no effect. A blocked owner ignores close requests. Direct `close()`, native destruction and owner shutdown bypass this veto. Owned descendants receive `Closed` before their owner. Independent windows keep the loop alive.

Run `cargo run -p ruvis --features desktop --example window_events` for the [window lifecycle check](../crates/ruvis/examples/window_events.rs). Add `-- --native-close` and close the first window once to exercise the platform request.

## Minimized windows

The desktop host stops presenting and scheduling visual ticks while a window is minimized or reported occluded. Application timers still run. On return, animations sample elapsed time without replaying skipped frames. Other windows keep their own schedules.

After 30 seconds minimized, the host releases the software presentation surface. After five minutes it also drops rebuildable window caches, including text masks and scratch layers. A platform memory warning can trigger both steps early for minimized windows. Occlusion alone never starts these deadlines. Restoring cancels pending releases. Editor state and live assets survive. The cache trim can release the Vulkan renderer and force a full redraw on restoration. The first successful software presentation after restoration covers the entire client area before damage-only updates resume.

Run `cargo run -p ruvis --features desktop --example restore` on an interactive Windows desktop. The [two-window check](../crates/ruvis/examples/restore.rs) exercises timers, redraw suppression, a background change, restoration and resizing. For Vulkan, enable `skia-gpu` and pass a decimal DXGI adapter LUID after `--`. Without the LUID the example uses software. This check enables readback to verify pixels.

[Platform backends and runtime checks](platforms.md) · [Pointer, keyboard and focus](input.md) · [Damage, caches and presentation](rendering.md)

## Platform responsibilities

Ruvis owns a common native interface for operations, capabilities and replies. It selects the backend, manages platform resources and classifies system errors. Reuse existing window support and isolate platform differences in drivers. Reject unsupported operations before queueing them. Distinguish missing observations from unsupported operations. Callers should not dispatch by OS. Ruvue owns Web and Electron semantics.

## Desktop capability matrix

The pinned `desktop::capabilities()` declaration controls popup, tray, frame, cursor and work_area. Only Windows currently implements those five operations. Menu data construction and theme observations are independent. Logical ownership and modal input isolation are portable. Windows also applies native ownership and disables blocked owners.

Future title and resizability observations must distinguish missing values from unsupported queries. Existing size limits refer to client dimensions. Frame constraints require inset conversion and scale updates. Assess icons, stacking, taskbar visibility and opacity independently. X11 and Wayland require session checks in addition to compile target checks.
