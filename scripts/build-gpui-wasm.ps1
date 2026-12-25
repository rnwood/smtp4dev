param(
    [ValidateSet("debug", "release")]
    [string]$Profile = "release"
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$tempRoot = if ($env:TEMP) { $env:TEMP } elseif ($env:TMPDIR) { $env:TMPDIR } else { [System.IO.Path]::GetTempPath() }
$targetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $tempRoot "smtp4dev-target" }
if (-not $env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR = $targetDir }
$isWindowsHost = ($env:OS -eq "Windows_NT") -or ($IsWindows -eq $true)
$homeDir = if ($env:USERPROFILE) { $env:USERPROFILE } elseif ($env:HOME) { $env:HOME } else { [Environment]::GetFolderPath("UserProfile") }
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $homeDir ".cargo" }
$cargoBin = Join-Path $cargoHome "bin"
if (Test-Path $cargoBin) { $env:PATH = "$cargoBin$([IO.Path]::PathSeparator)$env:PATH" }
$cargoCommand = Get-Command cargo -ErrorAction SilentlyContinue
$cargoExeName = if ($isWindowsHost) { "cargo.exe" } else { "cargo" }
$cargoPath = if ($cargoCommand) { $cargoCommand.Source } else { Join-Path $cargoBin $cargoExeName }
$wasmBindgen = $env:WASM_BINDGEN
if (-not $wasmBindgen) {
    $wasmCommand = Get-Command wasm-bindgen -ErrorAction SilentlyContinue
    if ($wasmCommand) {
        $wasmBindgen = $wasmCommand.Source
    } else {
        $wasmExeName = if ($isWindowsHost) { "wasm-bindgen.exe" } else { "wasm-bindgen" }
        $bindgenCandidates = @(
            (Join-Path (Join-Path $tempRoot "wasm-bindgen-cli/bin") $wasmExeName),
            (Join-Path $cargoBin $wasmExeName)
        )
        $wasmBindgen = $bindgenCandidates | Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
        if (-not $wasmBindgen) { $wasmBindgen = $bindgenCandidates[0] }
    }
}
if ($isWindowsHost) {
    $mingwPackage = Get-ChildItem (Join-Path $env:LOCALAPPDATA "Microsoft\WinGet\Packages") -Directory -ErrorAction SilentlyContinue |
        Where-Object Name -Like "BrechtSanders*" |
        Select-Object -First 1
    if ($mingwPackage) {
        $mingwBin = Join-Path $mingwPackage.FullName "mingw64\bin"
        if (Test-Path $mingwBin) { $env:PATH = "$mingwBin;$env:PATH" }
    }
}

if (-not (Test-Path $cargoPath)) {
    throw "Cargo not found. Add Rust's cargo bin directory to PATH or set CARGO_HOME."
}
if (-not (Test-Path $wasmBindgen)) {
    throw "wasm-bindgen CLI not found at '$wasmBindgen'. Install the matching CLI with: cargo install wasm-bindgen-cli --version 0.2.131 --locked"
}

$version = (& $wasmBindgen --version | Out-String).Trim()
$lockText = Get-Content (Join-Path $root "Cargo.lock") -Raw
$lockVersion = [regex]::Match($lockText, '(?s)\[\[package\]\]\s+name = "wasm-bindgen"\s+version = "([^"]+)"').Groups[1].Value
if ($lockVersion -and $version -ne "wasm-bindgen $lockVersion") {
    Write-Warning "wasm-bindgen CLI is $version; ensure it matches the wasm-bindgen crate version in Cargo.lock."
}

$cargoArgs = @()
if ($env:SMTP4DEV_CARGO_TOOLCHAIN) { $cargoArgs += "+$($env:SMTP4DEV_CARGO_TOOLCHAIN)" }
$cargoArgs += @("build", "--locked", "-p", "smtp4dev-gpui-web", "--target", "wasm32-unknown-unknown")
if ($Profile -eq "release") { $cargoArgs += "--release" }
Push-Location $root
try {
    & $cargoPath @cargoArgs
    if ($LASTEXITCODE -ne 0) { throw "Cargo WASM build failed with exit code $LASTEXITCODE" }
} finally {
    Pop-Location
}

$profileDir = if ($Profile -eq "release") { "release" } else { "debug" }
$wasm = Join-Path $targetDir "wasm32-unknown-unknown\$profileDir\smtp4dev_gpui_web.wasm"
if (-not (Test-Path $wasm)) { throw "WASM output not found: $wasm" }

$outDir = Join-Path $root "wwwroot\assets\gpui-web"
New-Item -ItemType Directory -Force $outDir | Out-Null
& $wasmBindgen $wasm --target web --out-dir $outDir --out-name smtp4dev_gpui_web --no-typescript
if ($LASTEXITCODE -ne 0) { throw "wasm-bindgen failed with exit code $LASTEXITCODE" }

Get-ChildItem $outDir -File | Select-Object Name, @{n="MB";e={[math]::Round($_.Length / 1MB, 1)}}
