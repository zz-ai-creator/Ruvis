# Accessibility and assistive technology

[Documentation](README.md) · [简体中文](accessibility.zh-CN.md)

## Semantic tree

Register controls with `Scene::control`. Keep the accessible name, value and role state in sync with the visual. A button label identifies the action. `set_aria_pressed` describes persistent toggle state independently of a pointer press. Use `set_accessibility_hidden` to exclude a decorative subtree while retaining its layout and painting. Use `Display::None` when it should leave layout and input as well.

Check `snapshot()` after rendering, then inspect the platform tree. The desktop adapter can expose standalone text leaves as labels. A semantic parent may already supply that name. Test keyboard focus and activation separately from reading the tree.

`Scene::set_accessible_value(h, Option<String>)` supplies a value independently of the label. `Scene::accessible_value(h)`, snapshots and AccessKit prefer committed editor text. `Scene::set_editor_color(h, Ink)` updates text and caret without resetting history. Editor panels use the same border and background as other panels.

## Windows focus delivery

Focus changes follow the focused node in the AccessKit tree. Some managed UI Automation clients need a window registration notification when they attach after the window appears. The Windows provider announces the availability of the child fragment once on first successful navigation from the root. A placeholder query, an empty tree or repeated traversal does not send a new notification.

## Composite controls and field descriptions

- `composite-roles` revision 1 maps `Role::Tab(selected)`, `Role::TabList`, `Role::RadioGroup`, `Role::ProgressBar` and `Role::CheckboxMixed` to native accessibility roles. Supply progress text with `set_accessible_value`. Containers and progress indicators have no activation or focus action. A tab follows button activation. A mixed checkbox activates on Space release.
- `tab-stop` revision 1 provides `scene.set_tab_stop(h, enabled)?`. Every interactive control starts in sequential order. To implement roving focus, enable one member, exclude its peers and call `scene.dispatch(Input::Focus(h))` when navigation moves. The application owns arrow-key policy and selection. An excluded member remains available to the pointer and explicit focus. Tab and Shift+Tab continue from its display position.
- `field-description` revision 1 adds `set_required(h, bool)?`, `required(h)`, `set_accessible_description(h, Option<String>)?` and `accessible_description(h)`. Snapshots and AccessKit expose description separately from name and value. Hosts resolve description references and implement validation.

[Pointer, keyboard and focus](input.md) · [Text editing and IME](editor.md)
