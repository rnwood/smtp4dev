using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;
using Microsoft.Extensions.Logging;
using Microsoft.Extensions.Options;
using Rnwood.Smtp4dev.Server.Settings;

namespace Rnwood.Smtp4dev.Server
{
    public class RspamdScanResult
    {
        public double Score { get; set; }
        public double Threshold { get; set; }
        public string Action { get; set; } = "";
        public bool IsSpam { get; set; }
        public string[] Rules { get; set; } = Array.Empty<string>();
    }

    /// <summary>
    /// Scores messages with the bundled Rspamd scanner compiled to wasm32-wasip1 and hosted
    /// in-process with Wasmtime. No external Rspamd or SpamAssassin process/network endpoint is used.
    /// </summary>
    public class RspamdService : IDisposable
    {
        public const string DefaultConfigPath = "/usr/local/etc/rspamd/rspamd.conf";
        public const string RuntimeFolderName = "rspamd-wasi";

        private readonly IOptionsMonitor<ServerOptions> optionsMonitor;
        private readonly ILogger<RspamdService> logger;
        private readonly WasmRspamdScanner scanner;
        private bool disposed;

        public RspamdService(IOptionsMonitor<ServerOptions> optionsMonitor, ILogger<RspamdService> logger)
        {
            this.optionsMonitor = optionsMonitor;
            this.logger = logger;

            try
            {
                var (wasmPath, runtimeDirectory) = FindBundledRuntime();
                if (wasmPath != null && runtimeDirectory != null)
                {
                    scanner = new WasmRspamdScanner(wasmPath, runtimeDirectory, DefaultConfigPath);
                    IsAvailable = true;
                }
                else
                {
                    logger.LogInformation("Bundled Rspamd WASI runtime not found; spam scoring will be skipped");
                }
            }
            catch (Exception ex)
            {
                logger.LogWarning(ex, "Failed to initialise bundled Rspamd WASI runtime; spam scoring will be skipped");
            }
        }

        public bool IsAvailable { get; private set; }

        /// <summary>
        /// Scores and populates the spam fields on the message. Never throws: if scoring is disabled
        /// or unavailable the message is left unscored.
        /// </summary>
        public async Task ScoreMessageAsync(DbModel.Message message, CancellationToken cancellationToken = default)
        {
            var options = optionsMonitor.CurrentValue;
            if (!options.SpamScoringEnabled || scanner == null || message?.Data == null || message.Data.Length == 0)
            {
                return;
            }

            try
            {
                var result = await CheckAsync(message.Data, cancellationToken);
                if (result != null)
                {
                    message.SpamScore = result.Score;
                    message.SpamThreshold = result.Threshold;
                    message.SpamIsSpam = result.IsSpam;
                    message.SpamRules = JsonSerializer.Serialize(result.Rules);
                }
            }
            catch (OperationCanceledException)
            {
                logger.LogWarning("Rspamd WASI check was cancelled. MessageId: {messageId}", message.Id);
            }
            catch (Exception ex)
            {
                logger.LogWarning(ex, "Rspamd WASI check failed. MessageId: {messageId}", message.Id);
            }
        }

        public void ScoreMessage(DbModel.Message message)
        {
            ScoreMessageAsync(message).GetAwaiter().GetResult();
        }

        internal async Task<RspamdScanResult> CheckAsync(byte[] messageData, CancellationToken cancellationToken = default)
        {
            if (scanner == null)
            {
                return null;
            }

            var request = new RspamdWasmScanRequest
            {
                Data = messageData,
                From = "",
                Rcpt = "",
                Ip = "127.0.0.1",
            };
            string json = await scanner.ScanAsync(request, cancellationToken).ConfigureAwait(false);
            return ParseResponse(json);
        }

        internal static RspamdScanResult ParseResponse(string json)
        {
            using var document = JsonDocument.Parse(json);
            var root = document.RootElement;

            var score = GetDouble(root, "score");
            var threshold = GetDouble(root, "required_score");
            var action = root.TryGetProperty("action", out var actionElement) && actionElement.ValueKind == JsonValueKind.String
                ? actionElement.GetString() ?? ""
                : "";
            var isSkipped = root.TryGetProperty("is_skipped", out var skippedElement) && skippedElement.ValueKind == JsonValueKind.True;

            var rules = new List<string>();
            if (root.TryGetProperty("symbols", out var symbols) && symbols.ValueKind == JsonValueKind.Object)
            {
                foreach (var symbol in symbols.EnumerateObject())
                {
                    var symbolScore = 0.0;
                    if (symbol.Value.ValueKind == JsonValueKind.Object && symbol.Value.TryGetProperty("score", out var scoreElement))
                    {
                        if (scoreElement.ValueKind == JsonValueKind.Number)
                        {
                            scoreElement.TryGetDouble(out symbolScore);
                        }
                        else if (scoreElement.ValueKind == JsonValueKind.String && double.TryParse(scoreElement.GetString(), NumberStyles.Float, CultureInfo.InvariantCulture, out var parsed))
                        {
                            symbolScore = parsed;
                        }
                    }

                    if (Math.Abs(symbolScore) > 0.0001)
                    {
                        rules.Add(symbol.Name);
                    }
                }
            }

            var isSpam = !isSkipped && !string.Equals(action, "no action", StringComparison.OrdinalIgnoreCase);
            if (string.IsNullOrEmpty(action))
            {
                isSpam = score >= threshold && threshold > 0;
            }

            return new RspamdScanResult
            {
                Score = score,
                Threshold = threshold,
                Action = action,
                IsSpam = isSpam,
                Rules = rules.ToArray()
            };
        }

        private static double GetDouble(JsonElement element, string propertyName)
        {
            if (!element.TryGetProperty(propertyName, out var value))
            {
                return 0;
            }
            if (value.ValueKind == JsonValueKind.Number && value.TryGetDouble(out var number))
            {
                return number;
            }
            if (value.ValueKind == JsonValueKind.String && double.TryParse(value.GetString(), NumberStyles.Float, CultureInfo.InvariantCulture, out var parsed))
            {
                return parsed;
            }
            return 0;
        }

        internal static (string wasmPath, string runtimeDirectory) FindBundledRuntime()
        {
            string overrideDir = Environment.GetEnvironmentVariable("SMTP4DEV_RSPAMD_WASI_DIR");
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

                string wasmPath = Path.Combine(dir, "rspamd-wasi-scan.wasm");
                string runtimeDir = Path.Combine(dir, "runtime");
                if (File.Exists(wasmPath) && Directory.Exists(runtimeDir))
                {
                    return (Path.GetFullPath(wasmPath), Path.GetFullPath(runtimeDir));
                }
            }

            return (null, null);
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
