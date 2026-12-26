param(
    [Parameter(Mandatory = $true)]
    [string]$Tag,

    [Parameter(Mandatory = $true)]
    [ValidateSet("win-x64", "win-arm64", "linux-x64", "linux-arm64", "linux-arm", "linux-musl-x64", "macos-x64", "macos-arm64", "desktop-win-x64", "desktop-win-arm64", "desktop-linux-x64", "desktop-linux-arm64", "desktop-macos-x64", "desktop-macos-arm64", "noruntime", "tool-payload")]
    [string]$Platform,

    [Parameter(Mandatory = $true)]
    [string]$OutputDir,

    [string]$Smtp4devExe,
    [string]$DesktopExe,
    [string]$WwwRootDir,
    [string]$LauncherDir,
    [string]$NativeRootDir,
    [string]$NativeOutDir
)

$ErrorActionPreference = "Stop"
$isWindowsHost = ($env:OS -eq "Windows_NT") -or ($IsWindows -eq $true)
$workspaceRoot = Split-Path -Parent $PSScriptRoot
if (-not $WwwRootDir) { $WwwRootDir = Join-Path $workspaceRoot "wwwroot" }

Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem
New-Item -ItemType Directory -Path $OutputDir -Force | Out-Null

function Assert-Path([string]$Path, [string]$Description) {
    if ([string]::IsNullOrWhiteSpace($Path) -or -not (Test-Path -LiteralPath $Path)) {
        throw "Missing $Description at '$Path'"
    }
}

function Copy-Tree([string]$Source, [string]$Destination) {
    Assert-Path $Source $Source
    New-Item -ItemType Directory -Path $Destination -Force | Out-Null
    Copy-Item -Path (Join-Path $Source "*") -Destination $Destination -Recurse -Force
}

function Copy-CommonContent([string]$Stage) {
    Copy-Item -LiteralPath (Join-Path $workspaceRoot "appsettings.json") -Destination (Join-Path $Stage "appsettings.json") -Force
    Copy-Item -LiteralPath (Join-Path $workspaceRoot "LICENSE.md") -Destination (Join-Path $Stage "LICENSE.md") -Force
    Copy-Tree $WwwRootDir (Join-Path $Stage "wwwroot")

    $assets = Join-Path $workspaceRoot "assets"
    Copy-Tree (Join-Path $assets "rspamd-wasi") (Join-Path $Stage "rspamd-wasi")
    Copy-Tree (Join-Path $assets "harper-wasi") (Join-Path $Stage "harper-wasi")

    $required = @(
        "appsettings.json",
        "wwwroot/assets/gpui-web/smtp4dev_gpui_web.js",
        "wwwroot/assets/gpui-web/smtp4dev_gpui_web_bg.wasm",
        "rspamd-wasi/rspamd-wasi-scan.wasm",
        "rspamd-wasi/runtime/usr/local/etc/rspamd/rspamd.conf",
        "harper-wasi/harper-wasi-scan.wasm"
    )
    foreach ($rel in $required) {
        $full = Join-Path $Stage $rel
        if (-not (Test-Path -LiteralPath $full)) {
            throw "Release staging is missing required runtime asset '$rel'"
        }
    }
}

function Set-Executable([string]$Path) {
    if (-not $isWindowsHost) {
        & chmod +x $Path
        if ($LASTEXITCODE -ne 0) { throw "chmod +x failed for $Path" }
    }
}

