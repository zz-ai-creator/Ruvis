# Run from a new result directory's parent, with before/apps and after/apps prepared.
param(
    [Parameter(Mandatory)][string]$Root,
    [Parameter(Mandatory)][ValidateSet('before', 'after')][string]$Version,
    [Parameter(Mandatory)][ValidateSet('verify', 'memory', 'timing')][string]$Stage
)

$ErrorActionPreference = 'Stop'
$apps = Join-Path $Root "$Version/apps"
foreach ($app in 'list', 'rulist', 'slintlist', 'pure', 'fluent', 'slint') {
    $exe = Join-Path $apps "$app.exe"
    if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) { throw "Missing $exe" }
}

function Invoke-LabScript([string]$ScriptName, [string[]]$Arguments) {
    & python -B -X utf8 (Join-Path $PSScriptRoot "$ScriptName.py") @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$ScriptName failed with $LASTEXITCODE" }
}

$minimize = $env:LAB_MINIMIZE
Push-Location -LiteralPath $apps
try {
    switch ($Stage) {
        'verify' {
            Invoke-LabScript matrix @('verify')
            Invoke-LabScript window_validation
        }
        'memory' {
            $env:LAB_MINIMIZE = '1'
            Invoke-LabScript memory @('first', 'list', 'rulist', 'slintlist', 'pure', 'fluent', 'slint')
            Invoke-LabScript memory @('second', 'slint', 'fluent', 'pure', 'slintlist', 'rulist', 'list')
            Invoke-LabScript report_memory
        }
        'timing' {
            if (Get-Process -Name cargo, rustc, link -ErrorAction SilentlyContinue) {
                throw 'Build in progress'
            }
            Invoke-LabScript matrix @('fwd')
            Invoke-LabScript matrix @('rev')
            Invoke-LabScript report
        }
    }
} finally {
    Pop-Location
    $env:LAB_MINIMIZE = $minimize
}
