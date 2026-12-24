using System;
using System.IO;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using Wasmtime;

namespace Rnwood.Smtp4dev.Server
{
    /// <summary>
    /// Runs the Harper grammar checker compiled to wasm32-wasip1 in-process with Wasmtime.
    /// One compiled Engine, Module and Linker are shared; each check gets a fresh WASI store
    /// and temporary stdio files.
    /// </summary>
    public sealed class WasmHarperScanner : IDisposable
    {
        private readonly Engine engine;
        private readonly Module module;
        private readonly Linker linker;
        private readonly SemaphoreSlim concurrency;
        private bool disposed;

        public WasmHarperScanner(string wasmPath, int maxConcurrency = -1)
        {
            if (!File.Exists(wasmPath))
                throw new FileNotFoundException("Harper WASI module not found", wasmPath);

            var config = new Config().WithExceptions(true);
            engine = new Engine(config);
            module = Module.FromFile(engine, Path.GetFullPath(wasmPath));
            linker = new Linker(engine);
            linker.DefineWasi();

            if (maxConcurrency <= 0)
                maxConcurrency = Math.Clamp(Environment.ProcessorCount, 1, 4);
            concurrency = new SemaphoreSlim(maxConcurrency, maxConcurrency);
        }

        public async Task<string> ScanAsync(string text, string dialect, CancellationToken cancellationToken = default)
        {
            ObjectDisposedException.ThrowIf(disposed, this);
            await concurrency.WaitAsync(cancellationToken).ConfigureAwait(false);
            string tempDir = Path.Combine(Path.GetTempPath(), "smtp4dev-harper-wasm",
                Guid.NewGuid().ToString("N"));
            try
            {
                Directory.CreateDirectory(tempDir);
                string inputPath = Path.Combine(tempDir, "input.txt");
                string outputPath = Path.Combine(tempDir, "result.json");
                string stderrPath = Path.Combine(tempDir, "stderr.log");
                await File.WriteAllTextAsync(inputPath, text ?? "", Encoding.UTF8, cancellationToken)
                    .ConfigureAwait(false);

                var wasi = new WasiConfiguration()
                    .WithArg("harper-wasi-scan")
                    .WithArg("--dialect").WithArg(string.IsNullOrWhiteSpace(dialect) ? "american" : dialect)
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
                                    ?? throw new InvalidOperationException("Harper WASI module exports no _start");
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
                        $"Harper WASI check failed (exit {wasmError.ExitCode}): {wasmError.Message}\n{stderr}",
                        wasmError);
                }

                if (!File.Exists(outputPath))
                    throw new InvalidOperationException("Harper WASI check produced no output");

                string json = (await File.ReadAllTextAsync(outputPath, Encoding.UTF8, cancellationToken)
                    .ConfigureAwait(false)).Trim();
                if (json.Length == 0)
                {
                    string stderr = await ReadStderrAsync(stderrPath, cancellationToken).ConfigureAwait(false);
                    throw new InvalidOperationException("Harper WASI check returned an empty result.\n" + stderr);
                }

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
