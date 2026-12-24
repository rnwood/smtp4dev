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
    public class RspamdSymbol
    {
        public string Name { get; set; } = "";
        public double Score { get; set; }
        public string Description { get; set; } = "";
    }

    public class RspamdScanResult
    {
        public double Score { get; set; }
        public double Threshold { get; set; }
        public Dictionary<string, double> Thresholds { get; set; } = new Dictionary<string, double>();
        public string Action { get; set; } = "";
        public bool IsSpam { get; set; }
        public string[] Rules { get; set; } = Array.Empty<string>();
        public List<RspamdSymbol> Symbols { get; set; } = new List<RspamdSymbol>();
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
        private readonly string preparedRuntimeDirectory;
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
                    var prepared = PrepareRuntimeDirectory(
                        runtimeDirectory,
                        optionsMonitor.CurrentValue.SpamScoringConfigPath,
                        logger);
                    preparedRuntimeDirectory = prepared.tempDirectory;
                    scanner = new WasmRspamdScanner(wasmPath, prepared.runtimeDirectory, prepared.configPath);
                    IsAvailable = true;
                }
                else
                {
                    logger.LogInformation("Bundled Rspamd WASI runtime not found; spam scoring will be skipped");
                }
            }
            catch (Exception ex)
            {
                TryDeleteDirectory(preparedRuntimeDirectory);
                preparedRuntimeDirectory = null;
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
                    message.SpamAction = result.Action;
                    message.SpamRules = JsonSerializer.Serialize(result.Rules);
                    message.SpamSymbols = JsonSerializer.Serialize(result.Symbols);
                    message.SpamThresholds = JsonSerializer.Serialize(result.Thresholds);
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
            var requiredScore = GetDouble(root, "required_score");
            var thresholds = new Dictionary<string, double>(StringComparer.OrdinalIgnoreCase);
            if (root.TryGetProperty("thresholds", out var thresholdsElement) && thresholdsElement.ValueKind == JsonValueKind.Object)
            {
                foreach (var thresholdProperty in thresholdsElement.EnumerateObject())
                {
                    if (thresholdProperty.Value.ValueKind == JsonValueKind.Number &&
                        thresholdProperty.Value.TryGetDouble(out var thresholdValue))
                    {
                        thresholds[thresholdProperty.Name] = thresholdValue;
                    }
                }
            }

            // Match Mailpit's presentation: use the "add header" action threshold as the spam
            // threshold, falling back to the reject/required score when it is not configured.
            var threshold = thresholds.TryGetValue("add header", out var addHeaderThreshold)
                ? addHeaderThreshold
                : requiredScore;
            var action = root.TryGetProperty("action", out var actionElement) && actionElement.ValueKind == JsonValueKind.String
                ? actionElement.GetString() ?? ""
                : "";
            var isSkipped = root.TryGetProperty("is_skipped", out var skippedElement) && skippedElement.ValueKind == JsonValueKind.True;

            var symbols = new List<RspamdSymbol>();
            if (root.TryGetProperty("symbols", out var symbolsElement) && symbolsElement.ValueKind == JsonValueKind.Object)
            {
                foreach (var symbol in symbolsElement.EnumerateObject())
                {
                    var symbolScore = 0.0;
                    var description = "";
                    if (symbol.Value.ValueKind == JsonValueKind.Object)
                    {
                        if (symbol.Value.TryGetProperty("score", out var scoreElement))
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

                        if (symbol.Value.TryGetProperty("description", out var descriptionElement) &&
                            descriptionElement.ValueKind == JsonValueKind.String)
                        {
                            description = descriptionElement.GetString() ?? "";
                        }
                    }

                    if (Math.Abs(symbolScore) > 0.0001)
                    {
                        symbols.Add(new RspamdSymbol
                        {
                            Name = symbol.Name,
                            Score = symbolScore,
                            Description = description
                        });
                    }
                }
            }

            // List the highest-scoring symbols first, including negative scores.
            symbols = symbols.OrderByDescending(s => s.Score).ThenBy(s => s.Name, StringComparer.OrdinalIgnoreCase).ToList();

            // Match Mailpit's classification: add header, rewrite subject, reject and soft reject are spam.
            var isSpam = !isSkipped &&
                (string.Equals(action, "add header", StringComparison.OrdinalIgnoreCase) ||
                 string.Equals(action, "rewrite subject", StringComparison.OrdinalIgnoreCase) ||
                 string.Equals(action, "reject", StringComparison.OrdinalIgnoreCase) ||
                 string.Equals(action, "soft reject", StringComparison.OrdinalIgnoreCase));
            if (string.IsNullOrEmpty(action))
            {
                isSpam = score >= threshold && threshold > 0;
            }

            return new RspamdScanResult
            {
                Score = score,
                Threshold = threshold,
                Thresholds = thresholds,
                Action = action,
                IsSpam = isSpam,
                Rules = symbols.Select(s => s.Name).ToArray(),
                Symbols = symbols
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

        /// <summary>
        /// Prepares the runtime directory for the scanner. When a custom config path is supplied,
        /// the bundled runtime is copied to a temporary directory and the custom config file or
        /// override directory is applied on top of it.
        /// </summary>
        internal static (string runtimeDirectory, string configPath, string tempDirectory) PrepareRuntimeDirectory(
            string bundledRuntimeDirectory,
            string customConfigPath,
            ILogger logger)
        {
            if (string.IsNullOrWhiteSpace(customConfigPath))
            {
                return (bundledRuntimeDirectory, DefaultConfigPath, null);
            }

            string fullPath;
            try
            {
                fullPath = Path.GetFullPath(customConfigPath);
            }
            catch (Exception ex)
            {
                logger?.LogWarning(ex, "Invalid spam scoring config path '{path}'; using bundled default", customConfigPath);
                return (bundledRuntimeDirectory, DefaultConfigPath, null);
            }

            bool isFile = File.Exists(fullPath);
            bool isDirectory = Directory.Exists(fullPath);
            if (!isFile && !isDirectory)
            {
                logger?.LogWarning("Spam scoring config path '{path}' does not exist; using bundled default", fullPath);
                return (bundledRuntimeDirectory, DefaultConfigPath, null);
            }

            string tempRoot = Path.Combine(Path.GetTempPath(), "smtp4dev-rspamd-config", Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(tempRoot);
            try
            {
                CopyDirectory(bundledRuntimeDirectory, tempRoot);
                string rspamdConfigDir = Path.Combine(tempRoot, "usr", "local", "etc", "rspamd");

                if (isFile)
                {
                    Directory.CreateDirectory(rspamdConfigDir);
                    File.Copy(fullPath, Path.Combine(rspamdConfigDir, "rspamd.conf"), overwrite: true);
                    logger?.LogInformation("Using custom spam scoring config file {path}", fullPath);
                }
                else
                {
                    // Support both a directory of Rspamd config overrides (local.d, override.d,
                    // maps.d, rspamd.conf, ...) and a full runtime tree containing usr/local/etc/rspamd.
                    string nestedConfigDir = Path.Combine(fullPath, "usr", "local", "etc", "rspamd");
                    if (Directory.Exists(nestedConfigDir))
                    {
                        CopyDirectory(fullPath, tempRoot);
                    }
                    else
                    {
                        CopyDirectory(fullPath, rspamdConfigDir);
                    }
                    logger?.LogInformation("Using custom spam scoring config directory {path}", fullPath);
                }

                return (tempRoot, DefaultConfigPath, tempRoot);
            }
            catch
            {
                TryDeleteDirectory(tempRoot);
                throw;
            }
        }

        private static void CopyDirectory(string source, string destination)
        {
            Directory.CreateDirectory(destination);

            foreach (var directory in Directory.EnumerateDirectories(source, "*", SearchOption.AllDirectories))
            {
                string relative = Path.GetRelativePath(source, directory);
                Directory.CreateDirectory(Path.Combine(destination, relative));
            }

            foreach (var file in Directory.EnumerateFiles(source, "*", SearchOption.AllDirectories))
            {
                string relative = Path.GetRelativePath(source, file);
                string target = Path.Combine(destination, relative);
                Directory.CreateDirectory(Path.GetDirectoryName(target)!);
                File.Copy(file, target, overwrite: true);
            }
        }

        private static void TryDeleteDirectory(string path)
        {
            if (string.IsNullOrEmpty(path))
            {
                return;
            }
            try
            {
                if (Directory.Exists(path))
                {
                    Directory.Delete(path, recursive: true);
                }
            }
            catch
            {
                // Best-effort temp cleanup.
            }
        }

        public void Dispose()
        {
            if (disposed)
                return;
            disposed = true;
            scanner?.Dispose();
            TryDeleteDirectory(preparedRuntimeDirectory);
        }
    }
}
