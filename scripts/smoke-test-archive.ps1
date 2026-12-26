param(
    [Parameter(Mandatory = $true)]
    [string]$ArchivePath,

    [Parameter(Mandatory = $true)]
    [ValidateSet("win-x64", "win-arm64", "linux-x64", "linux-arm64", "linux-arm", "linux-musl-x64", "macos-x64", "macos-arm64", "desktop-win-x64", "desktop-win-arm64", "desktop-linux-x64", "desktop-linux-arm64", "desktop-macos-x64", "desktop-macos-arm64")]
    [string]$Platform
)

$ErrorActionPreference = "Stop"
$isWindowsHost = ($env:OS -eq "Windows_NT") -or ($IsWindows -eq $true)
$isDesktop = $Platform -like "desktop-*"
$isWindowsPlatform = ($Platform -like "win-*") -or ($Platform -like "desktop-win-*")
Add-Type -AssemblyName System.IO.Compression.FileSystem

if (-not (Test-Path -LiteralPath $ArchivePath)) {
    throw "Release archive not found: $ArchivePath"
}

$exeName = if ($isWindowsPlatform) { "smtp4dev.exe" } else { "smtp4dev" }
$required = @(
    $exeName,
    "appsettings.json",
    "wwwroot/assets/gpui-web/smtp4dev_gpui_web.js",
    "wwwroot/assets/gpui-web/smtp4dev_gpui_web_bg.wasm",
    "rspamd-wasi/rspamd-wasi-scan.wasm",
    "rspamd-wasi/runtime/usr/local/etc/rspamd/rspamd.conf",
    "harper-wasi/harper-wasi-scan.wasm"
)
if ($isDesktop) {
    $shim = if ($isWindowsPlatform) { "Rnwood.Smtp4dev.Desktop.cmd" } else { "Rnwood.Smtp4dev.Desktop" }
} elseif ($isWindowsPlatform) {
    $shim = "Rnwood.Smtp4dev.cmd"
} else {
    $shim = "Rnwood.Smtp4dev"
}
$required += $shim

