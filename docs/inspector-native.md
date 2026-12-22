# Native Inspector and framework providers

[中文](inspector-native.zh-CN.md) · [Live protocol](inspector-live.md) · [Analysis](inspector-depth.md) · [Inspector developer tools and performance analysis](inspector-analysis.md)

## Architecture and implementation sequence

|Stage|Design|Acceptance|
|---|---|---|
|P2-1|Standalone Rust process with Ruvis software rendering, logo and light/dark palettes|No Ruvue, Python or WebView runtime|
|P2-2|Resizable split view, search, collapsible tree and properties|Only visible rows mount controls|
|P2-3|Optional version 1 provider extension|Discovery, revisions, removal, atomic rejection|
|P2-4|Components, elements and native nodes with independent identities|Multi-node links, picking, stale references|
|P2-5|Rules, computed values, inheritance and box model|Separate host data from measured geometry|
|P2-6|Props, state and dependency inspection|Display authorized host data only|
|P2-7|Timing, resources and input event charts|Preserve missing values|
|P2-8|Binary distribution, automation and integration|Test native and framework applications, isolation and exit|

## Run locally

```sh
cargo build --locked --release -p ruvis-inspector
cargo run --locked -p ruvis --features inspector-live --example live_inspector -- --framework
```

In a second terminal run the built executable under target/release. Paste the probe's private PORT:TOKEN into the masked field. Omit --framework on the probe to inspect native nodes alone. The client uses Rust 1.88 or later. Windows CI builds a standalone artifact. Application defaults stay unchanged. Listening requires inspector-live and an explicit Scene::start_inspector call.

Pick follows the pointer in the target. Click a row to highlight it, Clear to stop. Drag the divider and use the wheel over either pane. Search by name, ID or source. Switch providers above the tree and windows in the footer. Cycle linked nodes using Native. Layout uses logical dimensions and physical draw bounds. Rings are schematic. Styles and Computed require host fields. Properties includes attributes and props. State and Dependencies show what the provider exposes. An exclamation mark links a node to diagnostics in Layout.

## Automation

```sh
ruvis-inspector --stdin
ruvis-inspector --dump > report.json
ruvis-inspector --open report.json --tree components --panel state --dark
ruvis-inspector --open report.json --tree elements --panel computed --save computed.png
ruvis-inspector --open report.json --page memory --save memory.png
```

Use a private pipe for the first line of stdin. Never put credentials in arguments, logs or reports. The single-window commands also accept RUVIS_INSPECTOR. The GUI accepts RUVIS_INSPECTORS as a JSON map of up to 16 aliases to credentials. Use separate targets. The listener serves one client at a time. With --stream, send one JSON request per subsequent line, including version 1, for example {"version":1,"op":"timeline"}. Read the complete reply per line. --dump emits UTF-8 JSON containing snapshot, providers and frames. --open also accepts a bare snapshot. --save renders the Inspector view to a new PNG. Application pixels require separate authorization.

Each live connection runs on a worker with a latest-result mailbox and a 250 ms poll interval. The client consumes ordered node and draw deltas when available and refreshes provider data on revision change. Separate requests can span frames. A bounded history shows up to 180 samples since attachment. Performance and Memory show per-series peaks as the chart scale and the latest value above each chart. Events groups the recorded interval into 64 bins. A quiet window can have zero frames. Unavailable readings carry no implied zero. Long fields can be truncated on screen. Use the JSON for complete values.

## Provider contract

Register a complete replacement with Scene::set_inspector_provider(name, Some(report)) after startup. Pass None to remove it. hello.provider == 1 advertises support. timeline.providerSerial signals changes. The providers operation returns revision and a name-to-report map. Identical updates keep the revision. The scene validates before replacement and filters unmounted native references. Hosts must refresh logical rows on unmount.

```json
{"version":1,"capabilities":["elements","computed"],"components":[],
 "elements":[{"id":"e1","name":"button","parent":null,"nativeNodes":[],
              "computed":{"opacity":1}}]}
```

Use at most eight providers, each up to 8 MiB of compact JSON. Names use 1–64 ASCII letters, digits, underscores, dots or hyphens. Declare unique capabilities. Both arrays are required. Declare each nonempty tree. Row id and name are nonempty strings up to 512 bytes without control characters. IDs are unique per tree. Parents precede children. An element's optional component references a component ID. Fill nativeNodes with Scene::inspect_id results. Use optional source, attributes, props, styles, inherited, computed, state and dependencies fields only for approved information. Exclude secrets, user text and private paths. The tool evaluates no code and opens no source paths. Protect exported reports as application data.

Run cargo test --locked -p ruvis-inspector and cargo test --locked -p ruvis --features inspector-live --lib provider. Check an empty provider map, node replacement, theme changes, scrolling and disconnect. Verify the application remains usable after the client closes.
