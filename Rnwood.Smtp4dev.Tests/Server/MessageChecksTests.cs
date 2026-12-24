using System;
using System.IO;
using System.Threading.Tasks;
using Microsoft.Extensions.Logging.Abstractions;
using Rnwood.Smtp4dev.Server;
using Xunit;

namespace Rnwood.Smtp4dev.Tests.Server
{
    public class MessageChecksTests
    {
        [Fact]
        public void HarperService_ParseResponse_ReadsLintDetails()
        {
            string json = """
                {
                  "lints": [
                    {
                      "message": "Use `have` rather than `of` here.",
                      "kind": "Word Choice",
                      "problem_text": "could of",
                      "suggestions": ["could have"],
                      "start": 54,
                      "end": 62
                    }
                  ]
                }
                """;

            HarperScanResult result = HarperService.ParseResponse(json);

            Assert.Equal(1, result.Count);
            HarperLint lint = Assert.Single(result.Lints);
            Assert.Equal("Use `have` rather than `of` here.", lint.Message);
            Assert.Equal("Word Choice", lint.Kind);
            Assert.Equal("could of", lint.ProblemText);
            Assert.Equal(new[] { "could have" }, lint.Suggestions);
            Assert.Equal(54, lint.Start);
            Assert.Equal(62, lint.End);
        }

        [SkippableFact]
        public async Task HarperService_CheckAsync_DetectsGrammarMistakes()
        {
            Skip.IfNot(File.Exists(Path.Combine(AppContext.BaseDirectory, HarperService.RuntimeFolderName, HarperService.WasmFileName)),
                "Bundled Harper WASI runtime is not available in the test output.");

            using var service = new HarperService(NullLogger<HarperService>.Instance);
            Assert.True(service.IsAvailable);

            HarperScanResult result = await service.CheckAsync("Their going to the store. I could of finished it.");

            Assert.NotEmpty(result.Lints);
            Assert.Contains(result.Lints, lint => lint.ProblemText.Equals("could of", StringComparison.OrdinalIgnoreCase));
        }

        [Fact]
        public async Task ServerHtmlChecksService_CheckCompatibilityAsync_ReturnsWarnings()
        {
            using var service = new ServerHtmlChecksService(NullLogger<ServerHtmlChecksService>.Instance);

            var warnings = await service.CheckCompatibilityAsync(
                "<html><body><p>Hello</p><img src=\"https://example.com/image.png\"></body></html>");

            Assert.NotEmpty(warnings);
            Assert.Contains(warnings, warning => warning.Feature.Contains("img", StringComparison.OrdinalIgnoreCase));
        }

        [Fact]
        public async Task ServerHtmlChecksService_ValidateHtmlAsync_ReturnsWarnings()
        {
            using var service = new ServerHtmlChecksService(NullLogger<ServerHtmlChecksService>.Instance);

            var result = await service.ValidateHtmlAsync(
                "<html><body><img src=\"https://example.com/image.png\"></body></html>",
                """{ "extends": ["html-validate:recommended"] }""");

            Assert.Equal(System.Text.Json.JsonValueKind.Array, result.ValueKind);
            Assert.True(result.GetArrayLength() > 0);
        }
    }
}
