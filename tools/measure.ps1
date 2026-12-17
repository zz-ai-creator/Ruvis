# Run from the workspace root on a Windows desktop.
param([ValidateRange(1, 50)][int]$Runs = 5, [ValidateRange(1000, 60000)][int]$IdleMs = 2500)
$ErrorActionPreference = "Stop"
cargo build --locked --release --features desktop --example settings
if ($LASTEXITCODE) { throw "Release build failed" }
$metadata = cargo metadata --locked --format-version 1 --no-deps | ConvertFrom-Json
$exe = Join-Path $metadata.target_directory "release/examples/settings.exe"
Write-Output "binary_bytes=$((Get-Item -LiteralPath $exe).Length)"
for ($i = 1; $i -le $Runs; $i++) {
    foreach ($mode in @("--empty", "--measure")) {
        $info = [System.Diagnostics.ProcessStartInfo]::new($exe, "$mode $($IdleMs + 1000)")
        $info.UseShellExecute = $false
        $info.CreateNoWindow = $true
        $info.RedirectStandardOutput = $true
        $p = [System.Diagnostics.Process]::Start($info)
        try {
            $ready = $p.StandardOutput.ReadLineAsync()
            if (!$ready.Wait(15000) -or $ready.Result -notmatch '^ready ') { throw "Missing first frame" }
            Write-Output "run=$i mode=$mode $($ready.Result)"
            Start-Sleep -Milliseconds 300
            $p.Refresh()
            $cpu = $p.TotalProcessorTime
            $timer = [System.Diagnostics.Stopwatch]::StartNew()
            Start-Sleep -Milliseconds $IdleMs
            $p.Refresh()
            $used = ($p.TotalProcessorTime - $cpu).TotalMilliseconds
            $elapsed = $timer.Elapsed.TotalMilliseconds
            if ($elapsed -gt ($IdleMs + 500)) { throw "Idle sampling interval overran" }
            $percent = [math]::Round(100 * $used / $elapsed, 3)
            Write-Output "idle_cpu_pct=$percent working_bytes=$($p.WorkingSet64) private_bytes=$($p.PrivateMemorySize64)"
            if (!$p.WaitForExit(25000)) { throw "Measurement timed out" }
            Write-Output $p.StandardOutput.ReadToEnd().Trim()
            if ($p.ExitCode) { throw "Measurement failed" }
        } finally {
            if (!$p.HasExited) { $p.Kill() }
            $p.Dispose()
        }
    }
    & $exe --scroll
    if ($LASTEXITCODE) { throw "Scroll measurement failed" }
}
