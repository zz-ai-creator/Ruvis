# Verification

Run Python 3.11+ from the repository root. Use a writable, ignored target directory per worktree. Keep the Cargo download cache separate from build outputs. Install the Rust components rustfmt and Clippy. L4 also requires an interactive desktop, wasm32-unknown-unknown for the core probe and [Emscripten setup](web-settings.md) with wasm32-unknown-emscripten for Skia UI examples.

| Level | Command | Scope |
| --- | --- | --- |
| L0 | `python tools/verify.py L0` | Dependency-free core compilation |
| L1 | `python tools/verify.py L1 --module input` | Core, all-feature library tests and selected integration suites |
| L2 | `python tools/verify.py L2 --base origin/main` | Union of affected suites plus individual Cargo profiles |
| L3 | `python tools/verify.py L3` | Workspace, UI, desktop `skia-gpu`, Settings, lint, doctests and all [independent feature profiles](../tools/feature_matrix.py) |
| L4 | `python tools/verify.py L4` | L3, desktop smoke and native and Emscripten API docs locally. Also require hosted platform and API documentation checks on the same revision. |

Pass `--plan` to inspect commands without executing them. Repeat `--module` for layout, input, text, drawing or backend. Explicit modules override automatic selection and are for iteration only. With no override, L1 and L2 inspect tracked changes against the base and untracked non-ignored files. Unknown paths, an unavailable base or no detected changes select L3. The planner maps files conservatively and does not prove independence. Shared changes require full integration before release. Run `python tools/test_verify.py` to check selection and invalidation.

Each run creates `target/verification/<timestamp>/report.json` and per-stage logs. Inspect return codes, skipped stages and ignored test lines. A stage without tests may be a build. Counts include each configuration independently. The same named test can exercise different cfg branches. Compare a second identical invocation with `--compare <previous-report.json>` to record per-stage time differences. The comparison rejects mismatched fingerprints, missing stages, failed references and changed test names or outcomes. It reruns all selected commands. Keep cold and warm runs separate. Use repeated measurements on an idle machine before treating timing changes as trends.

## Automation and isolation

Engine regression runs L3 for every push, pull request, manual and weekly run. Platform and rustdoc jobs still run independently. Superseded development runs may be cancelled. Release runs keep unique concurrency groups. Each desktop host OS checks the minimal core once. A locked build of the platform probe covers compilation and linking. The Linux Lavapipe build changes the probe environment and remains separate. See [platforms](platforms.md) for actual backend requirements. Browser Skia CPU, software Vulkan and dedicated hardware have distinct evidence requirements. Run Hardware rendering on the dedicated runner for GPU acceptance.

For [Skia GPU](skia-gpu.md), retain the offscreen and window logs from `platform_probe` and verify both with `tools/gpu_probe.py`. The window probe reads the retained image. Record a separate client-area capture for compositor validation. Only set `RUVIS_ALLOW_SOFTWARE_VULKAN=1` in a software-driver diagnostic. Keep historical ANGLE times and hashes under their original backend. A new Vulkan run needs its own evidence.

Use the same compiled host within one configuration. The Settings browser suite shares the browser and creates isolated pages. Reuse compiled window and font fixtures while keeping separate process launches for cold startup, close, resource destruction and GPU context loss. Never reuse a live scene, font registry or graphics context across those boundaries. The native probe and its window invocation remain separate.

Hosted dependency caches are partitioned by runner, toolchain, job, backend, manifest, lockfile, source and configuration. Cargo validates restored inputs. No test outcome is cached. Use separate build directories across worktrees to avoid locks and stale generated hosts. A shared download cache is sufficient for now. To reproduce the build comparison run `python tools/verify_bench.py` with dependencies already fetched. It writes two fresh targets under `target/verify-bench`, measures check/build versus build with identical desktop settings, repeats both warm, and verifies the same contract and media tests.

Visual references remain freshly sampled. Before enabling reuse require the exact fixture, assets, fonts, browser build, OS, GPU and driver, backend, scale, viewport, locale, theme and sampling method. Unknown or changed inputs require recapture. Keep stability repeats and raw pixel assertions even on a cache hit. The build fingerprint alone cannot authorize image reuse.

## Asynchronous verification and release

Run `python tools/verify.py` for unstaged, staged and new files against HEAD.
It defaults to L2. For an already committed branch use `--base origin/main`
before pushing. Unknown scope still selects L3. Inspect the plan with `--plan`.
Continue development after local success and push. Report CI as pending until
the checks on that revision finish. A green tracking workflow never replaces
a failed source run.

On main and release pushes the failure tracker links failed jobs and records
the SHA, attempt and outcome in the Actions summary. It retries failed jobs
only for confirmed hosted runner allocation failures, up to five retries.
Investigate all other failures from the linked logs. Revalidate fixes on a
new revision. Hardware acceptance remains independent.

For each authorized release create a detached worktree at the release SHA.
Record L4 results, the six push run IDs (Engine regression, Release platforms,
API documentation on both branches) and the dependency order. Schedule a
local Codex condition watch with access to that worktree and local Cargo
credentials. The computer must be available. Never put tokens in the prompt.
Check the SHA, branch, event and success of every run and ancestry on both
remote branches. A missing, skipped, queued or failed check blocks publication.
Use `cargo publish --locked -p PACKAGE` in dependency order. Check each
registry archive against the index checksum, packaged revision and license
before continuing. Resume only from matching existing packages. Push an
annotated version tag at the pinned commit and verify its peeled remote SHA.
Check each versioned docs.rs build and API page, report results and stop the
watch. A docs failure requires investigation without moving the tag or
republishing the version. Ordinary pushes cannot initiate publication.

## Download a push build

Open **Release platforms → Artifacts** for a push to main or a release
branch. Each successful desktop job (Windows, Linux, macOS) and the browser
job saves its tested debug `platform_probe` for 30 days. A single artifact
does not certify other jobs. No GitHub Release or per-build tag is created.

For example, `Ruvis-0.2.5.123-x86_64-pc-windows-msvc-0123456789ab-r2`
identifies workflow run number 123, attempt 2. The number increases across
branches and versions within this workflow and may have gaps. It does not
change the Cargo version or executable resources. A partial retry can leave
artifacts from different attempts. Check the full revision in `build.json`.

After extracting the Actions ZIP, check `SHA256SUMS` against the payload.
Run `platform_probe.exe` on Windows or extract `platform_probe.tar.gz`
and run `./platform_probe` on Unix. Add `--window` for the window test.
Open `probe.html` for the embedded browser fixture. The separate WASM is
also included. Native probes use software rendering. The browser probe checks
Canvas 2D pixel output. See `renderer.log` for actual results. These
artifacts do not bundle Chrome, Vulkan drivers or a Rust SDK.
