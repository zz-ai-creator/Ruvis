param([string[]]$Variants=@("retained","full","hybrid","baseline"))
$ErrorActionPreference="Stop"
$root=(Resolve-Path "$PSScriptRoot/../..").Path
$env:CARGO_TARGET_DIR="$root/target"
New-Item -ItemType Directory -Force "$root/target/abc"|Out-Null
foreach($variant in $Variants){
 $flags=@()
 if($variant -ne "baseline"){$flags=@("--features",$variant)}
 cargo build -j1 --locked --release --manifest-path "$PSScriptRoot/Cargo.toml" @flags
 if ($LASTEXITCODE){throw "Unable to build $variant"}
 $data = Join-Path $root 'target/release/icudtl.dat'
 $staged = Join-Path $root 'target/abc/icudtl.dat'
 if (Test-Path -LiteralPath $data -PathType Leaf) {
     if (-not (Test-Path -LiteralPath $staged)) {
         [System.IO.File]::Copy($data, $staged, $false)
     } elseif ((Get-FileHash -LiteralPath $data).Hash -ne (Get-FileHash -LiteralPath $staged).Hash) {
         throw "Conflicting ICU data in $data and $staged"
     }
 }
 Copy-Item "$root/target/release/dashboard.exe" "$root/target/abc/dashboard-$variant.exe" -Force
 Copy-Item "$root/target/release/software-lab.exe" "$root/target/abc/$variant.exe" -Force
}
