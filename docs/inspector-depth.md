# Inspector analysis and automation

[简体中文](inspector-depth.zh-CN.md) · [Connection and base protocol](inspector-live.md)

## Architecture and implementation sequence

| Stage | Design | Acceptance |
|---|---|---|
| P1-1 Updates | A connection retains ordered node and draw tables | Insert, change, remove, reorder, stale reset and reconnect |
| P1-2 Source | Host-provided logical file, component and position keyed by handle | Reverse lookup, removal and path validation |
| P1-3 Layout | Combine visibility, clipping, interaction and paint order | Identify coverage candidates and distinguish hidden and offscreen nodes |
| P1-4 Repaint | Associate mutations, measurements, damage and uploads with presentations | Report observed work and incomplete attribution separately |
| P1-5 Performance | Stage flame chart, budget, percentiles and slow frames | Explicit units and inclusive parent stages |
| P1-6 Resources | Lifecycle, metric cache reuse, evictions and growth | Separate suspicious growth from proven leaks |
| P1-7 Visual checks | Separate authorization for one-shot capture and crops | Software and Skia Vulkan, denial and per-scale baselines |
| P1-8 Automation | Structured filters, reports, assertions and named connections | Nonzero failure exit, no code evaluation or credential logging |

The scene thread samples presentations, the connection worker compares reports, and the client analyzes and displays them. The default build, offline inspector and unstarted live feature open no socket. Use the [live client](inspector-live.md). The Rust capability inspector-depth is 1. The v1 hello result adds depth 1. Existing clients can continue using snapshot.

~~~rust,ignore
let private_endpoint = scene.start_inspector()?;
scene.set_inspector_source(button, Some(("views/Settings.rv", "Save", 42, 9)))?;
// Enable only where exporting the entire window is safe.
scene.set_inspector_capture(true)?;
~~~

Use a relative logical file identifier and one-based line and column. Never pass sensitive names. Update reused nodes, pass None to remove a mapping or dispose the node to remove it automatically. Scope IDs by window. The host interprets templates and CSS. The protocol never opens files.

## Queries and updates

Send one request per line with tools/inspector.py stream. Use the actual revision returned by delta.

~~~jsonl
{"version":1,"op":"locate","file":"views/Settings.rv","line":42}
{"version":1,"op":"delta"}
{"version":1,"op":"delta","since":1}
{"version":1,"op":"timeline","after":12}
~~~

Locate matches all supplied file, component, line and column fields exactly. Use node source for the reverse direction. Delta returns put, remove and optional order for nodes and draw, with other fields in state. Clear both tables on reset at first use, after reconnect or on a stale revision. Each connection has one baseline. Snapshot construction on the UI thread still visits mounted content. snapshotUs excludes transport. The window refreshes on frame, event and metadata revisions. Check serial gaps when requesting timeline after an earlier serial. History retains 180 frames.

Layout flags are geometric. transparentControl identifies an interactive node with zero local opacity. coveredCandidate includes the covering ID and rectangle. It checks up to 64 later solid rectangular panels for full sibling coverage. Inspect rounded corners, masks, inherited opacity and intentional overflow separately. Coverage alone cannot establish reachability.

## Analysis and automation

~~~sh
python tools/inspector.py query --where '{"issue":"clipped"}'
python tools/inspector.py assert --where '{"component":"Button"}' --count 1
python tools/inspector.py report --seconds 3 --budget 16667
python tools/inspector.py capture --output "base-{scale}.png"
python tools/inspector.py capture --reference "base-{scale}.png"
~~~

- Query filters by id, kind, role, visible, disabled, pointer, parent, component, file, line, issue, focused and drawn. All supplied conditions must hold. Count and image mismatches exit 1. For sessions, privately set RUVIS_INSPECTORS to a JSON object mapping aliases to credentials. Include window in every request. Send each window a request within eight seconds or reconnect.
- Report samples for zero to six seconds. Idle windows can yield no frames. Present measures desktop draw entry through submission return in microseconds, including layout, paint and swap. It excludes scanout. The Slowest tab draws an aggregate stage flame chart with nested costs, without call-stack sampling. Percentiles use nearest ranks. The budget is diagnostic only. Separate capture frames from performance samples.
- Causes link two presentations to observed mutations, invalidations, damage, measurements and main visual upload bytes. Each frame retains up to 32 relevant events and 128 work entries from a session with 256 recent events. Incomplete signals possible truncation. Shared caches, effects and OS redraws can remain unattributed. Repetition alone cannot establish causation.
- Text metric hit ratio excludes bypasses. Evictions are separate. Lifecycle counts mounts and disposals, with deltas from first to last sample. sustainedGrowth requires at least eight complete nondecreasing samples with four distinct values. Repeat the same navigation after warmup before investigating leaks. Byte counters overlap and do not measure total process memory.

## Capture and validation

Enable --capture on the example. Capture takes an optional node ID and schedules a full repaint. Fetch pixels once after submission, retrying pending. The result includes rect, scale, serial, node and hexadecimal RGB. The capture precedes the outline. Node crops use the intersection of bounds and clip, including overlaid content and excluding system popups. Each requested Skia Vulkan capture synchronously reads the full frame even for a crop. Password editors and surfaces above 16,777,216 pixels block capture. Revoke with set_inspector_capture(false). Disconnect discards pending images. Other sensitive content cannot be recognized automatically.

The CLI uses Pillow for images. Output files must be new. The {scale} placeholder selects the current content scale. Compare original-size RGB against each scale's own baseline. The report includes pixel count, bounding box and channel peaks. On Windows run tools/test_live_inspector.py and tools/test_inspector_depth.py with the example executable, adding --skia-gpu for hardware. Run the former with and without --capture. The latter launches three processes at fixed 1, 1.25 and 2 scales and checks a deliberate one-pixel failure. This does not exercise physical monitor transitions.
