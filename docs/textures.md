# Texture slot ownership and synchronization

[Documentation](README.md) · [简体中文](textures.zh-CN.md)

## Texture consumer protocol v1

The optional `texture` feature exposes `ruvis::texture` independently of UI, graphics backends and platform importers. The caller registers resources and validates producer sequence numbers before handoff. Create one `Consumer` per source generation on the rendering thread. Each of three slots can hold one accepted lease. Rejected leases remain the caller's responsibility.

Pass `copy = true` only for the newest visible frame. A newer accepted sequence demotes earlier pending copies, even when the newer frame is hidden. Recycle displaced work with `copy = false`. Call `supersede` when visibility changes without a new submission. Each `poll` tries each outstanding slot once without waiting. Schedule a later poll when it returns true. The attempt limit includes the first try. A host enforcing a wall-clock deadline should close the generation on expiry.

A successful acquire requires a release, even when skipping or when copying fails. `Copied` means the private copy was submitted and the shared slot was released. `Superseded` means release without copying. Both require the producer to acquire ownership again before writing. `Retired` forbids reuse in this generation. Call `close` on teardown or device loss to account for every remaining lease before discarding the consumer. Device loss must also invalidate backend resources. A new registration requires a fresh generation.

Run `cargo test -p ruvis --no-default-features --features texture --test texture` for mock synchronization and accounting.

## Scene integration

The caller supplies `SyncBackend` and manages resources, scheduling and synchronization. Ruvis has no shared texture importer or scene binding for `Consumer`. Submit external pixels as straight-alpha RGBA8 to a bitmap surface. On Windows, use a native child window for independent presentation.

[External windows and bitmap surfaces](surfaces.md) · [Skia GPU](skia-gpu.md)
