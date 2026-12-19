# Popups, dialogs and tooltips

[Documentation](README.md) · [简体中文](overlays.zh-CN.md)

`Scene::anchored_popup(owner, height, visual) -> Result<Handle, Error>` requires a rendered, enabled trigger. The modeless overlay follows its width, moves above it when necessary and stays out of normal flow. Option presses capture the option while retaining trigger focus. Trigger and option activations leave dismissal to the host. Outside presses dismiss and continue to the underlying target. Cancel restores trigger focus and blur clears focus. Use `active_popup()` to reconcile open state with the host. The host owns selection, pending values and commit policy.

## Anchored overlays and disclosure

- `anchored-overlay` revision 1 adds `scene.anchored_overlay(owner, width, height, gap, visual, modal, side)?`. Render the owner first. Width, height and nonnegative gap are logical pixels. The panel prefers below the owner, or right when `side` is true. It flips to the opposite side when that gives more space, clamps to the viewport and recovers its requested size on resize. The panel owns its subtree until dismissal. Use `set_overflow_visible(panel, true, true)` to allow a child shadow beyond the panel. The viewport still clips the overlay.
- Escape via `Input::Cancel` and explicit dismissal restore the saved focus when available. Tab closes an independent overlay and continues sequential navigation. A modeless outside press can move focus to another control. `focus_preserving_modality(h)?` resolves pending layout and transfers focus without converting a pointer opening into keyboard navigation. Ordinary key presses restore keyboard modality before key listeners run.
- `menu-roles` revision 1 adds `Menu`, `MenuItem`, `MenuItemCheckbox(bool)`, `MenuItemRadio(bool)` and `Separator`. Set `set_focusable_disabled(h, true)?` before disabling a command to retain focus and key routing. Disabled commands never emit an activation. Set the group’s sequential focus order with `set_tab_stop`.
- `disclosure` revision 1 adds `set_has_popup(trigger, true)?`, `set_expanded(trigger, Some(open))?` and `set_controls(trigger, Some(panel))?`. Read the state with `has_popup`, `expanded`, `controls` or the frame snapshot. Removing a target clears its relation. The application updates expanded state.
- `focus_preserving_modality(h)?` transfers the most recent input modality. Clicking an already keyboard-focused trigger can retain its own indicator while opening a pointer-focused menu.

## Nested overlays

- `nested-overlays` revision 1 uses the anchor's layout ancestry to identify the parent. Use `anchored_overlay(owner, width, height, gap, visual, false, true)?` for a modeless side menu. Placement prefers the right, flips left when necessary and clamps to the viewport.
- `popup_parent()` returns the enclosing overlay of the top anchor. `dismiss()` and `Input::Cancel` pop one level. `dismiss_chain()` returns the number of dismissed layers, stopping at a separate stack or an enclosing non-independent overlay. Removing an ancestor disposes descendants first.
- A pointer press can return to a parent item or leave the menu chain. Tab and Shift+Tab exit the chain and traverse relative to restored focus, wrapping within the window. The host updates expanded state and binds each trigger to its own mounted target with `set_controls`. Removing a target clears its relation.

## Dialogs and hints

`modal_layer(owner, visual)` covers the logical viewport and confines focus. The owner provides lifetime and fallback focus. Set dialog semantics with `Role::Dialog` and `set_aria_modal`. Use `dismiss()` to close the top popup and `dismiss_chain()` to close a contiguous chain.

`anchored_hint` has a separate root. Inspect it with `active_hint()`. `dismiss_hint()` preserves focus and capture. Use `on_hint_closed` for disposal notifications. Change placement or height on the existing root to keep child handles stable.

[Pointer, keyboard and focus](input.md) · [Accessibility and assistive technology](accessibility.md)
