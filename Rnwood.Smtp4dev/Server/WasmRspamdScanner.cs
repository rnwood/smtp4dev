using System;
using System.IO;
using System.Text;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;
using Wasmtime;

namespace Rnwood.Smtp4dev.Server
{
    public sealed class RspamdWasmScanRequest
    {
        public byte[] Data { get; init; } = Array.Empty<byte>();
        public string From { get; init; } = "";
        public string Rcpt { get; init; } = "";
        public string Helo { get; init; } = "";
        public string Ip { get; init; } = "";
        public string Hostname { get; init; } = "";
        public string QueueId { get; init; } = "";
    }

    /// <summary>
    /// Runs the Rspamd wasm32-wasip1 scanner in-process with Wasmtime. One compiled Engine,
    /// Module and Linker are shared; each scan gets a fresh WASI store and temporary stdio files.
    /// </summary>
    public sealed class WasmRspamdScanner : IDisposable
    {
        private readonly Engine engine;
        private readonly Module module;
        private readonly Linker linker;
        private readonly string runtimeDirectory;
        private readonly string configPath;
        private readonly SemaphoreSlim concurrency;
        private bool disposed;

        public WasmRspamdScanner(string wasmPath, string runtimeDirectory, string configPath,
            int maxConcurrency = -1)
        {
            if (!File.Exists(wasmPath))
                throw new FileNotFoundException("Rspamd WASI module not found", wasmPath);
            if (!Directory.Exists(runtimeDirectory))
                throw new DirectoryNotFoundException($"Rspamd WASI runtime directory not found: {runtimeDirectory}");

            this.runtimeDirectory = Path.GetFullPath(runtimeDirectory);
            this.configPath = configPath;

            // Rspamd's Lua build uses standard WebAssembly exceptions.
            var config = new Config().WithExceptions(true);
            engine = new Engine(config);
            module = Module.FromFile(engine, Path.GetFullPath(wasmPath));
            linker = new Linker(engine);
            linker.DefineWasi();

            if (maxConcurrency <= 0)
                maxConcurrency = Math.Clamp(Environment.ProcessorCount, 1, 4);
            concurrency = new SemaphoreSlim(maxConcurrency, maxConcurrency);
        }

        public async Task<string> ScanAsync(RspamdWasmScanRequest request, CancellationToken cancellationToken = default)
        {
            ObjectDisposedException.ThrowIf(disposed, this);
            await concurrency.WaitAsync(cancellationToken).ConfigureAwait(false);
            string tempDir = Path.Combine(Path.GetTempPath(), "smtp4dev-rspamd-wasm",
                Guid.NewGuid().ToString("N"));
            try
            {
                Directory.CreateDirectory(tempDir);
                string inputPath = Path.Combine(tempDir, "message.eml");
                string outputPath = Path.Combine(tempDir, "result.json");
                string stderrPath = Path.Combine(tempDir, "stderr.log");
                await File.WriteAllBytesAsync(inputPath, request.Data, cancellationToken)
                    .ConfigureAwait(false);

                var wasi = new WasiConfiguration()
                    .WithArg("rspamd-wasi-scan")
                    .WithArg("--config").WithArg(configPath)
                    .WithArg("--from").WithArg(request.From ?? "")
                    .WithArg("--rcpt").WithArg(request.Rcpt ?? "")
                    .WithArg("--helo").WithArg(request.Helo ?? "")
                    .WithArg("--ip").WithArg(request.Ip ?? "")
                    .WithArg("--hostname").WithArg(request.Hostname ?? "")
                    .WithArg("--queue-id").WithArg(request.QueueId ?? "")
                    .WithPreopenedDirectory(runtimeDirectory, "/", false)
                    .WithStandardInput(inputPath)
                    .WithStandardOutput(outputPath)
                    .WithStandardError(stderrPath);

                WasmtimeException wasmError = null;
                using (var store = new Store(engine))
                {
                    store.SetWasiConfiguration(wasi);
                    try
                    {
                        var instance = linker.Instantiate(store, module);
                        var start = instance.GetAction("_start")
                                    ?? throw new InvalidOperationException("Rspamd WASI module exports no _start");
                        start();
                    }
                    catch (WasmtimeException ex)
                    {
                        wasmError = ex;
                    }
                }

                if (wasmError != null && wasmError.ExitCode != 0)
                {
                    string stderr = await ReadStderrAsync(stderrPath, cancellationToken).ConfigureAwait(false);
                    throw new InvalidOperationException(
                        $"Rspamd WASI scan failed (exit {wasmError.ExitCode}): {wasmError.Message}\n{stderr}",
                        wasmError);
                }

                if (!File.Exists(outputPath))
                    throw new InvalidOperationException("Rspamd WASI scan produced no output");

                string json = (await File.ReadAllTextAsync(outputPath, Encoding.UTF8, cancellationToken)
                    .ConfigureAwait(false)).Trim();
                if (json.Length == 0)
                {
                    string stderr = await ReadStderrAsync(stderrPath, cancellationToken).ConfigureAwait(false);
                    throw new InvalidOperationException("Rspamd WASI scan returned an empty result.\n" + stderr);
                }

                using var doc = JsonDocument.Parse(json);
                return json;
            }
            finally
            {
                concurrency.Release();
                try
                {
                    Directory.Delete(tempDir, recursive: true);
                }
                catch
                {
                    // Best-effort temp cleanup.
                }
            }
        }

        private static async Task<string> ReadStderrAsync(string path, CancellationToken cancellationToken)
        {
            try
            {
                if (!File.Exists(path))
                    return "";
                string text = await File.ReadAllTextAsync(path, Encoding.UTF8, cancellationToken)
                    .ConfigureAwait(false);
                const int max = 4000;
                if (text.Length > max)
                    text = text[^max..];
                return text.Trim();
            }
            catch
            {
                return "";
            }
        }

        public void Dispose()
        {
            if (disposed)
                return;
            disposed = true;
            concurrency.Dispose();
            linker.Dispose();
            module.Dispose();
            engine.Dispose();
        }
    }
}
