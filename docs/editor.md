# Text editing and IME

[Documentation](README.md) · [简体中文](editor.zh-CN.md)

Mount `Scene::text_field` or `Scene::text_area` on a panel. Read committed text from `Scene::editor(h)`. Use `Scene::edit` to apply an editing command. Recreating the editor resets its history.

`Editor::display` substitutes the provisional string for the current selection. Preedit offsets are UTF-8 byte positions. Clearing a preedit, cancelling or leaving the field discards the provisional string. A nonempty commit replaces the selection as one undo step. The editor retains up to 100 undo states.

The desktop host enables the system IME for the focused field and supplies the physical caret area after layout and horizontal scrolling. The OS owns candidate selection. The renderer underlines the provisional string. AccessKit receives committed text. Arrow keys operate in logical order by extended grapheme cluster. Shift extends the selection. Home, End, Backspace, Delete and pointer dragging are supported. Use Ctrl (Command on macOS) with A/C/X/V/Z/Y or Shift+Z for editing. Clipboard writes use `clipboard-win` on Windows and `arboard` elsewhere. Failed cuts leave selected text intact.

## Text and form controls

The following capabilities use revision 1. The host owns navigation destinations, form submission, validation, group membership, and the bound value. The renderer accepts roles and styles directly.

| Capability | Scene operations | Contract |
| --- | --- | --- |
| `document-roles` | `control`, `button_key` | `Heading(1..=6)` and `Form` are passive landmarks or document structure. `Link` activates on Enter down. Both Space edges are consumed without activation. |
| `text-runs` | `set_text_runs` | Apply a list of `TextRun` values to a text leaf after setting its visual. The text is concatenated in order. An empty list restores uniform styling and retains the current text. |
| `editor-resize` | `text_area`, `set_resize`, `resized_size` | Multiline fields default to `ResizeMode::Both`. Alternatives are `None`, `Horizontal` and `Vertical`. Read the resolved logical border box after layout. Dragged axes survive layout updates. |
| `password` | `text_field`, `set_password` | Enable before first paint. The display masks graphemes, including preedit. Protected fields suppress clipboard export, snapshot values and accessible values. |
| `form-indicators` | `set_native_appearance`, `set_select_indicator`, `set_progress` | Register the role first. Checkbox, mixed checkbox, radio and progress indicators opt in on empty or panel visuals. A select chevron accepts an optional ink. |

The resize grip uses the lower right corner and preserves focus during a drag. Cursor changes and mirrored placement are outside this contract. Set `ResizeMode::None` on fixed fields. For opaque RGB panels with layout padding, `set_editor_subpixel` requests LCD rendering on Windows. Password masks request it automatically. Other surfaces retain grayscale rendering. Use `Editor::display_text` for presentation. Application accessors and undo history retain cleartext. Avoid exporting raw editor state or logging its contents.

Editors default to 16 logical pixels, weight 400 and a ten-unit horizontal inset. After mounting a field, use `Scene::set_editor_font(h, size, weight)` and `Scene::set_editor_layout_padding(h, true)` to use resolved layout padding plus borders, including explicit zero padding. `Scene::set_text_style` supplies font families, line height and physical alignment. Resolve logical start to `TextAlign::Right` in right-to-left layouts. Shaping determines glyph order. Single-line editors center the font box directly in the content area so odd leading does not shift the baseline. Multiline editors retain line-box positioning. Aligned editor glyphs use the fractional horizontal origin during rasterization.

Entering a single-line editor with Tab or Shift+Tab selects its committed text. Pointer presses position the caret. Direct focus requests and multiline editors retain their selection behavior.

Focused editors draw selected text in white over a translucent blue highlight. The highlight blends with the current surface, including a parent behind a transparent field. Focus loss hides the highlight without discarding the range.

The `field-state` capability exposes three independent properties:

- `Scene::set_editor_placeholder(h, Option<String>, Ink)` configures a hint. Read it with `Editor::placeholder()`. A hint disappears during preedit or while the value is nonempty. It never contributes to selection, the accessible value or text history.
- `Scene::set_editor_read_only(h, bool)` retains focus, selection and copying. `Editor::is_read_only()` lets hosts skip cut and paste before accessing the clipboard. Read-only mode cancels preedit and blocks edits, undo and redo without deleting history.
- `Scene::set_invalid(h, bool)` exposes validation state through `Scene::is_invalid(h)`. The host chooses styling. It does not imply a disabled or read-only control.

Snapshots expose `placeholder`, `read_only` and `invalid` independently. The desktop adapter forwards each property to AccessKit.

[Pointer, keyboard and focus](input.md) · [WebAssembly and browser input](web-settings.md) · [Accessibility and assistive technology](accessibility.md)

[Windowed multiline editing](editor-runtime.md)
