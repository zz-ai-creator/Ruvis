# Ruvis

Ruvis is a native UI engine project written in Rust. The first alpha provides
pixel geometry and damage tracking for partial redraws. It uses no heap
allocation, supports `no_std` and has no dependencies. Windowing, widgets and
rendering are outside the scope of this release.

[M9 engine architecture and delivery plan](docs/m9.md) · [简体中文](docs/m9.zh-CN.md)

## Track a moving element

Invalidate both the old and new bounds. At frame time, take the smallest
rectangle covering all visible changes. A single bounding box may overdraw
the gap between distant updates.

```rust
use ruvis::{Damage, Rect};

let mut damage = Damage::new(100, 80);
damage.invalidate(Rect::new(-5, 8, 15, 28).unwrap());
damage.invalidate(Rect::new(10, 8, 30, 28).unwrap());
assert_eq!(damage.take(), Rect::new(0, 8, 30, 28));
assert_eq!(damage.take(), None);
```

Coordinates are physical pixels. The origin is the top left. Right and bottom
edges are exclusive. After resizing, create a new tracker and invalidate the
whole surface before presenting.

## License

MIT
