# Live Inspector and debugging protocol

[简体中文](inspector-live.zh-CN.md) · [Snapshot schema](inspector.md)

## Architecture and implementation sequence

| Stage | Implementation | Verification |
|---|---|---|
| P0-1 | Explicit loopback listener per Scene with random credentials, dispatch via Wake | Opt-in, invalid credentials, reconnect |
| P0-2 | Separate Python process and Tk window | Attach, refresh and close independently |
| P0-3 | Raw Scene hit test and presentation outline on software or GLES | Physical coordinates, follow, clear and disconnect |
| P0-4 | Compare logical tree and physical draw records | Hidden, zero area, clipping and overflow candidates |
| P0-5 | Bounded timeline of submitted frames | Stage times, FPS and idle polling |
| P0-6 | Software, text, glyph, image and GPU counters | Unknown values remain distinct from zero |
| P0-7 | Separate event history and focus and capture state | Preserve host records, omit text and restore timing |
| P0-8 | Versioned JSON lines shared by CLI and window | Invalid operations, stale handles and export |

The UI thread owns the scene and captures diagnostics. A worker authenticates and exchanges owned messages. Native IDs let a host correlate template locations, component names and CSS values outside Ruvis.

## Try it

Run these commands in separate terminals from a checkout with the live feature. Paste the private PORT:TOKEN line into the second terminal. Use Python 3 with Tk for the window.

~~~sh
cargo run --locked -p ruvis --features inspector-live --example live_inspector
python tools/inspector.py
~~~

Select a tree row to highlight its clipped rectangle. Follow pointer tracks the original window without intercepting clicks. Clear exits follow mode. The software presenter copies a full buffer while highlighting. GLES draws four edge strips before swap. Both paths add diagnostic work. Close the inspector before measuring production performance.

For an application, enable **inspector-live**, call **Scene::start_inspector()** before handing the scene to the desktop host and deliver the credential privately. Only the example prints it. Neither default builds nor the offline inspector enable this endpoint. Even with the feature compiled, no socket opens until requested. One client per scene can attach after first presentation. Call **set_inspector_images(Some(&cache))** after starting and after cache changes. **stop_inspector()** revokes access. Schedule a redraw when it returns true. Disconnect clears highlights, discards live history and restores the previous timing setting. The credential remains valid until stop or scene destruction.

## Automation

Use **python tools/inspector.py snapshot > frame.json**, **pick 60 120**, **timeline** or **stream**. Credentials come from RUVIS_INSPECTOR or the first stdin line. Avoid command-line credentials and shared logs. Stream handles authentication and exchanges one JSON object per line. Keep the connection open for history.

~~~jsonl
{"version":1,"op":"snapshot"}
{"version":1,"op":"pick","x":60,"y":120}
{"version":1,"op":"highlight","node":"1:4294967300"}
{"version":1,"op":"follow"}
{"version":1,"op":"timeline"}
{"version":1,"op":"clear"}
~~~

Direct clients connect to 127.0.0.1 on PORT and first send **{"version":1,"op":"hello","token":"TOKEN"}**. The result lists supported operations. Every reply has version 1 and either result or error. Use UTF-8, LF and at most 4096 request bytes including LF. Malformed input or an eight-second read timeout ends the connection. The transport is local plaintext. Treat credentials and reports as sensitive. There is no remote execution or business data mutation. Pixel export requires [separate application permission](inspector-depth.md).

* Pick uses physical client pixels and returns a string ID or null. Use the actual returned ID for highlight. Unknown or retired drawings return notDrawn. Pending snapshots or picks return pending. Retry after presentation.
* Snapshot extends the offline report with selection, serial, diagnostics and up to 256 liveEvents. Event seq gaps indicate eviction. Host events remain separate. Capture and pointerCapture track transitions even within one frame. Coordinates and roles can reveal interaction patterns. Text, passwords, clipboard values and labels are omitted.
* Flags hidden, zeroSize, noDraw, clipped and overflowCandidate describe geometry. Intentional overflow, sibling occlusion and per-pixel masks require review. Full tree requests cost work proportional to mounted content.
* Timeline returns the last 180 connected presentations, serial, eventSerial and nowUs. Event and frame us share a monotonic endpoint clock. Layout, paint, present and swap use microseconds. FPS uses recent presentation intervals. A fresh idle connection can have no frames. Polling never schedules a frame. Entry counts and byte counters may overlap. GPU residency is an estimate and absent telemetry is null.

## Regression

Run **python tools/verify.py L3**. On a visible Windows desktop run **python tools/test_live_inspector.py path/to/live_inspector.exe** after building the example. Repeat with features **inspector-live,gles**, ANGLE DLLs beside the executable and **--gles** after its path. The probe moves and restores the cursor, checks original-window pixels, verifies focus and capture, reconnects and closes only its child. Browser clients retain the [offline viewer](inspector.md).
