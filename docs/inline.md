# Inline layout and advanced typography

Hosts provide computed values and logical nodes. Scene owns identity, focus and edit history. Only the temporary Taffy box tree and constraints change during layout. Restore logical ancestry before collection. Both measurement and painting use Parley.

## Implementation and checks

1. Key measurements by word spacing, word breaking and overflow wrapping. Compare long words and mixed scripts.
2. Apply family, background and decoration to byte ranges. Split fills across lines and check removal.
3. Share editor metrics across text, hints, selection and pointer placement. Keep undo history across style changes.
4. Flatten transparent layout wrappers temporarily. Check handle, ancestry, focus and selection across toggles.
5. Resolve isolated axes with empty contents before laying out descendants. Compare shrink-wrapped and fixed sizes.
6. Form horizontal lines from available space and expose line boxes.
7. Use parent font ascent, descent and leading for the strut. Check empty atomic boxes and baseline alignment.
8. Mix labels and independent controls. Verify hit testing, keyboard order and scaling across lines.

Run targeted, L3 and host checks. Track native results, template mapping and pixel comparisons separately.
