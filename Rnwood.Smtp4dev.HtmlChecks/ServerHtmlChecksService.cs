using System;
using System.Collections.Generic;
using System.IO;
using System.Reflection;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;
using Jint;
using Jint.Native;
using Microsoft.Extensions.Logging;

namespace Rnwood.Smtp4dev.Server
{
    public class HtmlCompatibilityWarning
    {
        public string Message { get; set; } = "";
        public string Feature { get; set; } = "";
        public string Type { get; set; } = "";
        public string[] Browsers { get; set; } = Array.Empty<string>();
        public string Url { get; set; } = "";
        public bool IsError { get; set; }
    }

    /// <summary>
    /// Runs the HTML compatibility and HTML validation checks on the server using the same
    /// JavaScript libraries as the web UI (bundled and executed with Jint).
    /// </summary>
    public class ServerHtmlChecksService : IDisposable
    {
        private const string BundleResourceName = "Rnwood.Smtp4dev.HtmlChecks.server-checks.bundle.js";

        private readonly ILogger<ServerHtmlChecksService> logger;
        private readonly SemaphoreSlim gate = new SemaphoreSlim(1, 1);
        private Engine engine;
        private Jint.Native.Object.ObjectInstance checks;
        private bool disposed;

        public ServerHtmlChecksService(ILogger<ServerHtmlChecksService> logger)
        {
            this.logger = logger;
        }

        private void EnsureEngine()
        {
            if (engine != null)
            {
                return;
            }

            var assembly = Assembly.GetExecutingAssembly();
            using var stream = assembly.GetManifestResourceStream(BundleResourceName)
                ?? throw new InvalidOperationException($"Embedded resource not found: {BundleResourceName}");
            using var reader = new StreamReader(stream);
            string bundle = reader.ReadToEnd();

            var newEngine = new Engine(options => options.TimeoutInterval(TimeSpan.FromSeconds(30)));
            newEngine.Execute("var console = { log(){}, warn(){}, error(){}, debug(){}, info(){} }; var process = { env: {}, version: '', platform: 'browser', nextTick: function(fn){ fn(); } }; var performance = { now: function(){ return Date.now(); } };");
            newEngine.Execute(bundle);
            var newChecks = newEngine.GetValue("smtp4devChecks").AsObject();


            engine = newEngine;
            checks = newChecks;
        }

        public async Task<List<HtmlCompatibilityWarning>> CheckCompatibilityAsync(string html, CancellationToken cancellationToken = default)
        {
            await gate.WaitAsync(cancellationToken).ConfigureAwait(false);
            try
            {
                EnsureEngine();
                var htmlValue = JsValue.FromObject(engine, html ?? "");
                var result = engine.Invoke(checks.Get("checkCompatibility"), htmlValue);
                string json = result.ToString();
                return JsonSerializer.Deserialize<List<HtmlCompatibilityWarning>>(
                    json,
                    new JsonSerializerOptions { PropertyNameCaseInsensitive = true })
                    ?? new List<HtmlCompatibilityWarning>();
            }
            catch (Exception ex)
            {
                logger.LogWarning(ex, "Server-side HTML compatibility check failed");
                throw;
            }
            finally
            {
                gate.Release();
            }
        }

        public async Task<JsonElement> ValidateHtmlAsync(string html, string configJson, CancellationToken cancellationToken = default)
        {
            await gate.WaitAsync(cancellationToken).ConfigureAwait(false);
            try
            {
                EnsureEngine();
                var htmlValue = JsValue.FromObject(engine, html ?? "");
                var configValue = JsValue.FromObject(engine, string.IsNullOrWhiteSpace(configJson) ? "{}" : configJson);
                var result = engine.Invoke(checks.Get("validateHtml"), htmlValue, configValue);
                string json = result.ToString();
                using var document = JsonDocument.Parse(json);
                return document.RootElement.Clone();
            }
            catch (Exception ex)
            {
                logger.LogWarning(ex, "Server-side HTML validation failed");
                throw;
            }
            finally
            {
                gate.Release();
            }
        }

        public void Dispose()
        {
            if (disposed)
                return;
            disposed = true;
            gate.Dispose();
        }
    }
}
