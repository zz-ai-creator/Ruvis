# D3D11 transport comparison

Use a Windows desktop with an ANGLE D3D11 deployment and a current hardware adapter LUID in decimal. The independent benchmark uses a single producer slot with a GPU-generated full-frame pattern. The client area is fixed at 960 × 540 physical pixels. The selected source is 1920 × 1080 or 3840 × 2160. Both modes present through the same ANGLE renderer.

Build with `cargo build --release --manifest-path tools/texture-bench/Cargo.toml`. Put the ANGLE DLLs beside the resulting executable. Run from a writable scratch directory.

```powershell
# Set $exe to the absolute path of paired.exe and $adapter to the decimal LUID.
foreach ($width in 1920, 3840) {
    foreach ($mode in 1, 2) {
        & $exe $adapter $width $mode 0
        if ($LASTEXITCODE) { throw "Validation failed" }
    }
    foreach ($frame in 1, 2) {
        $a = Get-FileHash "$adapter-$width-false-$frame.raw"
        $b = Get-FileHash "$adapter-$width-true-$frame.raw"
        if ($a.Hash -ne $b.Hash) { throw "Different viewport pixels" }
    }
    foreach ($round in 1..5) {
        $order = if ($round % 2) { 1, 2 } else { 2, 1 }
        foreach ($mode in $order) {
            & $exe $adapter $width $mode 100 *> "$adapter-$width-$mode-$round.log"
            if ($LASTEXITCODE) { throw "Presentation failed" }
        }
    }
}
```

Mode 1 copies the full source to staging, maps it, converts the CPU frame and uploads the fitted viewport. Mode 2 submits one full-source GPU copy to private storage. A sample count of zero requests two validation frames with diagnostic readback. Positive counts disable validation readback and discard 20 warm-up frames.

Raw samples are milliseconds from producer handoff to the host callback immediately after presentation and host bookkeeping. They do not measure scan-out. The CPU total combines process user and kernel time. GPU time sums per-process D3DKMT node running times on the selected adapter. Both counters use 100 ns units and include producer work during the sampling interval. Overlapping GPU engines may accumulate concurrently. Copy sizes are logical payload bytes per frame, excluding driver memory traffic. Presentation counts measure sequential submissions and returns, not asynchronous queue pressure or compositor drops.

For resource trends, run a large sample count and collect private bytes, working set and handle count against the reported process ID for at least ten minutes. Keep resource tracking separate from paired timing runs.
