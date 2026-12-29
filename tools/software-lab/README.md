# Ruvis software laboratory

## Windows desktop comparison

The current desktop Scene uses Skia for UI painting. The baseline revision
`0310602f` already includes a Skia fast path. Build the baseline with
`retained` and this candidate with `skia-bundle`. Keep distinct build receipts
in `before` and `after` under a fresh ignored output directory. Use identical
Ruvue and Rufluent inputs. Copy the same two Slint executables into both
application directories and keep their original build receipts.
See the [migration record](../../docs/skia-migration.zh-CN.md) for actual measurements.

For Fluent samples, `build_metrics.py` redirects a sibling Ruvue checkout's
vendored Ruvis dependency to the worktree under test. A direct Cargo
invocation also needs that override when the vendor directory exists.
From the Ruvis root, check both sample graphs with the same arguments.

~~~powershell
$vendor = (Resolve-Path ../Ruvue/vendor/ruvis/crates/ruvis).Path
$local = (Resolve-Path crates/ruvis).Path.Replace('\', '/')
$patch = 'patch."' + ([Uri]$vendor).AbsoluteUri + '".ruvis.path="' + $local + '"'
foreach ($sample in 'fluent-lab', 'fluent-list') {
    cargo tree --offline --locked --manifest-path "tools/$sample/Cargo.toml" --config $patch -p ruvis --depth 0
}
~~~

Use a 125% Windows desktop with at least 1400 × 1000 usable pixels. The
scripts move the pointer and activate windows. Keep the desktop unobstructed
and close any competing test or build tasks before timing. From the root,
after preparing the six executables per version in each `apps` directory:

~~~powershell
$root = 'target/desktop-replay'
foreach ($version in 'before', 'after') {
    foreach ($stage in 'verify', 'timing', 'memory') {
        ./tools/software-lab/desktop_compare.ps1 -Root $root -Version $version -Stage $stage
    }
}
python -B -X utf8 tools/software-lab/compare_versions.py $root
~~~

`results.html` includes a split view and absolute visual difference mode.
The numeric image metrics use the unscaled screenshots. Independent memory
runs include minimization and restore. The comparison checks build and sample
hashes, sample counts and full repaint and window-lifecycle results before
writing the report.

## Historical selective rendering experiment

The following baseline, hybrid and full descriptions apply to the earlier
selective renderer only. Building these feature names at the current revision
cannot reproduce those binaries. Use the corresponding source revision.
Build with PowerShell from the Ruvis repository root using:

```powershell
./tools/software-lab/build.ps1
Set-Location target/abc
python -B ../../tools/software-lab/bench.py check
python -B ../../tools/software-lab/bench.py 1
python -B ../../tools/software-lab/bench.py 2
python -B ../../tools/software-lab/bench.py report
```

Use Windows at 125% scaling on a 1050 × 800 or larger available client area. The harness uses psutil, Pillow and NumPy for measurement and raw-frame analysis. Applications do not require Python. Interactive examples are `./baseline.exe`, `./hybrid.exe cards` and `./full.exe cards`. Close the interactive windows before measuring.

The baseline uses the default desktop software renderer. The hybrid build opts into skia-cpu. It draws supported panels, solid and two-stop opaque linear fills, uniform rounded corners, simple opaque box shadows and Gaussian filtering using Skia raster operations. It retains the original font engine. The full build adds skia-glyphs on Windows for plain labels. It sends the original shaped glyph IDs, collection face index, sizes and positions to Skia with grayscale anti-aliasing. Skia receives a shared owner for font data. No GPU surface is created. The raster harness uses the default Skia CPU feature set.

These features are experimental and off by default. The applications select Skia with Scene::set_skia_renderer(true) after construction. Linking support alone leaves unmodified scenes and fallback frames on the reference software renderer. The host continues to schedule damage, clips and groups, own pixels, restore XRGB padding and present through softbuffer. This is a selective raster migration. Rich text, editors, unsupported decorations, transformed elements, arbitrary paths and some filter paths continue to use existing code. Do not assume production text parity, variable font axis parity or GPU support. Surface wrapping per draw, conversion of the unused alpha byte and uncached glyph run assembly are included. The experiment measures this integration, not a theoretical lower bound on Skia.

The original 240-row UI Lab uses fixed absolute labels with 12 visible rows. Scroll rotates model rows. The second scene updates nine gradient cards with 162 moving level bars, CJK and Latin labels, shadows, translucent overlays and three backdrop blurs. Both use the same event driver and a deterministic sequence. The driver waits for presentation feedback, targets 60 updates/s and never intentionally skips a step. Only the first presented frame of each new sequence enters the frame statistics. CPU time includes handling and extra redraws. Each fresh process executes 240 updates after 900 ms idle. The first 30 are excluded from frame statistics. OS process CPU and memory use a separate wall-clock sample window. Approximate frequency uses 50 ms process polling. The first draw excludes startup before drawing begins.

Run sequentially in both orders. The report requires all sequence numbers, exact dimensions, Skia hit counters and zero observed concurrent compiler samples. The response time ends at host present return, not scanout. Frame capture reads the last XRGB client buffer after timing. Raw captures are compared over RGB channels. Repeated-run equality and cross-variant error are separate metrics.

## Retained scene and cross-framework comparison

Use a Windows host at 125% DPI with at least 1400 × 1000 usable pixels. Follow the **Windows retained comparison** instructions below to build and test all six executables. The full component applications use local Ruvue and Rufluent sources and Ruvue's Rust engine. The standalone Slint applications enable Winit with Skia software. Earlier results with FemtoVG/wgpu linked are archived separately and cannot be used for the current executable size comparison.

Run each command only if its predecessor succeeded. The harness moves the pointer on its own test windows and restores the original position. Keep the desktop unobscured. The ordinary UI Lab has 240 model rows and 12 visible rows. Scroll is a one-row model change. The larger dashboard has 16 gradient cards, 384 static bars, 16 shadows, 16 blurred glass panels and 48 data labels. Batch edits update positions, opacity labels and the presentation marker. This is not a continuous animation of every bar.

Each direction uses a new process, ten warmup clicks and 120 measured interactions per case. The timer starts before button down, includes a 4 ms hold and stops at an expected pixel change in the client area. It measures end-to-end interaction including scheduling and polling. It cannot measure physical panel latency or uncapped frame rate. Compare the renderer timings in the Ruvis logs separately. The raw first-marker value includes a minimum 85 ms launch grace period and possible window activation retries. Exclude it from startup comparisons. The machine CPU percentage is divided by the logical processor count. The report pools the 240 latency observations and gives equal weight to both runs for other metrics. The HTML compares actual captured windows. Different widgets and text metrics can produce visible differences even when state agrees. The separate verification mode compares cached and uncached Ruvis raw pixels, including the final XRGB padding byte.


## Optional Vaymuu integration

`prepare_editor.py` creates a disposable copy under the ignored `target/editor` directory. It requires the sibling Vaymuu native Rust editor, its shared scene implementation, the local Ruvue and Rufluent sources, and an existing directory with the test images `forest.png` and `wings.png`. Run on a 125% Windows desktop. The independent copy retains the original template and scene logic. The test adapter uses the bitmap surface. A failure to locate the expected synchronization hook must fail the trial.

```powershell
python -B tools/software-lab/prepare_editor.py $assets
$env:CARGO_TARGET_DIR = (Resolve-Path target).Path
cargo build --release --offline --manifest-path target/editor/app/Cargo.toml
cargo test --release --offline --locked --manifest-path target/editor/app/Cargo.toml
Copy-Item target/release/vaymuu-rust-editor.exe target/editor/editor.exe
Copy-Item target/release/icudtl.dat target/editor/icudtl.dat
Set-Location target/editor
python -B editor_check.py
```

The check uses the copy's own window, saves an independent document and compares the stage area after editing, reloading, toggling an overlay and remounting. It requires no fallback on this fixture.


## Windows retained comparison

See [measurements and coverage](../../docs/skia-validation.zh-CN.md) for the measured application versions and outstanding gaps. Use the confirmed pointer-driven samples in summary.json to compare post-input memory. Memory-only window messages do not guarantee that a widget has updated.

Build the six applications in separate, empty per-stack targets. Use local sibling
checkouts of Ruvue and Rufluent, a populated Cargo registry cache and matching
Skia archives. Keep the optional probes outside the CPU build. The build helper
refuses to reuse a cold directory. The second application in each stack shares
dependencies with the first. The forced recompile changes only the final crate
flags. It does not measure a framework rebuild.

~~~powershell
python -B tools/software-lab/build_metrics.py target/compare pure fluent slint
Set-Location target/compare/apps
$env:LAB_MINIMIZE="1"
python -B ../../../tools/software-lab/memory.py first list rulist slintlist pure fluent slint
python -B ../../../tools/software-lab/memory.py second slint fluent pure slintlist rulist list
Remove-Item Env:LAB_MINIMIZE
python -B ../../../tools/software-lab/report_memory.py
python -B ../../../tools/software-lab/window_validation.py
python -B ../../../tools/software-lab/matrix.py verify
python -B ../../../tools/software-lab/matrix.py fwd
python -B ../../../tools/software-lab/matrix.py rev
python -B ../../../tools/software-lab/report.py
~~~

Use an unobstructed desktop at 125% and keep the cursor free during the two input
runs. The scripts check marker changes, bounds, hashes, repeated screenshots and
unrelated compiler processes. They do not time scan-out. The 4 ms held mouse
press and the polling delay are included. The cache verification pass requests
an owned frame for readback. The timed builds present directly. Use LAB_OWNED=1
for a same-executable control. The minimized sample follows a 500 ms wait and does not
simulate a system pressure event. The pressure tests explicitly call the trim API.

Optional checks from the repository root, with the appropriate Skia archive
for each feature combination:

~~~powershell
cargo test --locked --release --manifest-path tools/software-lab/Cargo.toml --features retained --test retained
cargo run --release --manifest-path tools/software-lab/text/Cargo.toml --bin text-coverage
cargo run --release --manifest-path tools/software-lab/text/Cargo.toml --bin text-coverage --features paragraph
cargo run --release --manifest-path tools/software-lab/text/Cargo.toml --bin webp
cargo run --release --manifest-path tools/software-lab/text/Cargo.toml --bin webp --features webp-probe
~~~

Paragraph includes its ICU data. Its timing
compares distinct public operations and must not be interpreted as a drop-in
replacement for editable text. The optional WebP trial uses the vendor's Windows
archive including SVG, Vulkan and ICU. That size delta cannot be isolated to WebP.
