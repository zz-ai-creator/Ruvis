# Contributing to Ruvis

Start from [Settings](README.md#run-settings) for a desktop issue, or [Browser Settings](docs/web-settings.md) for browser input and rendering. A useful issue includes the smallest scene that reproduces the problem, expected behavior, actual behavior, OS, scale, font and active renderer.

## Review rendering and dependencies

Apply the [rendering policy](docs/rendering-policy.md) before adding a drawing path, library or feature. Prefer Taffy for layout and Skia for drawing. Include the unmet requirement, attempted Skia operations and optional modules, direct and transitive costs, verification results and retirement criteria for any exception. Describe ownership, invalidation and reclamation for each new pixel store. Preserve the default core and verify existing capabilities before removing an implementation.

## Check a change

See [verification](docs/verification.md) for L0 to L4 commands, module selection, the full matrix and timing comparisons. The individual commands below are available for troubleshooting.

Run from the workspace root. The first pair checks the default core and the README example.

```sh
cargo check --locked -p ruvis --no-default-features
cargo test --locked -p ruvis --doc
cargo test --locked -p ruvis --features ui --tests
cargo test --locked -p ruvis --features skia-gpu --tests
cargo clippy --locked -p ruvis --features skia-gpu --lib -- -D warnings
```

For a snapshot without a window, run `cargo run --locked -p ruvis --features desktop --example settings -- --snapshot`. It writes `target/settings.png`.

Run `cargo run --locked -p ruvis --features desktop --example settings -- --smoke` with an interactive desktop. A worker wakes the window and changes one switch. The test verifies the damage and presentation region, the new track color and a subsequent 960 × 600 logical window. Direct fills can repaint without raster cache misses. For the offscreen regression at three scales, run `cargo test --locked -p ruvis --features desktop --example settings`.

Use the [platform probes](docs/platforms.md) to verify [Skia Ganesh on Vulkan 1.1](docs/skia-gpu.md). Exercise offscreen and window modes separately, then inspect the actual renderer, fallback and readback counts. Run `cargo run --locked -p ruvis --features skia-gpu --example grid -- --skia-gpu` for interactive checks. Keep `RUVIS_ALLOW_SOFTWARE_VULKAN=1` confined to CPU driver diagnostics. Report skipped tests, hardware results and [browser Skia CPU checks](docs/web-settings.md) separately. Preserve existing ANGLE measurements as historical evidence.

## Release branches

Create `release/X.Y` from the tested `main` commit for each new minor line. For example, `release/0.2` starts at the 0.2.0 release and carries 0.2.x maintenance. Keep older lines for traceability.

Apply changes for the active line to both branches. Fast-forward to the same commit when possible. After divergence, port applicable fixes with their tests and record the source commit. Keep next-line features on `main`. Run regression checks on each distinct tree and verify both remote tips. Do not force-push.

Create an annotated `vX.Y.Z` tag on the exact release commit for the initial release and every patch. Check the tag target against the packaged revision. Publish dependencies before dependents, verify the registry versions and documentation builds, and never move a published tag.

## Submit a change

Keep changes focused. Include a regression test and the commands used to run it. For rendering changes, attach a small reproducible comparison with the scale and renderer. For performance claims, include a [baseline](docs/profiling.md), workload, warm-up and sample counts. Keep generated output out of source control.

## Review CSS integration changes

Apply the [visual parity policy](docs/architecture.md#visual-parity-with-chrome). Include a library-independent reproduction, identify the responsible layer and show the generic regression test failing before the fix and passing afterward. Check that the original stylesheets, template tags and acceptance thresholds remain unchanged. Reject screenshot-specific branches and substitute effects.

Keep the six-library integration suite and browser comparisons. For each case report whether the stylesheet imports, whether the expected styles take effect and whether the rendered result matches. Mark checks that did not run as unverified. For unresolved differences, include the reproduction, observed result and any interface needed from the other repository.

The project uses the [MITNC-1.0 license](LICENSE). Preserve third-party notices when changing vendored code, fonts or runtime dependencies.
