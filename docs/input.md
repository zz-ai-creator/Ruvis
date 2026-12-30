# Pointer, keyboard and focus

[Documentation](README.md) · [简体中文](input.zh-CN.md)

`Scene::on_key` accepts one logical key listener per handle. `Scene::route_key` bubbles a `KeyInput` from focus within the modal scope. The listener receives the original target, logical key, press or release, repeat, Shift, Control, Alt and Meta. Returning true consumes the event. IME preedit owns keyboard input until composition ends. Headless callers route keys separately from platform defaults.

At four physical pixels of motion in either axis, a captured control can offer a drag. Only a listener accepting `Gesture::Drag` claims the gesture. Unclaimed motion preserves activation on release over the original target. A claimed drag ends with drop or cancellation. Scrollbar dragging and editor selection use their own geometry.

Desktop and headless hosts call `Scene::button_key(&KeyInput) -> Option<bool>` after an unconsumed edge. Continue other defaults on `None`, stop on `Some(false)`, and dispatch `Input::Activate` once on `Some(true)`. Buttons activate on Enter down or matching Space up. Focus loss and cancellation disarm Space.

The default focus ring follows keyboard focus visibility. Call `Scene::set_focus_ring(h, false)` when providing a custom visible indicator. This leaves focus, accessibility and `ControlState::focus_visible` intact.

Use `Scene::set_inset_outline(h, Some((width, ink)))` for an inward stroke above descendants. It follows panel corners and does not consume layout space. Pass `None` to restore the regular ring policy.

Pressing an already keyboard-focused control preserves focus visibility through release. Pressing a different control changes to pointer focus.

`Scene::hovered() -> Option<Handle>` returns the topmost eligible control under the current pointer within the live modal scope. Capture does not override hover. Hosts can walk their own ancestry once for ancestor styling.

For styling, `Scene::hovered_node()` includes non-interactive boxes in paint order. `Scene::pressed_node()` tracks the original primary press across movement until release, cancellation, loss of focus or removal. Both respect modal scope. The host can propagate these states up the element tree independently of control activation.

Disabled state affects input eligibility. Apply group opacity explicitly with `set_opacity`. With opacity 0.7 the reference border samples are #e9e9e9 over white for #e0e0e0, #3a3a3a over #292929 for #424242, and two distinct results for #3ff23f over black. A single solid fill or border premultiplies before quantization and yields #2ca92c. A combined fill and border flatten before group opacity and yield #2caa2c. The default ring uses the supplied accent even during capture. Hosts supply contrast palettes and any asymmetric focus decorations.

## Listener lifetime

Use `listen_key`, `listen_shortcut`, `listen_gesture`, `listen_contact`, `listen_touch_gesture`, `listen_drag_source` or `listen_drop` on a scene when a binding can disappear before its node. Each returns `Result<ListenerId, Error>`. The existing `on_*` methods still return `Result<(), Error>`. A node has one slot per kind, except shortcuts which have one slot per distinct `Shortcut`. Replacing a slot retires its previous token. Hosts needing several callbacks on one slot should dispatch them inside the registered callback.

```rust
let id = scene.listen_key(node, |_, key| key.pressed && key.key == "F1")?;
assert!(scene.unlisten(id));
assert!(!scene.unlisten(id));
```

Store the token with the binding. Dropping it does not unregister anything. Call `unlisten` outside input dispatch, queuing removals requested inside callbacks. A stale token, a deleted node or another scene returns false. Node removal cleans up registrations. `clear_shortcuts` still removes every chord on the specified node.

Raw mouse, pen and touch contacts use `listen_contact`. High-level pointer actions use `listen_gesture`. Removing a captured raw listener cancels its contacts. A touch recognizer sharing the stream can continue independently. Removing the recognizer clears its hold deadline and cancels claimed gestures. New handlers start with the next contact. Removing a claimed drag handler cancels the drag without a click. An active drop receiver gets one leave notification, and the next hit test can select an ancestor. Removing a drag source disarms pending starts and ends its active transfer.

## Default control actions

For key events, call `route_key` first. If unhandled, pass the edge to `button_key`. Dispatch `Input::Activate` only on `Some(true)`. Checkbox and radio controls activate on Space release. Apply updated state through `control`. A host can combine `Select(expanded)`, `Option(selected)`, `set_controls` and an anchored popup. The host chooses the active option and skips disabled entries. Select and editable combobox controls expose a listbox by default. Calling `set_has_popup(trigger, true)` explicitly declares a menu. Clearing the flag restores the default. Changing the controls relation alone leaves the popup type unchanged. Progress takes a finite positive maximum, clamps finite values to the range and uses `None` for an animated indeterminate indicator.

[Text editing and IME](editor.md) · [Popups, dialogs and tooltips](overlays.md) · [Accessibility and assistive technology](accessibility.md)
