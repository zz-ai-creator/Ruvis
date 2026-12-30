# Input devices, selection and data transfer

[Documentation](README.md) · [简体中文](devices.zh-CN.md)

A scene owns focus, contact capture, shortcuts, selection and the current drag session. A host translates platform events, supplies a monotonic clock and presents frames. The application decides which data to offer, whether to accept it and how to change the model. Handles stay in their originating scene. An offer can travel between scenes without sharing nodes.

## Integration sequence

1. Enable `ui`, register event handlers and render once to establish bounds. Reuse the same scene for subsequent events.
2. Supply key edges, contact samples and wheel deltas in the units below. Apply platform defaults only for unconsumed keys. Use a queue for model writes from callbacks.
3. Register selectable leaves, drag sources and drop receivers. Apply queued changes before the next render. Keep private data out of announcements and drag previews.
4. Schedule the next `deadline()`, call `tick(now)` and render the resulting damage. Deliver cancellation on loss of capture and `Input::Blur` on window focus loss.
5. Expose text ranges and virtual data through the host accessibility adapter. Verify transfer, cancellation, focus, Unicode boundaries and rendered pixels separately.

## Keyboard and pointing devices

`route_physical_key(&event, Some("KeyQ"))` carries the physical position independently of the logical character. `route_key` omits the physical code. Register `on_shortcut` on the nearest relevant scope. The focused node's key listener runs before its shortcuts, followed by each ancestor up to the modal boundary. Exact Control, Alt, Shift and Meta flags are required. A matching non-repeating shortcut consumes repeated presses without re-running the command. Key releases remain available to key listeners. IME preedit has priority.

`dispatch_contact` accepts distinct active IDs, physical client positions, normalized pressure and optional pen tilt in degrees on each axis. The deepest registered `on_contact` ancestor owns the sequence through End or Cancel. An unclaimed first contact drives the existing primary action path. Avoid also sending synthesized mouse events for the same contact. The desktop adapter forwards touch and available force. Mouse contact handlers receive primary drags. Hosts with stylus APIs supply Pen and tilt directly. The desktop event library does not consistently expose native pen identity or tilt.

`wheel_pixels` divides physical displacement by the current scale once. `wheel_xy` takes fractional logical deltas. Positive values scroll right and down. `set_cursor` inherits through parents and resolves against capture during a drag. Custom cursors use straight RGBA8, a hotspot inside the image and a maximum of 256 pixels per side. Native cursor limits can be smaller.

## Clipboard and drag sessions

`Transfer` represents text, RGBA8, paths or a named private byte stream. Validate incoming payloads and apply application limits before decoding or opening anything. `MemoryClipboard` retains one value. With `desktop`, keep `SystemClipboard::open()` alive while the application owns the clipboard. Use the `Clipboard` trait and the format identifiers `text/plain`, `image/rgba8` and `application/x-file-list`. On Windows a private format uses the registered name `Ruvis.Transfer.1/<name>` and a little-endian u64 byte count before the payload. Other desktop systems return an error for private formats. Embedded hosts may implement their own adapter.

Windows uses `clipboard-win` for native text, UTF-16 file lists and private data. Text and file lists are each limited to 16 MiB of native storage. Text containing a NUL is rejected before writing. Private data is limited to 64 MiB including the length header. Reads check the allocation size under the same lock as the copy and validate the resulting `Transfer`.

With `clipboard-image`, Skia encodes straight RGBA8 as PNG and the adapter also publishes bottom-up `CF_DIBV5`. Reads prefer PNG, then `CF_DIBV5`, then `CF_DIB`. The first available format must decode successfully. The adapter limits each clipboard image to 256 MiB of encoded data and 32 million pixels. This path works independently of the public `png` feature. Other desktop platforms use `arboard` with `image-data` for image transfers.

A primary press arms the nearest `set_drag_source`. Motion of four logical pixels along either axis switches from click to drag. `DragOffer::new` accepts an optional image preview. The desktop host uses the image as a cursor within its size limit. Enter and Over callbacks return acceptance. Release rechecks the target before Drop. Rejection or cancellation sends Leave to a hovered receiver. Escape cancels the drag first. Source deletion or blur ends the session.

For independent hosts, clone `drag_offer()`, call `drag_leave` when crossing a window boundary, forward destination-local coordinates to `drag_over` and `drop_offer`, then call `cancel_drag` on the source. The built-in `run_windows` host uses client origins and physical bounds for captured mouse moves. It skips blocked windows. Overlapping windows use reverse registration order when only geometry is available. Platforms without global client origins require destination motion events. Native file drops need a known client pointer position. Exporting a drag to another process is outside this protocol.

## Text, scrolling and accessibility

Document hosts can opt into `document-text` revision 1 instead. Call
`set_document_text` with `Some(DocumentText::Element)` for an element's own
text or `Some(DocumentText::Anonymous)` for a direct flex text item. A press
in the row beside the latter starts at its line boundary. A `Control` label
can be included in a drag from elsewhere but does not initiate a selection.
Use `document_selection_target` to resolve the default before dispatching
cancelable selection events. Passing `None` disables the leaf. Drag extension
uses the nearest visible document text in gaps. Ranges follow the scene's
display order and omit fully clipped leaves.

Enable `set_selectable` on each participating plain text leaf. Double-click selects a Unicode word segment and triple-click a shaped line. `select_text` takes two pairs of handle and UTF-8 byte offset at grapheme boundaries, in either direction. `selected_text(separator)` joins visible participating leaves in display order. A recycled or removed leaf must not serve as persistent record identity. Selection uses shaped clusters and a cached transparent layer shared by software and GPU rendering. Editors use `set_editor_selection` and `selection_offsets` separately.

Grid selection, text dragging and drag targets use the nearest scroll viewport. Edge zones span up to 24 logical pixels. Speed increases to 960 logical pixels per second per axis. The clock requests 16 ms steps and caps each elapsed step at 100 ms. Release, cancellation and exhaustion stop scheduling. Hosts can also call `auto_scroll` directly.

`accessible_grid_cell` resolves an offscreen or merged address through the provider without mounting or scrolling. The desktop tree exposes mounted cells and grid scroll actions. Editor TextRun nodes map grapheme indices to byte offsets for SetTextSelection. Passwords and active compositions omit these runs. Use [painted grapheme boxes and visual lines](application.md) for geometry. Wrapped desktop runs retain field bounds. `announce` publishes the latest polite or assertive message with a sequence number. Accessibility updates may coalesce between frames.

## Checks

```sh
cargo test --locked -p ruvis --features ui --test devices
cargo run --locked -p ruvis --features desktop --example transfer -- --smoke
cargo run --locked -p ruvis --features desktop --example transfer
```

The [two-window example](../crates/ruvis/examples/transfer.rs) accepts text and file drops. Smoke mode exercises each scene independently. On Windows, run `python tools/transfer_windows.py <path-to-transfer.exe>` on an interactive desktop to send synthetic mouse messages across two windows. The optional `selected_label_skia_gpu` test requires `skia-gpu` and a decimal adapter LUID in `RUVIS_TEST_LUID`. It compares the full RGB result at two scales. Test physical pens, system clipboard ownership and assistive technology independently on each target.
