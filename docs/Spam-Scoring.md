# Spam Scoring (Rspamd WebAssembly)

smtp4dev can score received and imported messages locally with Rspamd compiled to WebAssembly (`wasm32-wasip1`). The scanner runs in-process inside smtp4dev using [Wasmtime](https://github.com/bytecodealliance/wasmtime), so no external Rspamd server, SpamAssassin daemon, Docker sidecar or network endpoint is required.

## How it works

- The Rspamd scanner is built from the [smtp4dev/rspamd-wasm](https://github.com/smtp4dev/rspamd-wasm) fork and published as a universal WASI runtime bundle.
- Release archives and container images include the runtime under `rspamd-wasi/` next to the smtp4dev executable:
  - `rspamd-wasi/rspamd-wasi-scan.wasm` - the Rspamd scanner module.
  - `rspamd-wasi/runtime/` - Rspamd configuration, maps, Lua modules and other runtime data preopened read-only at `/` inside WASI.
- smtp4dev compiles the WebAssembly module once at startup and runs each scan in a fresh WASI store with a temporary input/output directory.
- Messages are scored before they are stored, so the message list and message view receive the score immediately. Imported `.eml` messages are scored as well.
- If the runtime is missing or cannot be initialised, smtp4dev logs a warning and continues accepting messages without scores. Scoring failures never reject or drop a message.

## Enabling and disabling

Spam scoring is enabled by default:

```json
{
  "ServerOptions": {
    "SpamScoringEnabled": true
  }
}
```

Disable it with any configuration source:

- Web UI: **Settings -> General -> Enable spam scoring**.
- Environment variable: `ServerOptions__SpamScoringEnabled=false`.
- Command line: `--spamscoringenabled-` (the flag form sets it to `false`).
- `appsettings.json`: `"SpamScoringEnabled": false`.

The setting applies to newly received or imported messages; existing messages keep the score stored when they were processed.

## Runtime location

smtp4dev looks for the bundled runtime in this order:

1. The directory named by the `SMTP4DEV_RSPAMD_WASI_DIR` environment variable.
2. `rspamd-wasi/` next to the smtp4dev executable (`AppContext.BaseDirectory`).
3. `rspamd-wasi/` under the current working directory.

The directory must contain both `rspamd-wasi-scan.wasm` and the `runtime/` folder. Keep the `rspamd-wasi/` folder intact when copying or packaging smtp4dev. For local development, extract the runtime bundle from the [smtp4dev/rspamd-wasm releases](https://github.com/smtp4dev/rspamd-wasm/releases) into `rspamd-wasi/` at the repository root; the build and publish targets copy it to the output directory.

## Viewing results

- The message list has a **Spam** column showing the Rspamd score as a green (not spam) or red (spam) badge. Hover the badge for the required score and triggered rules.
- Selecting a message and opening the **Spam** tab shows the classification, score, required score, result and the list of triggered rules.
- The REST API exposes `spamScore`, `spamThreshold`, `isSpam` and `spamRules` on message summaries and message details. Messages that were not scored have `spamScore: null`.

![Message list with spam scores](rspamd-wasm-message-list.png)

![Spam analysis tab](rspamd-wasm-spam-analysis.png)

![Rspamd WebAssembly setting](rspamd-wasm-settings.png)

## Performance

Scoring runs synchronously before a message is stored, so the message list and API only see the message once the scan has finished. On a development machine, a warm scan adds roughly 1.5-2 seconds per message compared with scoring disabled; the first message after startup also pays one-time Wasmtime/Rspamd initialisation (several seconds). Disable `SpamScoringEnabled` if you need the lowest possible message latency.

## Platform notes

The Wasmtime NuGet package ships native runtime libraries for Windows x64/ARM64, Linux x64/ARM64 and macOS x64/ARM64. On platforms without a matching Wasmtime native library (for example Linux ARM32 or musl x64), smtp4dev still runs but logs that the Rspamd runtime could not be initialised and leaves messages unscored.

## Verification

The repository includes `tools/verify-rspamd-wasi-scoring.py`, which waits for the smtp4dev API, sends a benign message and a phishing message over SMTP, and verifies that both are scored and classified correctly:

```bash
python tools/verify-rspamd-wasi-scoring.py --smtp-port 2525 --api-base http://127.0.0.1:5080
```

CI runs this check on Windows, Linux and Docker builds.

## Related pages

- [Configuration](Configuration.md)
- [Configuration Reference](Configuration-Reference.md)
- [Web Interface](Web-Interface.md)
- [REST API](API.md)
