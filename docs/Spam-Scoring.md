# Spam Scoring (Rspamd WebAssembly)

smtp4dev can score received and imported messages locally with Rspamd compiled to WebAssembly (`wasm32-wasip1`). The scanner runs in-process inside smtp4dev using [Wasmtime](https://github.com/bytecodealliance/wasmtime), so no external Rspamd server, SpamAssassin daemon, Docker sidecar or network endpoint is required.

## How it works

- The Rspamd scanner is built from the [smtp4dev/rspamd-wasm](https://github.com/smtp4dev/rspamd-wasm) fork and published as a universal WASI runtime bundle.
- Release archives and container images include the runtime under `rspamd-wasi/` next to the smtp4dev executable:
  - `rspamd-wasi/rspamd-wasi-scan.wasm` - the Rspamd scanner module.
  - `rspamd-wasi/runtime/` - Rspamd configuration, maps, Lua modules and other runtime data preopened read-only at `/` inside WASI.
- smtp4dev compiles the WebAssembly module once at startup and runs each scan in a fresh WASI store with a temporary input/output directory.
- Messages are stored and shown in the message list immediately. Spam scoring, grammar, HTML compatibility and HTML validation run in a background analysis worker after ingest; the UI shows an analysis-in-progress indicator and updates the message row live when results are ready.
- Imported `.eml` messages are analysed as well.
- If the runtime is missing or cannot be initialised, smtp4dev logs a warning and continues accepting messages without scores. Scoring failures never reject or drop a message and are shown as a failed check status in the analysis result.

## Understanding Rspamd results

Rspamd returns a total score, a required score, a recommended action and the symbols that were triggered:

- **Action** is Rspamd's recommendation, for example `no action`, `greylist`, `add header`, `rewrite subject`, `reject` or `soft reject`. smtp4dev treats a message as spam when Rspamd's action is `add header`, `rewrite subject`, `reject` or `soft reject` (and the message was not skipped).
- **Score** and **Spam threshold** show the total score and the threshold returned by Rspamd. The threshold is Rspamd's `add header` action threshold (falling back to `required_score` when that action is not configured), so it depends on your Rspamd configuration.
- **Symbols** are listed highest score first, with their Rspamd description when Rspamd provides one. Symbols can have negative scores, which lower the total score of the message.

smtp4dev does not manipulate the result; it displays what Rspamd returns. The result depends entirely on how Rspamd is configured and trained. See the [Rspamd documentation](https://docs.rspamd.com/) for more information about symbols and rules.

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

The setting applies when a message is analysed. Newly received/imported messages and messages queued for analysis use the current setting; previously stored scores remain available on old messages until they are re-analysed.

## Overriding the default Rspamd configuration

The bundled runtime includes a default Rspamd configuration under `rspamd-wasi/runtime/usr/local/etc/rspamd/`. You can override it with `SpamScoringConfigPath`:

```json
{
  "ServerOptions": {
    "SpamScoringConfigPath": "/path/to/my-rspamd-config"
  }
}
```

Or with the environment variable `ServerOptions__SpamScoringConfigPath`, the command-line option `--spamscoringconfigpath=<path>`, or **Settings -> General -> Spam scoring config path** in the web UI. The setting is read at startup, so restart smtp4dev after changing it.

`SpamScoringConfigPath` can point to either a directory or a single file:

- **Directory of overrides**: files are overlaid onto the bundled Rspamd config directory (`/usr/local/etc/rspamd`). This is the easiest way to use Rspamd's standard `local.d` and `override.d` mechanisms. For example, create `my-rspamd-config/local.d/actions.conf` to change the action thresholds:

  ```text
  add_header = 5;
  reject = 10;
  ```

  You can also provide `local.d/options.inc`, `local.d/groups.conf`, `override.d/...`, `maps.d/...`, or a replacement `rspamd.conf`. A directory containing a full `usr/local/etc/rspamd/...` tree is also supported and is overlaid at the runtime root.
- **Single config file**: the file replaces the bundled `rspamd.conf` (for example a complete custom `rspamd.conf`).

If the configured path does not exist, smtp4dev logs a warning and falls back to the bundled default configuration. To replace the entire runtime (including the scanner module and all runtime files), use the `SMTP4DEV_RSPAMD_WASI_DIR` environment variable instead.

## Runtime location

smtp4dev looks for the bundled runtime in this order:

1. The directory named by the `SMTP4DEV_RSPAMD_WASI_DIR` environment variable.
2. `rspamd-wasi/` next to the smtp4dev executable (`AppContext.BaseDirectory`).
3. `rspamd-wasi/` under the current working directory.

The directory must contain both `rspamd-wasi-scan.wasm` and the `runtime/` folder. Keep the `rspamd-wasi/` folder intact when copying or packaging smtp4dev. For local development, extract the runtime bundle from the [smtp4dev/rspamd-wasm releases](https://github.com/smtp4dev/rspamd-wasm/releases) into `rspamd-wasi/` at the repository root; the build and publish targets copy it to the output directory.

## Viewing results

- The message list has one unified **Warnings** column with a rolled-up warning count. Hover the count for details grouped by category (MIME, Spam, Grammar, HTML Compatibility and HTML Validation). While analysis is running the cell shows a loading indicator; it updates live when analysis completes.
- Selecting a message and opening **Analysis -> Spam** shows the classification, a score meter against the configured Rspamd thresholds, score, spam threshold, result, Rspamd action and the triggered symbols with their scores and descriptions, highest score first.
- Spam only counts toward the rolled-up warning total when Rspamd classified the message as spam; a non-spam score is still shown as informational detail in the tooltip and Analysis view.
- The REST API exposes `warningCount`, `analysisStatus` and the compact `analysis` summary on message summaries, plus `GET /api/Messages/{id}/analysis` for full findings and per-check results. The legacy `spamScore`, `spamThreshold`, `spamThresholds`, `isSpam`, `spamAction`, `spamRules` and `spamSymbols` fields remain available on message summaries and details. Messages that were not scored have `spamScore: null`.

![Message list with unified warnings](rspamd-wasm-message-list.png)

![Spam analysis under the Analysis tab](rspamd-wasm-spam-analysis.png)

![Spam scoring setting](rspamd-wasm-settings.png)

## Performance

Analysis runs in a background worker after the message is stored, so receiving or importing a message no longer waits for scoring or other checks before the message appears in the list and API. On a development machine, a warm Rspamd scan takes roughly 1.5-2 seconds per message; the first message after startup also pays one-time Wasmtime/Rspamd initialisation (several seconds). Background analysis concurrency is bounded and the worker runs spam, grammar and HTML checks independently. Disable `SpamScoringEnabled` or individual HTML checks if you need the lowest possible analysis load.

## Platform notes

The Wasmtime NuGet package ships native runtime libraries for Windows x64/ARM64, Linux x64/ARM64 and macOS x64/ARM64. On platforms without a matching Wasmtime native library (for example Linux ARM32 or musl x64), smtp4dev still runs but logs that the Rspamd runtime could not be initialised and leaves messages unscored.

## Verification

The repository includes `tools/verify-rspamd-wasi-scoring.py`, which waits for the smtp4dev API, sends a benign message and a spam message over SMTP, and verifies that both are scored and classified correctly:

```bash
python tools/verify-rspamd-wasi-scoring.py --smtp-port 2525 --api-base http://127.0.0.1:5080
```

CI runs this check on Windows, Linux and Docker builds.

## Related pages

- [Configuration](Configuration.md)
- [Configuration Reference](Configuration-Reference.md)
- [Web Interface](Web-Interface.md)
- [REST API](API.md)
