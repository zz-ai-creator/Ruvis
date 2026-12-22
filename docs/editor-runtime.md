# Editor runtime and viewport layout

Keep the committed UTF-8 model authoritative. Derive a display slice and visible layout without changing document content. The opt-in window contract must preserve global byte positions and selection direction.

## Implementation and verification

1. Share text boundary checks and shaping primitives between labels, authoring documents and fields.
2. Borrow ordinary content. Materialize only the viewport around composition when possible. Keep protected content masked.
3. Index line breaks and invalidate changed ranges. Test replacement, undo and reset.
4. Select a multiline window with overscan. Compare positions and pixels to complete layout.
5. For long paragraphs, restart only at safe measured line boundaries. Preserve grapheme clusters and retain context when a split cannot be proven safe.
6. Use global offsets for selection, IME, pointer hits and accessibility. Verify offscreen jumps and reverse selection.
7. Reuse GPU command storage and respect damage clipping. Keep the existing selection compositing contract.
8. Measure 100k and 1M lines, long paragraphs and repeated edits separately from renderer submission. Compare software, both adapters and WebGL2. Coordinate host checks with Ruvue without weakening tests.
