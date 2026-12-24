# Grammar and Message Checks

smtp4dev checks message grammar, HTML compatibility and HTML validation on the server using bundled WebAssembly and JavaScript runtimes. Checks run entirely on the local smtp4dev server; message content is not sent to any external service.

## Grammar check

The grammar checker uses [Harper](https://github.com/Automattic/harper) compiled to `wasm32-wasip1` and hosted in-process with Wasmtime. The compiled scanner (`harper-wasi-scan.wasm`) is bundled in the `harper-wasi` folder next to the application.

- The **Grammar** tab in the message view extracts the message body text (plain text and/or the text content of HTML) and calls `GET /api/Messages/{id}/grammar`.
- Results list each issue with its type, message, problematic text and suggested replacements. Suggestions are informational and are not applied to the stored message.
- Click an issue in the table to highlight where it occurs in the **View** preview. The preview switches to the View tab and marks the problematic text in the message.
- The check is English-only and uses Harper's American English dialect.

The endpoint is also available to API consumers. Example response:

```json
{
  "status": "complete",
  "error": null,
  "lints": [
    {
      "message": "Use `have` rather than `of` here.",
      "kind": "Word Choice",
      "problemText": "could of",
      "suggestions": ["could have"],
      "start": 54,
      "end": 62
    }
  ],
  "count": 1
}
```

`status` is `complete` for a successful check, `unavailable` when the bundled Harper WASI runtime cannot be loaded (for example on a platform without Wasmtime native libraries or when the runtime asset is missing), or `failed` when the scanner errors; `error` contains details for non-complete statuses. The UI shows an explicit unavailable/error state instead of reporting a clean check in these cases.

## HTML compatibility and validation

The existing **HTML Compatibility** and **HTML Validation** tabs in the Analysis view now call the server instead of running in browser Web Workers:

- `GET /api/Messages/{id}/html-compatibility` checks the HTML body against email-client support data (using `@jsx-email/doiuse-email` bundled on the server).
- `GET /api/Messages/{id}/html-validation` validates the HTML body using `html-validate` with the configured `HtmlValidateConfig` rules.

Both endpoints return an empty array when the message has no HTML body, the check is disabled in server settings (`DisableHtmlCompatibilityCheck` / `DisableHtmlValidation`), or there are no findings. This makes the checks available to API consumers and keeps behavior consistent between the web UI and API.

![Grammar analysis tab](harper-grammar-analysis.png)

![Grammar issue highlighted in the message preview](harper-grammar-highlight.png)

## Related pages

- [Web Interface](Web-Interface.md)
- [Configuration](Configuration.md)
- [REST API](API.md)
