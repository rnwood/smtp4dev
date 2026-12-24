using System;
using System.Collections.Generic;
using System.IO;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;
using Microsoft.Extensions.Logging;

namespace Rnwood.Smtp4dev.Server
{
    public class HarperLint
    {
        public string Message { get; set; } = "";
        public string Kind { get; set; } = "";
        public string ProblemText { get; set; } = "";
        public string[] Suggestions { get; set; } = Array.Empty<string>();
        public int Start { get; set; }
        public int End { get; set; }
    }

    public class HarperScanResult
    {
        public string Status { get; set; } = "complete";
        public string Error { get; set; }
        public List<HarperLint> Lints { get; set; } = new List<HarperLint>();
        public int Count { get; set; }
    }

    /// <summary>
    /// Checks message text with the bundled Harper grammar checker compiled to wasm32-wasip1
    /// and hosted in-process with Wasmtime. No external service or browser JavaScript is used.
    /// </summary>
    public class HarperService : IDisposable
    {
        public const string RuntimeFolderName = "harper-wasi";
        public const string WasmFileName = "harper-wasi-scan.wasm";

        private readonly ILogger<HarperService> logger;
        private readonly WasmHarperScanner scanner;
        private bool disposed;

        public HarperService(ILogger<HarperService> logger)
        {
            this.logger = logger;

            try
            {
                string wasmPath = FindBundledRuntime();
                if (wasmPath != null)
                {
                    scanner = new WasmHarperScanner(wasmPath);
                    IsAvailable = true;
                }
                else
                {
                    logger.LogInformation("Bundled Harper WASI runtime not found; grammar checking will be skipped");
                }
            }
            catch (Exception ex)
            {
                logger.LogWarning(ex, "Failed to initialise bundled Harper WASI runtime; grammar checking will be skipped");
            }
        }

        public bool IsAvailable { get; private set; }

        public async Task<HarperScanResult> CheckAsync(string text, string dialect = "american", CancellationToken cancellationToken = default)
        {
            if (scanner == null)
            {
                return new HarperScanResult
                {
                    Status = "unavailable",
                    Error = "The bundled Harper WASI grammar runtime is not available."
                };
            }

            if (string.IsNullOrWhiteSpace(text))
            {
                return new HarperScanResult { Status = "complete" };
            }

            try
            {
                string json = await scanner.ScanAsync(text, dialect, cancellationToken).ConfigureAwait(false);
                return ParseResponse(json);
            }
            catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
            {
                throw;
            }
            catch (Exception ex)
            {
                logger.LogWarning(ex, "Harper WASI grammar check failed");
                return new HarperScanResult
                {
                    Status = "failed",
                    Error = ex.Message
                };
            }
        }

        internal static HarperScanResult ParseResponse(string json)
        {
            using var document = JsonDocument.Parse(json);
            var root = document.RootElement;
            var result = new HarperScanResult();

            if (root.TryGetProperty("lints", out var lintsElement) && lintsElement.ValueKind == JsonValueKind.Array)
            {
                foreach (var lintElement in lintsElement.EnumerateArray())
                {
                    var lint = new HarperLint
                    {
                        Message = GetString(lintElement, "message"),
                        Kind = GetString(lintElement, "kind"),
                        ProblemText = GetString(lintElement, "problem_text"),
                        Start = GetInt(lintElement, "start"),
                        End = GetInt(lintElement, "end"),
                    };

                    if (lintElement.TryGetProperty("suggestions", out var suggestionsElement) &&
                        suggestionsElement.ValueKind == JsonValueKind.Array)
                    {
                        var suggestions = new List<string>();
                        foreach (var suggestion in suggestionsElement.EnumerateArray())
                        {
                            if (suggestion.ValueKind == JsonValueKind.String)
                            {
                                suggestions.Add(suggestion.GetString() ?? "");
                            }
                        }
                        lint.Suggestions = suggestions.ToArray();
                    }

                    result.Lints.Add(lint);
                }
            }

            result.Count = result.Lints.Count;
            return result;
        }

        private static string GetString(JsonElement element, string propertyName)
        {
            return element.TryGetProperty(propertyName, out var value) && value.ValueKind == JsonValueKind.String
                ? value.GetString() ?? ""
                : "";
        }

        private static int GetInt(JsonElement element, string propertyName)
        {
            return element.TryGetProperty(propertyName, out var value) &&
                   value.ValueKind == JsonValueKind.Number &&
                   value.TryGetInt32(out var number)
                ? number
                : 0;
        }

        internal static string FindBundledRuntime()
        {
            string overrideDir = Environment.GetEnvironmentVariable("SMTP4DEV_HARPER_WASI_DIR");
            var candidates = new List<string>();
            if (!string.IsNullOrWhiteSpace(overrideDir))
            {
                candidates.Add(overrideDir);
            }
            candidates.Add(Path.Combine(AppContext.BaseDirectory, RuntimeFolderName));
            candidates.Add(Path.Combine(Directory.GetCurrentDirectory(), RuntimeFolderName));

            foreach (var dir in candidates)
            {
                if (string.IsNullOrWhiteSpace(dir) || !Directory.Exists(dir))
                {
                    continue;
                }

                string wasmPath = Path.Combine(dir, WasmFileName);
                if (File.Exists(wasmPath))
                {
                    return Path.GetFullPath(wasmPath);
                }
            }

            return null;
        }

        public void Dispose()
        {
            if (disposed)
                return;
            disposed = true;
            scanner?.Dispose();
        }
    }
}