function Write-WindowsCmd([string]$Path, [string]$Target) {
    $text = "@echo off`r`n`"%~dp0$Target`" %*`r`n"
    [System.IO.File]::WriteAllText($Path, $text, [System.Text.Encoding]::ASCII)
}

function Write-UnixShim([string]$Path, [string]$CommandLine) {
    $text = "#!/bin/sh`nscript_dir=`${0%/*}`n$CommandLine`n"
    [System.IO.File]::WriteAllText($Path, $text, [System.Text.Encoding]::ASCII)
    Set-Executable $Path
}

function Write-IisWebConfig([string]$Stage, [string]$ProcessPath, [string]$Arguments = "") {
    $argumentsAttribute = if ($Arguments) { " arguments=`"$Arguments`"" } else { "" }
    $text = @"
<?xml version="1.0" encoding="utf-8"?>
<configuration>
  <location path="." inheritInChildApplications="false">
    <system.webServer>
      <handlers>
        <add name="aspNetCore" path="*" verb="*" modules="AspNetCoreModuleV2" resourceType="Unspecified" />
      </handlers>
      <aspNetCore processPath="$ProcessPath"$argumentsAttribute stdoutLogEnabled="true" stdoutLogFile=".\logs\stdout" hostingModel="OutOfProcess" />
    </system.webServer>
  </location>
  <system.webServer>
    <applicationInitialization doAppInitAfterRestart="true">
      <clear />
    </applicationInitialization>
  </system.webServer>
</configuration>
"@
    [System.IO.File]::WriteAllText((Join-Path $Stage "web.config"), $text, [System.Text.Encoding]::UTF8)
}