$zip = [System.IO.Compression.ZipFile]::OpenRead((Resolve-Path -LiteralPath $ArchivePath).Path)
try {
    $names = @($zip.Entries | ForEach-Object { $_.FullName.Replace('\', '/').TrimStart('./') })
    foreach ($entry in $required) {
        if ($names -notcontains $entry) {
            throw "Archive $([System.IO.Path]::GetFileName($ArchivePath)) is missing '$entry'. Entries: $($names -join ', ')"
        }
    }
} finally {
    $zip.Dispose()
}
Write-Host "Archive layout verified: $([System.IO.Path]::GetFileName($ArchivePath)) ($($required.Count) required entries)"

if ($isDesktop -and $isWindowsPlatform) {
    Write-Host "Desktop archive layout verified; launch smoke test is covered by the native preview suite."
    exit 0
}

$workRoot = Join-Path ([System.IO.Path]::GetTempPath()) ("smtp4dev-smoke-" + $Platform + "-" + [Guid]::NewGuid().ToString("N"))
$extractDir = Join-Path $workRoot "app"
$dataDir = Join-Path $workRoot "data"
New-Item -ItemType Directory -Path $extractDir, $dataDir -Force | Out-Null

if ($isDesktop) {
    $helpExe = Join-Path $extractDir $exeName
    $helpOut = Join-Path $workRoot "help-stdout.log"
    $helpErr = Join-Path $workRoot "help-stderr.log"
    try {
        [System.IO.Compression.ZipFile]::ExtractToDirectory((Resolve-Path -LiteralPath $ArchivePath).Path, $extractDir)
        & chmod +x $helpExe
        if ($LASTEXITCODE -ne 0) { throw "chmod +x failed for $helpExe" }
        $helpProcess = Start-Process -FilePath $helpExe -ArgumentList @("--help") -WorkingDirectory $extractDir -PassThru -RedirectStandardOutput $helpOut -RedirectStandardError $helpErr
        if (-not $helpProcess.WaitForExit(30000)) {
            try { $helpProcess.Kill($true) } catch { try { $helpProcess.Kill() } catch { } }
            throw "Desktop archive executable did not exit for --help"
        }
        $combined = (Get-Content $helpOut -Raw -ErrorAction SilentlyContinue) + "`n" + (Get-Content $helpErr -Raw -ErrorAction SilentlyContinue)
        if ($helpProcess.ExitCode -ne 0) {
            throw "Desktop archive --help failed with exit code $($helpProcess.ExitCode): $combined"
        }
        if ($combined -notmatch 'For information about default values') {
            throw "Desktop archive --help did not print the expected help text: $combined"
        }
        Write-Host "Desktop archive launch smoke test passed (--help)"
    } finally {
        Remove-Item -Recurse -Force $workRoot -ErrorAction SilentlyContinue
    }
    exit 0
}

$script:usedPorts = [System.Collections.Generic.HashSet[int]]::new()
function Get-FreePort {
    while ($true) {
        $listener = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback, 0)
        $listener.Start()
        try {
            $port = $listener.LocalEndpoint.Port
        } finally {
            $listener.Stop()
        }
        if ($script:usedPorts.Add($port)) { return $port }
    }
}

function Read-SmtpReply($reader) {
    $lines = @()
    while ($true) {
        $line = $reader.ReadLine()
        if ($null -eq $line) { throw "SMTP connection closed unexpectedly. Received: $($lines -join ' | ')" }
        $lines += $line
        if ($line.Length -lt 4 -or $line[3] -eq ' ') { break }
    }
    return ($lines -join "`n")
}

$process = $null
try {
    $exe = Join-Path $extractDir $exeName
    [System.IO.Compression.ZipFile]::ExtractToDirectory((Resolve-Path -LiteralPath $ArchivePath).Path, $extractDir)
    if (-not $isWindowsPlatform) {
        & chmod +x $exe
        if ($LASTEXITCODE -ne 0) { throw "chmod +x failed for $exe" }
    }

    $webPort = Get-FreePort
    $smtpPort = Get-FreePort
    $imapPort = Get-FreePort
    $pop3Port = Get-FreePort
    $baseUrl = "http://127.0.0.1:$webPort"
    $stdout = Join-Path $workRoot "stdout.log"
    $stderr = Join-Path $workRoot "stderr.log"
    $arguments = @(
        "--urls=$baseUrl",
        "--baseappdatapath=$dataDir",
        "--smtpport=$smtpPort",
        "--imapport=$imapPort",
        "--pop3port=$pop3Port"
    )
    Write-Host "Launching $exe (web=$webPort smtp=$smtpPort imap=$imapPort pop3=$pop3Port)"
    $process = Start-Process -FilePath $exe -ArgumentList $arguments -WorkingDirectory $extractDir -PassThru -RedirectStandardOutput $stdout -RedirectStandardError $stderr

    $version = $null
    $deadline = (Get-Date).AddSeconds(90)
    while ((Get-Date) -lt $deadline) {
        if ($process.HasExited) {
            throw "smtp4dev exited early with code $($process.ExitCode).`nSTDOUT:`n$(Get-Content $stdout -Raw -ErrorAction SilentlyContinue)`nSTDERR:`n$(Get-Content $stderr -Raw -ErrorAction SilentlyContinue)"
        }
        try {
            $response = Invoke-WebRequest -UseBasicParsing -Uri "$baseUrl/api/Version" -TimeoutSec 3
            if ($response.StatusCode -eq 200) {
                $version = ($response.Content | ConvertFrom-Json).version
                break
            }
        } catch {
            Start-Sleep -Milliseconds 500
        }
    }
    if (-not $version) {
        throw "smtp4dev did not become ready at $baseUrl.`nSTDOUT:`n$(Get-Content $stdout -Raw -ErrorAction SilentlyContinue)`nSTDERR:`n$(Get-Content $stderr -Raw -ErrorAction SilentlyContinue)"
    }
    Write-Host "API ready: /api/Version = $version"

    $root = Invoke-WebRequest -UseBasicParsing -Uri "$baseUrl/" -TimeoutSec 10
    if ($root.Content -notmatch 'smtp4dev_gpui_web\.js') {
        throw "Root page does not reference the GPUI WebAssembly bundle"
    }
    $js = Invoke-WebRequest -UseBasicParsing -Uri "$baseUrl/assets/gpui-web/smtp4dev_gpui_web.js" -TimeoutSec 10
    if ($js.RawContentLength -lt 1000) { throw "GPUI JS bundle is unexpectedly small ($($js.RawContentLength) bytes)" }
    $wasm = Invoke-WebRequest -UseBasicParsing -Uri "$baseUrl/assets/gpui-web/smtp4dev_gpui_web_bg.wasm" -TimeoutSec 30
    if ($wasm.RawContentLength -lt 1MB) { throw "GPUI WASM bundle is unexpectedly small ($($wasm.RawContentLength) bytes)" }
    Write-Host "Browser UI served: index + JS ($($js.RawContentLength) bytes) + WASM ($([math]::Round($wasm.RawContentLength / 1MB, 1)) MB)"

    $subject = "SmokeTest-" + [Guid]::NewGuid().ToString("N")
    $client = [System.Net.Sockets.TcpClient]::new()
    try {
        try {
            $client.Connect("127.0.0.1", $smtpPort)
        } catch {
            throw "Could not connect to SMTP port $smtpPort.`nSTDOUT:`n$(Get-Content $stdout -Raw -ErrorAction SilentlyContinue)`nSTDERR:`n$(Get-Content $stderr -Raw -ErrorAction SilentlyContinue)"
        }
        $stream = $client.GetStream()
        $stream.ReadTimeout = 15000
        $stream.WriteTimeout = 15000
        $reader = New-Object System.IO.StreamReader($stream, [System.Text.Encoding]::ASCII)
        $writer = New-Object System.IO.StreamWriter($stream, [System.Text.Encoding]::ASCII)
        $writer.NewLine = "`r`n"
        $writer.AutoFlush = $true

        $reply = Read-SmtpReply $reader
        if (-not $reply.StartsWith("220")) { throw "Unexpected SMTP greeting: $reply" }
        $writer.WriteLine("EHLO smoke.test")
        $reply = Read-SmtpReply $reader
        if (-not $reply.StartsWith("250")) { throw "Unexpected EHLO reply: $reply" }
        $writer.WriteLine("MAIL FROM:<smoke@example.test>")
        $reply = Read-SmtpReply $reader
        if (-not $reply.StartsWith("250")) { throw "Unexpected MAIL FROM reply: $reply" }
        $writer.WriteLine("RCPT TO:<smoke@example.test>")
        $reply = Read-SmtpReply $reader
        if (-not $reply.StartsWith("250")) { throw "Unexpected RCPT TO reply: $reply" }
        $writer.WriteLine("DATA")
        $reply = Read-SmtpReply $reader
        if (-not $reply.StartsWith("354")) { throw "Unexpected DATA reply: $reply" }
        $writer.WriteLine("From: smoke@example.test")
        $writer.WriteLine("To: smoke@example.test")
        $writer.WriteLine("Subject: $subject")
        $writer.WriteLine("")
        $writer.WriteLine("Release archive smoke test body.")
        $writer.WriteLine(".")
        $reply = Read-SmtpReply $reader
        if (-not $reply.StartsWith("250")) { throw "Unexpected end-of-DATA reply: $reply" }
        $writer.WriteLine("QUIT")
        $reply = Read-SmtpReply $reader
        if (-not $reply.StartsWith("221")) { throw "Unexpected QUIT reply: $reply" }
    } finally {
        $client.Dispose()
    }

    $found = $false
    $deadline = (Get-Date).AddSeconds(20)
    while ((Get-Date) -lt $deadline) {
        $messages = Invoke-WebRequest -UseBasicParsing -Uri "$baseUrl/api/Messages?pageSize=10" -TimeoutSec 5
        if ($messages.Content -match [regex]::Escape($subject)) {
            $found = $true
            break
        }
        Start-Sleep -Milliseconds 300
    }
    if (-not $found) { throw "Message '$subject' was accepted over SMTP but did not appear in /api/Messages" }
    Write-Host "SMTP delivery verified via /api/Messages: $subject"
}
finally {
    if ($null -ne $process) {
        try {
            if (-not $process.HasExited) {
                try { $process.Kill($true) } catch { try { $process.Kill() } catch { } }
                $process.WaitForExit(10000) | Out-Null
            }
        } catch { }
    }
    Remove-Item -Recurse -Force $workRoot -ErrorAction SilentlyContinue
}
