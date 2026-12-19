# Contributing to Ruvis

Start from [Settings](README.md#run-settings) for a desktop issue, or [Browser Settings](docs/web-settings.md) for browser input and rendering. A useful issue includes the smallest scene that reproduces the problem, expected behavior, actual behavior, OS, scale, font and active renderer.

## Check a change

Run from the workspace root. The first pair checks the default core and the README example.

```sh
cargo check --locked -p ruvis --no-default-features
cargo test --locked -p ruvis --doc
cargo test --locked -p ruvis --features ui --tests
cargo test --locked -p ruvis --features desktop,gles --tests
cargo clippy --locked -p ruvis --features desktop,gles --lib -- -D warnings
```

For a snapshot without a window, run `cargo run --locked -p ruvis --features desktop --example settings -- --snapshot`. It writes `target/settings.png`.

Run `cargo run --locked -p ruvis --features desktop --example settings -- --smoke` with an interactive desktop. A worker wakes the window and changes one switch. The test verifies the damage and presentation region, the new track color and a subsequent 960 × 600 logical window. Direct fills can repaint without raster cache misses. For the offscreen regression at three scales, run `cargo test --locked -p ruvis --features desktop --example settings`.

Use the [platform probes](docs/platforms.md) for runtime checks. Hardware tests may require matching libraries and a display. Record skipped tests.

## Submit a change

Keep changes focused. Include a regression test and the commands used to run it. For rendering changes, attach a small reproducible comparison with the scale and renderer. For performance claims, include a [baseline](docs/profiling.md), workload, warm-up and sample counts. Keep generated output out of source control.

## Review CSS integration changes

Apply the [visual parity policy](docs/architecture.md#visual-parity-with-chrome). Include a library-independent reproduction, identify the responsible layer and show the generic regression test failing before the fix and passing afterward. Check that the original stylesheets, template tags and acceptance thresholds remain unchanged. Reject screenshot-specific branches and substitute effects.

Keep the six-library integration suite and browser comparisons. For each case report whether the stylesheet imports, whether the expected styles take effect and whether the rendered result matches. Mark checks that did not run as unverified. For unresolved differences, include the reproduction, observed result and any interface needed from the other repository.

The project uses the [MIT license](LICENSE). Preserve third-party notices when changing vendored code, fonts or runtime dependencies.