function New-ReleaseZip([string]$Stage, [string]$FileName) {
    $zipPath = Join-Path $OutputDir $FileName
    if (Test-Path -LiteralPath $zipPath) { Remove-Item -LiteralPath $zipPath -Force }
    # Write portable entry names ('/') and Unix executable permissions
    # regardless of which OS creates the archive. ZipFile.CreateFromDirectory
    # on Windows otherwise emits backslash entry names and drops +x bits, which
    # breaks cross-built Linux/macOS archives and payload extraction.
    $zip = [System.IO.Compression.ZipFile]::Open($zipPath, [System.IO.Compression.ZipArchiveMode]::Create)
    try {
        $stageRoot = (Resolve-Path -LiteralPath $Stage).Path.TrimEnd('\', '/')
        foreach ($dir in (Get-ChildItem -LiteralPath $stageRoot -Recurse -Directory | Sort-Object FullName)) {
            $relativeDir = $dir.FullName.Substring($stageRoot.Length).TrimStart('\', '/') -replace '\\', '/'
            $dirEntry = $zip.CreateEntry($relativeDir + "/")
            $dirEntry.ExternalAttributes = [System.BitConverter]::ToInt32(
                [System.BitConverter]::GetBytes([uint32]([uint32]0x41ED -shl 16)), 0)  # 0040755
        }
        foreach ($file in (Get-ChildItem -LiteralPath $stageRoot -Recurse -File | Sort-Object FullName)) {
            $relative = $file.FullName.Substring($stageRoot.Length).TrimStart('\', '/') -replace '\\', '/'
            $entry = [System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile(
                $zip, $file.FullName, $relative, [System.IO.Compression.CompressionLevel]::Optimal)
            $unixName = $relative.Split('/')[-1]
            $isExecutable = $unixName -eq 'smtp4dev' -or $unixName -eq 'Rnwood.Smtp4dev' -or $unixName -eq 'Rnwood.Smtp4dev.Desktop'
            if ($relative -match '^native/.*/smtp4dev$') { $isExecutable = $true }
            $unixMode = if ($isExecutable) { [uint32]0x81ED } else { [uint32]0x81A4 }  # 0100755 or 0100644
            $entry.ExternalAttributes = [System.BitConverter]::ToInt32([System.BitConverter]::GetBytes([uint32]($unixMode -shl 16)), 0)
        }
    } finally {
        $zip.Dispose()
    }
    Write-Host "Created $zipPath ($([math]::Round((Get-Item $zipPath).Length / 1MB, 1)) MB)"
}

$stage = Join-Path ([System.IO.Path]::GetTempPath()) ("smtp4dev-release-" + $Platform + "-" + [Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $stage -Force | Out-Null

try {
    switch ($Platform) {
        "noruntime" {
            Assert-Path $LauncherDir "legacy .NET launcher publish directory"
            Assert-Path $NativeRootDir "native runtime staging directory"
            Copy-Item -Path (Join-Path $LauncherDir "*") -Destination $stage -Recurse -Force
            Copy-CommonContent $stage
            Copy-Tree $NativeRootDir (Join-Path $stage "native")
            $legacyCmd = "@echo off`r`ndotnet `"%~dp0smtp4dev.dll`" %*`r`n"
            [System.IO.File]::WriteAllText((Join-Path $stage "Rnwood.Smtp4dev.cmd"), $legacyCmd, [System.Text.Encoding]::ASCII)
            Write-UnixShim (Join-Path $stage "Rnwood.Smtp4dev") 'exec dotnet "$script_dir/smtp4dev.dll" "$@"'
            Write-IisWebConfig $stage "dotnet" ".\smtp4dev.dll"
            New-ReleaseZip $stage "Rnwood.Smtp4dev-noruntime-$Tag.zip"
        }
        "tool-payload" {
            Assert-Path $NativeRootDir "native runtime staging directory"
            Copy-CommonContent $stage
            Copy-Tree $NativeRootDir (Join-Path $stage "native")
            New-ReleaseZip $stage "payload.zip"
        }
        default {
            if ($Platform -like "desktop-*") {
                $desktopSuffix = $Platform.Substring("desktop-".Length)
                if (-not $DesktopExe) {
                    $candidate = Join-Path $workspaceRoot "target/release/smtp4dev-desktop"
                    if ($Platform -like "desktop-win-*") { $candidate += ".exe" }
                    $DesktopExe = $candidate
                }
                Assert-Path $DesktopExe "desktop executable"

                if ($Platform -like "desktop-win-*") {
                    Copy-Item -LiteralPath $DesktopExe -Destination (Join-Path $stage "smtp4dev.exe") -Force
                    Write-WindowsCmd (Join-Path $stage "Rnwood.Smtp4dev.Desktop.cmd") "smtp4dev.exe"
                    Write-IisWebConfig $stage ".\smtp4dev.exe"
                } else {
                    Copy-Item -LiteralPath $DesktopExe -Destination (Join-Path $stage "smtp4dev") -Force
                    Set-Executable (Join-Path $stage "smtp4dev")
                    Write-UnixShim (Join-Path $stage "Rnwood.Smtp4dev.Desktop") 'exec "$script_dir/smtp4dev" "$@"'
                }
                Copy-CommonContent $stage
                New-ReleaseZip $stage "Rnwood.Smtp4dev.Desktop-$desktopSuffix-$Tag.zip"
            } else {
                if (-not $Smtp4devExe) {
                    $candidate = Join-Path $workspaceRoot "target/release/smtp4dev"
                    if ($isWindowsHost) { $candidate += ".exe" }
                    $Smtp4devExe = $candidate
                }
                Assert-Path $Smtp4devExe "server executable"

                $isWindowsPlatform = $Platform -like "win-*"
                if ($isWindowsPlatform) {
                    Copy-Item -LiteralPath $Smtp4devExe -Destination (Join-Path $stage "smtp4dev.exe") -Force
                    Write-WindowsCmd (Join-Path $stage "Rnwood.Smtp4dev.cmd") "smtp4dev.exe"
                    Write-IisWebConfig $stage ".\smtp4dev.exe"
                } else {
                    Copy-Item -LiteralPath $Smtp4devExe -Destination (Join-Path $stage "smtp4dev") -Force
                    Set-Executable (Join-Path $stage "smtp4dev")
                    Write-UnixShim (Join-Path $stage "Rnwood.Smtp4dev") 'exec "$script_dir/smtp4dev" "$@"'
                }

                Copy-CommonContent $stage
                New-ReleaseZip $stage "Rnwood.Smtp4dev-$Platform-$Tag.zip"

                if ($NativeOutDir) {
                    New-Item -ItemType Directory -Path $NativeOutDir -Force | Out-Null
                    $nativeName = if ($isWindowsPlatform) { "smtp4dev.exe" } else { "smtp4dev" }
                    Copy-Item -LiteralPath $Smtp4devExe -Destination (Join-Path $NativeOutDir $nativeName) -Force
                }
            }
        }
    }
}
finally {
    Remove-Item -LiteralPath $stage -Recurse -Force -ErrorAction SilentlyContinue
}
