# Scrolling and virtual lists

[Documentation](README.md) · [简体中文](lists.zh-CN.md)

- `scroll_area` accepts an explicit logical content height. Children move within the clipped viewport. Wheel input bubbles to ancestors at the limit. Register `Role::ScrollArea` to enable keyboard scrolling.
- `virtual_list` owns the children of an empty, fixed-size viewport. Its provider creates a visual for a logical index. The pool holds at most the visible height divided by row height, rounded up, plus one. A slot handle identifies a recycled visual, never a record. Use `update_rows` after sorting. Use this provider for fixed-height vertical lists.

## Variable heights

Use `keyed_list` on an empty viewport without another scrolling provider. Each entry is a unique `u64` key and a logical height between 1 and 1,000,000 inclusive. The mount callback receives the scene, a row root and its key. Populate that root with children. Keep persistent state in the model because rows outside the active range can be released.

`update_keyed` replaces the sequence and adjusts the offset by the change in the top row’s starting position when its key survives. Inserting a 32-unit row before a visible key therefore moves its scroll offset by 32 before clamping. Query `keyed_row` for a mounted row. Use `reorder_children` only for a complete permutation of ordinary siblings.

## Direct navigation

Use `Scene::scroll_to_index(viewport, index, align)` for either list type. Indices start at zero and refer to the latest accepted ordering. Use `Scene::scroll_to_key(viewport, key, align)` for stable `u64` identities in a keyed list. The key index uses additional storage proportional to the row count for expected constant-time lookup. Neither call walks or mounts intervening rows.

```rust
use ruvis::ui::ListAlign;

scene.scroll_to_key(viewport, key, ListAlign::Nearest)?;
scene.render()?;
let mounted = scene.keyed_row(viewport, key);
```

`Start`, `Center` and `End` align the row to the last measured viewport in logical units, clamped at both ends. `Nearest` minimizes movement. A row taller than the viewport stays in place if it already covers the view. Positioning interrupts a running scroll animation. It does not move keyboard focus.

The result is `Result<bool, Error>`. True indicates an offset change or a new queued request. False means no movement or an identical pending request. With no positive viewport height, only the latest request is kept until layout. A key follows reorders and expires if removed. A direct `scroll_to` supersedes a pending request. Missing keys, out-of-range indices and incompatible viewports return `Error::Invalid` without interrupting an existing scroll. A stale handle returns `Error::Stale`.

Read the mounted rows after the next rendered frame. The recycled pool can include an extra row. Check `Draw.clip` when testing visibility.

## Scroll by one row

This viewport shows three 32-unit rows. Scrolling by 32 replaces the first white row with the first gray row. The provider receives the logical index.

```rust
use ruvis::ui::{taffy::prelude::*, Ink, Scene, Visual};

fn main() {
    let mut scene = Scene::new(200, 96, 1.).unwrap();
    let viewport = scene.append(scene.root(), Style {
        size: Size { width: length(200.), height: length(96.) },
        ..Default::default()
    }, Visual::Empty).unwrap();
    scene.virtual_list(viewport, 100_000, 32., |index| {
        let rgb = if index % 2 == 0 { 0xffffff } else { 0xeeeeee };
        Visual::Panel(Ink::Rgb(rgb), 0.)
    }).unwrap();
    scene.render().unwrap();
    assert!(scene.scroll_to(viewport, 32.).unwrap());
    scene.render().unwrap();
    assert_eq!(scene.pixels()[0] & 0xffffff, 0xeeeeee);
}
```

[Layout, sizing and overflow](layout.md) · [Pointer, keyboard and focus](input.md)
