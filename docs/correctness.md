# Correctness and interaction

Scene owns layout, scrolling and semantics. Paint consumes shared geometry and styles. Verify software and GPU separately. Hosts compute CSS values and map events. For each row in order, isolate the case, fix the engine, assert native behavior and compare the host.

| ID | Design and acceptance | Probe |
|---|---|---|
| CSS-43 | Bound each background to its local rectangle. Keep overflowing descendants and damage independent. | `text_bound.py` |
| CSS-31 | Resolve inherited visibility before output. Keep layout and allow visible descendants. Exclude hidden nodes from input and accessibility. | `validator.py --hint` |
| CSS-32 | Separate keyboard eligibility from painted area. Reject disabled, detached and display:none nodes. Never enlarge hit regions. | `relations.py --modal-focus` |
| CSS-33 | Expand the shadow outline before coverage. Preserve square corners and validate zero spread. | `shadows.py --spread` |
| CSS-37 | Use the same corner geometry for mixed and uniform radii. Compare all four orientations. | `text_corners.py` |
| CSS-21 | Route X and Y residuals independently. Separate propagation from host feedback. Keep the single-policy API. | `wheel_xy` |
| CSS-38 | Paint a text box below its border and glyphs. Change and clear without changing metrics. | `text_bound.py` |
| CSS-29 | Derive baseline from font metrics and line box. Validate opaque and translucent glyph composition separately. | `placeholder.py` |

Check initial state, mutation, restoration and partial redraw at 1, 1.25 and 2×. Retain references, pixel counts and peaks. Never tune to a fixture. Use L3 for uncertain impact and report hardware and fallback separately.
