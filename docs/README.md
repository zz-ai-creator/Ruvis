# Ruvis documentation

[Project overview](../README.md) · [简体中文](README.zh-CN.md)

## Start here

| Goal | Guide |
| --- | --- |
| Open a native window or run offscreen | [Settings and trace](../README.md#run-settings) |
| Run in a browser and test text input | [WebAssembly Settings](web-settings.md) |
| Embed a scene, route input or present external frames | [Integration contract](integration.md) |
| Choose layout, text and paint behavior | [Style API](style-api.md) · [Capability matrix](style-capabilities.md) |
| Check a renderer and its runtime dependencies | [Platform probes](platforms.md) · [Windows ANGLE](gles.md) |
| Measure rendering and presentation | [Software and desktop workloads](baseline.md) · [Measurement protocol](measurements.md) · [Texture comparison](../tools/texture-bench/README.md) |
| Change the engine | [Contributing](../CONTRIBUTING.md) · [Agent guide](../AGENTS.md) |

## How a frame reaches the screen

A host updates retained nodes through [Scene](../crates/ruvis/src/ui.rs). Layout resolves logical bounds. Rendering maps changes to physical damage, prepares glyphs and images, and repaints affected regions. A desktop window or browser canvas presents the result. The [capability list](../crates/ruvis/src/ui/contract.rs) describes the compiled scene interface. Runtime device availability is checked separately.

## Design history

[M9 foundations](m9.md) · [M9 performance work](performance.md) · [M10 desktop infrastructure](m10.md)

These records describe milestones. Use the guides above for current features and deployment.
