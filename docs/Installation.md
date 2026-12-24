# Installation

smtp4dev is available through the following distribution methods:

- [Windows Package Manager (winget)](#how-to-install-smtp4dev-with-winget) - console/server and desktop packages; recommended for Windows users.
- [Docker/OCI container images](#how-to-run-smtp4dev-in-docker) - Linux and Windows images.
- [.NET global tool](#how-to-run-smtp4dev-as-a-dotnet-global-tool) - recommended for macOS and any platform with the .NET SDK.
- [GitHub release downloads](#downloading-from-github-releases) - standalone binaries for Windows/Linux plus the platform-independent .NET-runtime-dependent build and the Windows desktop app.
- [Windows service](#how-to-run-smtp4dev-as-a-windows-service) and [IIS](#how-to-run-smtp4dev-in-windows-iis).

See [Getting Started](Getting-Started.md) for your first run and [Configuration Reference](Configuration-Reference.md) for options.

## How to install smtp4dev with winget

**Windows Package Manager (winget)** is the easiest way to install smtp4dev on Windows 10/11.

Console/server edition:

```powershell
winget install smtp4dev
```

Or use the full package identifier:

```powershell
winget install Rnwood.Smtp4dev
```

Desktop app edition (system tray, x64 Windows):

```powershell
winget install Rnwood.Smtp4dev.Desktop
```

After installation, start smtp4dev by running `smtp4dev` (console edition). To update or uninstall:

```powershell
winget upgrade smtp4dev
winget uninstall smtp4dev
```

For the desktop package use `winget upgrade Rnwood.Smtp4dev.Desktop` / `winget uninstall Rnwood.Smtp4dev.Desktop`.

**System Requirements (winget):**

- Windows 10 1809 (build 17763) or newer
- Windows Package Manager (winget) - usually pre-installed on Windows 11, available from Microsoft Store on Windows 10
- Desktop package: Windows x64

The console winget package supports Windows x64 and ARM64 release assets. See the [Desktop App guide](Desktop-App.md) for desktop behaviour and tray options.

## Downloading from GitHub Releases

Download a release from [GitHub Releases](https://github.com/smtp4dev/smtp4dev/releases) and unzip it. Release assets are:

| Asset prefix in `Rnwood.Smtp4dev-<asset>-<version>.zip` | Platform |
|---|---|
| `win-x64` | Windows x64 standalone server/console binary |
| `win-arm64` | Windows ARM64 standalone server/console binary |
| `Desktop-win-x64` | Windows x64 standalone desktop app edition |
| `linux-x64` | Linux x64 (Intel/AMD 64-bit) standalone binary |
| `linux-arm64` | Linux ARM64 standalone binary |
| `linux-arm` | Linux ARM 32-bit standalone binary |
| `linux-musl-x64` | Linux x64 standalone binary for MUSL libc distributions (for example Alpine) |
| `noruntime` | Architecture-independent .NET build; requires the [.NET 10+ runtime](https://dotnet.microsoft.com/download/dotnet-core/current/runtime) |

Steps:

1. Extract the archive.
2. On Linux/macOS run `chmod +x smtp4dev`.
3. For the `noruntime` archive, install the .NET 10 runtime and run `dotnet smtp4dev.dll` (or the supplied launcher).
4. Run `smtp4dev` (`smtp4dev.exe` on Windows). Keep the bundled `rspamd-wasi/` folder next to the executable so local Rspamd WebAssembly spam scoring is available; see [Spam Scoring](Spam-Scoring.md).
5. For configuration, prefer a user settings file or command-line options rather than editing the release `appsettings.json`, which is replaced when you update. See [Configuration](Configuration.md).

For the desktop edition, extract `Desktop-win-x64` and run the desktop executable; no console window is required. See [Desktop App](Desktop-App.md).

## How to run smtp4dev as a dotnet global tool

With the [.NET 10+ SDK](https://dotnet.microsoft.com/en-us/download/dotnet/latest) installed:

```bash
dotnet tool install -g Rnwood.Smtp4dev
```

This installs the latest non-prerelease version. Add `--prerelease` to install a pre-release build. Start it with:

```bash
smtp4dev
```

Update with `dotnet tool update -g Rnwood.Smtp4dev`.

## How to run smtp4dev in Docker

Linux and Windows container images are published on [Docker Hub](https://hub.docker.com/r/rnwood/smtp4dev). To run with the web interface on port 5000, SMTP on port 25, IMAP on 143 and POP3 on 110 (all bound to localhost only):

```bash
docker run --rm -it \
  -p 127.0.0.1:5000:80 \
  -p 127.0.0.1:25:25 \
  -p 127.0.0.1:143:143 \
  -p 127.0.0.1:110:110 \
  -v smtp4dev-data:/smtp4dev \
  rnwood/smtp4dev:v3
```

Remove `--rm -it` and add `-d` to run detached in the background. If you need non-default host ports, change the left side of each `-p` mapping, for example `-p 127.0.0.1:2525:25`. See [Docker Security](Docker-Security.md) before publishing ports on a non-loopback interface.

### Tags, architectures and persistence

- `latest`, `v3` and `v3.<minor>` track stable releases; `prerelease` tracks pre-release builds.
- Multi-architecture manifests include Linux amd64, Linux ARM64, Windows ltsc2019/amd64 and Windows ltsc2022/amd64. Windows images require a compatible Windows container host; Linux images require a Linux container host.
- The Linux image stores its database and generated certificate under `/smtp4dev` (`XDG_CONFIG_HOME=/` plus the `smtp4dev` data directory). Mount a volume there to persist data. With Docker-managed named volumes (`-v smtp4dev-data:/smtp4dev`) this is automatic.
- The Windows image declares `VOLUME c:\smtp4dev`, but the application stores its database and user settings under `%APPDATA%\smtp4dev` inside the container profile unless `--baseappdatapath` is set. For guaranteed persistence on Windows containers, mount a volume at `c:\smtp4dev` **and** pass `--baseappdatapath=c:\smtp4dev` after the image name (for example `docker run ... rnwood/smtp4dev:v3 --baseappdatapath=c:\smtp4dev`).
- Container images expose ports 80 (HTTP), 25 (SMTP), 143 (IMAP) and 110 (POP3). A Windows container image also exposes them; map only the ports you need.
- See `docker-compose.yml` in the repository for a complete Compose example.

## How to run smtp4dev as a Windows service

Download a Windows standalone release (`win-x64` or `win-arm64`) and extract it.

### Self-registration (recommended)

Run the following as Administrator to install smtp4dev as a Windows service:

```powershell
smtp4dev --install-service
sc.exe start Smtp4dev
```

To uninstall:

```powershell
smtp4dev --uninstall-service
```

`--install-service` registers the executable with only the `--service` argument. Additional command-line options passed to the installer are **not** persisted. The service runs as LocalSystem by default, so its user settings/data directory is under the service account's profile. Configure settings for a service deployment using a settings file/environment or register the service manually with explicit arguments, and check the Windows Event Log (`Program.cs` writes service logs there) for startup errors.

### Manual registration

Run as Administrator, replacing the executable path and adding the configuration arguments you need:

```powershell
New-Service -Name Smtp4dev -BinaryPathName '"C:\path\to\smtp4dev.exe" --service --smtpport=2525 --urls=http://localhost:5000'
```

Or with `sc.exe`:

```cmd
sc.exe create Smtp4dev binPath= "C:\path\to\smtp4dev.exe --service --smtpport=2525"
```

You can change the service account and recovery settings in Services or with `sc.exe config`. Allow the selected account to write the smtp4dev data directory.

## How to run smtp4dev in Windows IIS

Install the [ASP.NET Core Runtime - Windows Hosting Bundle](https://dotnet.microsoft.com/permalink/dotnetcore-current-windows-runtime-bundle-installer) so IIS can host ASP.NET Core applications. Also install the [IIS application pre-initialisation feature](https://learn.microsoft.com/en-us/iis/get-started/whats-new-in-iis-8/iis-80-application-initialization#step-by-step-instructions).

Download a release and unzip it. Use the `noruntime` build with the Hosting Bundle.

1. Create a site in IIS with the root path pointing to the extracted directory (not `wwwroot` or `ClientApp`). You can host under a virtual directory, but convert it to an application.
2. Grant the app pool identity **Modify/write** permission on the site directory and its `smtp4dev` data subdirectory. The application needs write access to create its SQLite database and user `appsettings.json` under the content root (`<site>/smtp4dev`).
3. In the application pool advanced settings set:
   - `.NET CLR version` to `No managed code`
   - `Start Mode` to `AlwaysRunning`
   - `Idle Time-out (minutes)` to `0`
   - Recycling > `Regular Time Interval (minutes)` to `0`
   - `Preload enabled` to `True`
4. Browse to the binding configured in IIS. Check the `Application` event log for startup errors and the smtp4dev UI's Server Log for runtime errors.

See [HTTPS for Web Interface](HTTPS-TLS-SSL-for-the-web-interface.md) and [Security and Authentication](Security-and-Authentication.md) before exposing IIS beyond localhost.
