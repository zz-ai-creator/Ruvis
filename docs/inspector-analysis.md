# Inspector P3 developer tools and performance analysis

[中文](inspector-analysis.zh-CN.md) · [Native client](inspector-native.md)

## Architecture and implementation sequence

|Stage|Delivery|Check|
|---|---|---|
|P3-1|Workspace, keyboard commands, context menu, copy and split view|Reopen preferences without credentials|
|P3-2|Follow, lock, navigate and compare geometry|Scale, empty and stale nodes|
|P3-3|Explicit temporary edits and undo|Denied edits, conflicts, revocation and disconnect|
|P3-4|Damage, clips, overflow, effects, GPU isolation and preview|No implicit readback|
|P3-5|Frame range, phase bars, percentiles and slow frame details|Missing samples remain distinct from zero|
|P3-6|Resource baseline, cache metrics, growth and retention|Keep windows separate|
|P3-7|Framework updates, dependencies and source navigation|Ruvue integration and explicit local root|
|P3-8|Bounded trace, replay and JSON comparison|Recorded frames and Explorer integration|

The scene owns rendering facts, the framework publishes projection metadata, and the separate client analyzes samples. Listening, capture and editing are separate opt-ins. Existing performance checks remain independent.

## Start and inspect

Run the demo and client in separate terminals. Use a private pipe for the credential. Only one active connection per target is supported. Replace example IDs with IDs from the report.

```sh
cargo build --locked --release -p ruvis-inspector
cargo run --locked -p ruvis --features inspector-live --example live_inspector -- --framework --edits --capture
```

```sh
ruvis-inspector --stdin --workspace desk.json
ruvis-inspector --record run.rvt --samples 40
ruvis-inspector --open run.rvt --sample 5 --page performance --save frame.png
ruvis-inspector --open run.rvt --analyze --budget-us 16667 --baseline before.json
ruvis-inspector --open report.json --tree elements --node button1 --panel source --source-root ./src
```

Use the menu or right-click a row. Ctrl+C copies the selected row as JSON. Ctrl+S saves the divider, theme, page, tree and panel to the specified workspace. These shortcuts yield to the search editor. F2 follows the target pointer. Enter locks the current selection in the Inspector. Escape clears. Up and Down navigate to the parent and first child. Pin a reference and inspect Measure for physical bounds, logical dimensions and gaps. This uses axis-aligned draw bounds. Missing geometry stays unavailable.

## Session writes

Only a trusted debug host should call Scene::set_inspector_edits(true) after starting inspection. hello.edits controls the Edit tab. UI buttons offer common values. For exact values use --stream with a credential line followed by requests like these.

```json
{"version":1,"op":"override","node":"1:4294967300","property":"padding","value":8}
{"version":1,"op":"undo"}
{"version":1,"op":"restore"}
```

Use logical width or height 0–8192, uniform padding 0–512, opacity 0–1 or integer RGB color 0–16777215 for a panel or text. The session journals up to 128 changes through native layout and paint setters. These change actual scene properties and can cause layout, observers and repaint. No application source is written. Editors, managed image geometry, surface bases and active motion owners are excluded. Undo or Ctrl+Z reverts one entry. Restore, disconnect and revocation unwind in reverse order only where the field still matches the preview. A later differing host value wins. An identical host write cannot be distinguished. Removal discards the handle history. New motion releases previews before taking its base.

## Rendering and analysis

Render flashes observed damage in the client. Clip compares the selected draw bounds and clip. Overflow includes clipping candidates. Effects marks nodes with an effect or raster cache. GPU layers shows up to 128 submitted isolation regions from the last recorded desktop GLES frame. See isolations and causes.incomplete for context. This does not reconstruct the driver compositor. Maps draw up to 500 regions. Capture once uses separate target authorization and requests one full client image. It is a static reference and may become stale. No polling of application pixels occurs. Disconnect before sharing sensitive data.

Performance selects all retained frames or the last 30, 60 or 120. Click a stacked bar to inspect a frame. Without a selection the slowest measured frame is shown. Present includes layout and paint. The remaining segment includes other work. Subphases are nested. Durations are microseconds in JSON and percentiles use nearest rank. The UI slow threshold is 16667 µs. The CLI budget controls reporting only. Memory compares with a pinned baseline, shows resource deltas and the first 128 retained IDs. Node identity is meaningful within a single scene lifetime. Retention alone cannot establish a leak.

Providers can attach updates with reason, fields and sequence, dependencies, styles and source with file, line and column. Projection changes do not identify arbitrary script writes. Source loads a local UTF-8 file up to 2 MiB under the canonical authorized root and highlights its one-based line. No editor command or provider code is executed.

A trace starts with RUVIS-TRACE/1 followed by one complete UTF-8 JSON report per line, including elapsedMs. It samples at 250 ms intervals plus request time, up to 600 samples or 256 MiB. Use a new filename. --sample uses zero-based indexes and defaults to the last snapshot. Each includes up to 180 recent frames. Replay reconstructs observations and does not inject input. Protect traces like application data. --analyze emits timing, slow frame causes, growth, cache ratio, diagnostics and optional baseline comparison. Compare like workloads and backends.

Run tools/test_native_inspector.py with the client and demo paths on Windows. Append --gles for an ANGLE-enabled probe with its DLLs. The harness checks opt-in boundaries, undo, disconnect, capture, trace and offline views. Python is used for this external test only.
