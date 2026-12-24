# Development Guide

This guide is for contributors building, running and testing smtp4dev locally. For repository automation and releases see the [Maintainer and Release Guide](release-guide.md).

## Prerequisites

- **.NET 10 SDK**
- **Node.js 20+** and npm (10+ recommended) for the Vue 3 frontend
- **Git**
- Optional: Chrome/Chromium for Playwright E2E tests
- Optional: Docker for container/Testcontainers tests

## Repository layout

This repository (`smtp4dev/smtp4dev`) contains the application, tests and product documentation. The public documentation website is a separate repository, [`smtp4dev/smtp4dev.github.io`](https://github.com/smtp4dev/smtp4dev.github.io).

| Path | Purpose |
|---|---|
| `Rnwood.Smtp4dev/` | ASP.NET Core host, REST API, SignalR hub, SMTP/IMAP/POP3 servers, TUI and Vue 3 client (`ClientApp/`) |
| `Rnwood.Smtp4dev.Desktop/` | Windows tray/desktop host using Photino |
| `Rnwood.Smtp4dev.Tests/` | Unit, integration and Playwright E2E tests |
| `Rnwood.Smtp4dev.Desktop.Tests/` | Desktop tests |
| `smtpserver/Rnwood.SmtpServer*` | Standalone embeddable SMTP server library and its tests |
| `imapserver/` | IMAP server library used by smtp4dev |
| `docs/` | User, developer and maintainer documentation source (rendered by the separate website repo) |
| `.github/workflows/` | CI, release, packaging and repository automation |

The separate website repository contains the static site generator, home page, guides, tested framework fixtures, and the `pages.yml`/`integration-articles.yml` workflows. It reads `docs/` and stable git tags from this repository when building.

Key files:

- `Rnwood.Smtp4dev/Program.cs`, `Startup.cs` — host startup, middleware, DI and server lifecycle
- `Rnwood.Smtp4dev/Server/` — SMTP, IMAP, POP3, relay and certificate services
- `Rnwood.Smtp4dev/Controllers/` — REST API controllers
- `Rnwood.Smtp4dev/ClientApp/` — Vue 3 + TypeScript frontend (Element Plus, Vite)
- `Rnwood.Smtp4dev/appsettings.json` — defaults and inline configuration documentation
- `docs/` — see [docs/README.md](../README.md)

## Build and run

Restore and build the main app:

```bash
dotnet restore
dotnet build Rnwood.Smtp4dev/Rnwood.Smtp4dev.csproj
```

Run in development mode:

```bash
dotnet run --project Rnwood.Smtp4dev/Rnwood.Smtp4dev.csproj -- \
  --urls="http://localhost:5000" --smtpport=2525 --imapport=1143 --pop3port=1110
```

Notes:

- The default SMTP port is 25; using 2525 avoids needing privileges/avoiding port conflicts.
- The `--` separates `dotnet run` options from smtp4dev application arguments.
- The desktop project is Windows-only and may fail to build on Linux/macOS.
- The website is built and tested from the separate `smtp4dev.github.io` repository.

### Frontend development

```bash
cd Rnwood.Smtp4dev/ClientApp
npm install
npm run lint
```

The frontend build outputs into `Rnwood.Smtp4dev/wwwroot/` (the ASP.NET host serves the built assets). Use the Vite dev server workflow configured in `ClientApp/package.json`/project docs when iterating on the UI; backend API calls are available at the same origin or configured dev proxy.

### Publish a local build

```bash
dotnet publish Rnwood.Smtp4dev/Rnwood.Smtp4dev.csproj -c Release -o ./published
cd ./published
./smtp4dev --urls="http://localhost:5000" --smtpport=2525 --imapport=1143
```

On Windows run `smtp4dev.exe`.

## Tests

Run the main test project and SMTP server library tests:

```bash
dotnet test Rnwood.Smtp4dev.Tests/Rnwood.Smtp4dev.Tests.csproj
dotnet test smtpserver/Rnwood.SmtpServer.Tests/Rnwood.SmtpServer.Tests.csproj -c Release
```

- Some IPv6-related tests can fail in containers/CI environments without IPv6.
- E2E tests use Playwright and may require a browser installation.
- The full memory stress test is intentionally skipped unless enabled manually; see [stress-test-memory-leak.md](stress-test-memory-leak.md).

## Documentation changes

Product documentation Markdown lives under `docs/` in this repository. The website repository clones this repo (including tags) to render versioned docs and runs repository docs checks (`npm run check:docs`) against it.

- Edit `docs/` here, then validate Markdown links/fences/config coverage with the website repo's `npm test` (or `npm run check:docs`).
- The live versioned docs snapshot is published from the newest stable tag, so docs changes become live after a new stable release tag is created (and the website Pages workflow is run/dispatched).
- Website-only changes (home page, guides, layouts, framework fixtures) belong in `smtp4dev/smtp4dev.github.io`.

### Integration-testing articles

The tested framework fixtures (`testing/frameworks/`) and `.github/workflows/integration-articles.yml` live in the website repository. They execute real CLI/API tests for the 16 frameworks covered under `/guides/integration-testing/`. When changing API behaviour or fixture code in the website repo, run that workflow or the relevant fixture locally using `testing/run-fixture.sh <slug>`.

## Manual validation

1. Start smtp4dev and open the web UI.
2. Send a test email via SMTP (for example with `swaks --server localhost:2525 --to test@example.com` or a framework fixture).
3. Verify the message appears on the **Messages** tab, preview/HTML analysis works, and `/api/Messages?pageSize=50` returns it in `results`.
4. Check the **Sessions** and **Server Log** tabs.
5. If changing relay/scripting, configure a relay/test SMTP server and verify send/reply/relay and expressions.
6. If changing UI, validate at desktop and mobile widths and in light/dark mode.

## Coding notes

- Keep new configuration options in `ServerOptionsSource`/`ServerOptions`, the CLI parser/help, `appsettings.json` comments, the web settings UI, and [Configuration Reference](../Configuration-Reference.md).
- Keep API changes aligned with controller XML comments, [API.md](../API.md) and the typed client under `ClientApp/src/ApiClient/`.
- Update or add tests for behavioural changes and preserve CLI compatibility.

## Related

- [Contributing Guidelines](../../CONTRIBUTING.md)
- [Maintainer and Release Guide](release-guide.md)
- [User documentation](../README.md)
- [Website repository](https://github.com/smtp4dev/smtp4dev.github.io)
