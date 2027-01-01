# Working on Ruvis

Read [the feature table](README.md#choose-a-feature) and [the integration contract](docs/integration.md) before changing public behavior. Use the source and tests for current behavior. Use [the architecture guide](docs/architecture.md) to trace a frame and [capability boundaries](docs/limitations.md) to identify unsupported configurations.

## Local Cargo builds

- From this repository root run `cargo ui-dev` for daily work (locked, incremental, no debug symbols). Use `cargo ui-debug` for full symbols in the separate `dev-debug` directory. Both keep debug assertions. The aliases build the desktop package. Keep the dependency-free default and feature-specific checks separate.
- Let Cargo validate its own fingerprints and lockfile. Never copy fingerprints or force reuse across feature sets. Workspace configuration is discovered from the working directory, so change to the project root before invoking Cargo. Explicit environment overrides still apply. Keep release and acceptance gates separate.

- Use standard Cargo commands from the workspace root. Optional local RuCache installations share dependency artifacts across worktrees of the same repository and isolate workspace builds by source fingerprint. Keep machine paths and cache setup outside the repository.
- Preserve explicit target directories, host provenance and isolated CI/release checks. A cache hit never replaces testing. With RuCache, use `RU_CACHE_TRACE=1` to inspect routing or `RU_CACHE=off` to bypass it.

## Apply the rendering policy

Follow the [rendering policy and migration plan](docs/rendering-policy.md) for UI work. Ruvis owns native APIs, scheduling, damage, input and resource lifetime. Reuse Taffy for supported layout and Skia for drawing. Try enabled Skia operations, composition and optional modules in order. When these meet the requirements, do not add a competing dependency or custom renderer.

For exceptions record the reproducer, alternatives, transitive cost, tests and retirement criteria. Preserve the dependency-free default core, feature boundaries and existing capabilities during migration. Verify local redraw against full redraw, account for retained pixels and report any fallback. Planned features must not be advertised as shipped.

## Locate the change

- `crates/ruvis/src/geometry.rs` owns physical rectangles and damage. Preserve the allocation-free, dependency-free default build and `no_std`.
- `crates/ruvis/src/ui.rs` and `ui/` own retained nodes, layout, input, editing, resource lifetime and painting. Keep application policies and framework syntax outside this layer.
- `crates/ruvis/src/desktop/` owns native events and presentation. Keep platform calls in the corresponding driver crates. The public engine crate forbids unsafe code.
- `crates/ruvis-skia/` owns the Skia Ganesh platform adapters. Native `skia-gpu` uses Vulkan 1.1 for offscreen surfaces and swapchain presentation. The browser host in `tools/settings/` uses Skia CPU. Keep the standalone `texture` protocol independent of platform backends. Ruvis has no shared texture importer.
- Use Skia FontMgr, Typeface and Paragraph for font matching, shaping and layout. Share the resulting metrics and glyphs across measurement, editing and drawing. Windows builds of Skia may use DirectWrite internally. Keep platform font APIs behind Skia.
- `crates/ruvis-surface-win/` isolates Windows-specific surface code. Preserve target guards.

## Preserve native input behavior

Keep input APIs independent of framework and component conventions. When changing dispatch or scheduling, test callback order, cancellation before native default actions, the state visible to callbacks, focus transitions and listener cleanup on node removal. Preserve existing acceptance thresholds.

## Investigate CSS integration differences

Follow the [visual parity policy](docs/architecture.md#visual-parity-with-chrome) during implementation, review and acceptance. Keep third-party CSS and template tags intact. Derive a separate library-independent reproduction before changing code. Ruvis owns native layout, text measurement, painting and input. For cross-repository gaps, record the reproduction, expected and actual behavior and required interface for the owning layer.

Never special-case a library, class, component, parameter value or combination to match a reference. Do not compensate with offsets, scaling, color adjustments or substitute effects. Add a generic regression test, retain the six-library and browser comparisons and report import, style application and visual parity independently. Preserve failing assertions and document unsupported cases.

## Maintain release branches

Follow the [release policy](CONTRIBUTING.md#release-branches). Keep changes for the current release synchronized between `main` and `release/X.Y`. Verify both remote refs and the annotated `vX.Y.Z` tag on release. Never rewrite a published tag.

## Verify the change

Run python tools/verify.py locally before pushing (L2 by default, L3 for unknown impact). Use --base origin/main for committed changes. Push after local checks and report hosted results as pending without waiting. Track failures to resolution. Only an explicitly authorized release may run in the background, pinned to a clean SHA with successful local L4 and all three push workflows on both branches. Follow the [verification levels](docs/verification.md). Use L0 for a core check, L1 for focused iteration and L2 for changed modules. Escalate uncertain impact to L3. Keep the complete feature matrix for integration and require L4 before release. Report skipped stages, ignored tests and actual backends. Never substitute a cached result for a test run.

1. Reproduce the issue with a minimal test in `crates/ruvis/tests/` or a focused unit test. Check old and new bounds after layout, scrolling and resize when relevant.
2. Run the matching commands in [CONTRIBUTING.md](CONTRIBUTING.md). Keep generated hosts, profiles, caches and test output under the ignored `target/` directory.
3. For visual changes, compare identical fixtures and scales. Keep exact assertions. Report differing pixels and channel maxima. Fix shared geometry or sampling without adding control-specific offsets or colors.
4. Report actual renderer, target, and what ran. Separate compilation, window presentation and pixel validation. A fallback does not count as a successful hardware run.
5. Update public Rust docs, relevant guides and capability revisions when contracts change. Preserve unrelated work and inspect the staged diff for artifacts and private paths.

For [Skia GPU verification](docs/skia-gpu.md), distinguish offscreen readback, window presentation and a desktop capture. Keep `RUVIS_ALLOW_SOFTWARE_VULKAN=1` confined to software-driver diagnostics. Preserve historical ANGLE measurements with their original renderer and revision.
