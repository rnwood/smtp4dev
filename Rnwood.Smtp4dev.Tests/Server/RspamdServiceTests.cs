using System;
using System.IO;
using System.Linq;
using AwesomeAssertions;
using Microsoft.Extensions.Logging.Abstractions;
using Rnwood.Smtp4dev.Server;
using Xunit;

namespace Rnwood.Smtp4dev.Tests.Server
{
    public class RspamdServiceTests
    {
        [Fact]
        public void ParseResponse_SpamAction_ReturnsScoreThresholdAndScoredRules()
        {
            var json = """
            {
              "is_skipped": false,
              "score": 8.5,
              "required_score": 15.0,
              "action": "add header",
              "thresholds": {
                "reject": 15.0,
                "add header": 6.0,
                "greylist": 4.0
              },
              "symbols": {
                "R_SPF_FAIL": { "name": "R_SPF_FAIL", "score": 1.0, "description": "SPF check failed" },
                "MIME_GOOD": { "name": "MIME_GOOD", "score": -0.1, "description": "Known MIME type" },
                "ZERO_RULE": { "name": "ZERO_RULE", "score": 0.0 },
                "FORGED_SENDER": { "name": "FORGED_SENDER", "score": 7.5, "description": "Forged sender" }
              }
            }
            """;

            var result = RspamdService.ParseResponse(json);

            result.Score.Should().Be(8.5);
            result.Threshold.Should().Be(6.0);
            result.Thresholds.Should().ContainKey("reject").WhoseValue.Should().Be(15.0);
            result.Action.Should().Be("add header");
            result.IsSpam.Should().BeTrue();
            result.Rules.Should().Equal("FORGED_SENDER", "R_SPF_FAIL", "MIME_GOOD");
            result.Symbols.Select(s => s.Name).Should().Equal("FORGED_SENDER", "R_SPF_FAIL", "MIME_GOOD");
            result.Symbols.Select(s => s.Score).Should().Equal(7.5, 1.0, -0.1);
            result.Symbols.Select(s => s.Description).Should().Equal("Forged sender", "SPF check failed", "Known MIME type");
        }

        [Fact]
        public void ParseResponse_NoAction_IsNotSpam()
        {
            var json = """
            {
              "score": 0.4,
              "required_score": 15.0,
              "action": "no action",
              "symbols": {
                "MIME_GOOD": { "name": "MIME_GOOD", "score": -0.1 }
              }
            }
            """;

            var result = RspamdService.ParseResponse(json);

            result.IsSpam.Should().BeFalse();
            result.Threshold.Should().Be(15.0);
            result.Rules.Should().Equal("MIME_GOOD");
        }

        [Fact]
        public void ParseResponse_GreylistAction_IsNotSpam()
        {
            var json = """
            {
              "score": 4.5,
              "required_score": 15.0,
              "action": "greylist",
              "thresholds": { "reject": 15.0, "add header": 6.0, "greylist": 4.0 },
              "symbols": {}
            }
            """;

            var result = RspamdService.ParseResponse(json);

            result.IsSpam.Should().BeFalse();
            result.Threshold.Should().Be(6.0);
        }

        [Fact]
        public void ParseResponse_SoftRejectAction_IsSpam()
        {
            var json = """
            {
              "score": 6.5,
              "required_score": 15.0,
              "action": "soft reject",
              "thresholds": { "reject": 15.0, "add header": 6.0, "greylist": 4.0 },
              "symbols": {}
            }
            """;

            var result = RspamdService.ParseResponse(json);

            result.IsSpam.Should().BeTrue();
            result.Action.Should().Be("soft reject");
            result.Threshold.Should().Be(6.0);
        }

        [Fact]
        public void ParseResponse_SkippedMessage_IsNotSpam()
        {
            var json = """
            {
              "is_skipped": true,
              "score": 100.0,
              "required_score": 15.0,
              "action": "reject",
              "symbols": {}
            }
            """;

            var result = RspamdService.ParseResponse(json);

            result.IsSpam.Should().BeFalse();
            result.Rules.Should().BeEmpty();
        }

        [Fact]
        public void ParseResponse_MissingAction_FallsBackToScoreThreshold()
        {
            var json = """
            {
              "score": 16.0,
              "required_score": 15.0,
              "symbols": {}
            }
            """;

            var result = RspamdService.ParseResponse(json);

            result.IsSpam.Should().BeTrue();
        }

        [Fact]
        public void PrepareRuntimeDirectory_NoCustomConfig_UsesBundledRuntime()
        {
            string bundled = CreateTempDirectory();
            try
            {
                var prepared = RspamdService.PrepareRuntimeDirectory(bundled, "", NullLogger.Instance);

                prepared.runtimeDirectory.Should().Be(bundled);
                prepared.configPath.Should().Be(RspamdService.DefaultConfigPath);
                prepared.tempDirectory.Should().BeNull();
            }
            finally
            {
                Directory.Delete(bundled, recursive: true);
            }
        }

        [Fact]
        public void PrepareRuntimeDirectory_MissingCustomConfig_FallsBackToBundledRuntime()
        {
            string bundled = CreateTempDirectory();
            try
            {
                var prepared = RspamdService.PrepareRuntimeDirectory(
                    bundled,
                    Path.Combine(bundled, "does-not-exist"),
                    NullLogger.Instance);

                prepared.runtimeDirectory.Should().Be(bundled);
                prepared.configPath.Should().Be(RspamdService.DefaultConfigPath);
                prepared.tempDirectory.Should().BeNull();
            }
            finally
            {
                Directory.Delete(bundled, recursive: true);
            }
        }

        [Fact]
        public void PrepareRuntimeDirectory_CustomConfigFile_ReplacesBundledRspamdConf()
        {
            string bundled = CreateTempDirectory();
            string custom = Path.Combine(Path.GetTempPath(), "smtp4dev-custom-" + Guid.NewGuid().ToString("N") + ".conf");
            try
            {
                WriteFile(bundled, "usr/local/etc/rspamd/rspamd.conf", "bundled-config");
                File.WriteAllText(custom, "custom-config");

                var prepared = RspamdService.PrepareRuntimeDirectory(bundled, custom, NullLogger.Instance);

                prepared.tempDirectory.Should().NotBeNull();
                prepared.runtimeDirectory.Should().Be(prepared.tempDirectory);
                prepared.configPath.Should().Be(RspamdService.DefaultConfigPath);
                File.ReadAllText(Path.Combine(prepared.tempDirectory, "usr", "local", "etc", "rspamd", "rspamd.conf"))
                    .Should().Be("custom-config");
                Directory.Delete(prepared.tempDirectory, recursive: true);
            }
            finally
            {
                if (Directory.Exists(bundled)) Directory.Delete(bundled, recursive: true);
                if (File.Exists(custom)) File.Delete(custom);
            }
        }

        [Fact]
        public void PrepareRuntimeDirectory_CustomConfigDirectory_OverlaysRspamdConfigDirectory()
        {
            string bundled = CreateTempDirectory();
            string custom = CreateTempDirectory();
            try
            {
                WriteFile(bundled, "usr/local/etc/rspamd/rspamd.conf", "bundled-config");
                WriteFile(bundled, "usr/local/etc/rspamd/local.d/actions.conf", "bundled-actions");
                WriteFile(custom, "local.d/actions.conf", "custom-actions");
                WriteFile(custom, "override.d/options.inc", "custom-options");

                var prepared = RspamdService.PrepareRuntimeDirectory(bundled, custom, NullLogger.Instance);

                prepared.tempDirectory.Should().NotBeNull();
                string configRoot = Path.Combine(prepared.tempDirectory, "usr", "local", "etc", "rspamd");
                File.ReadAllText(Path.Combine(configRoot, "rspamd.conf")).Should().Be("bundled-config");
                File.ReadAllText(Path.Combine(configRoot, "local.d", "actions.conf")).Should().Be("custom-actions");
                File.ReadAllText(Path.Combine(configRoot, "override.d", "options.inc")).Should().Be("custom-options");
                Directory.Delete(prepared.tempDirectory, recursive: true);
            }
            finally
            {
                if (Directory.Exists(bundled)) Directory.Delete(bundled, recursive: true);
                if (Directory.Exists(custom)) Directory.Delete(custom, recursive: true);
            }
        }

        private static string CreateTempDirectory()
        {
            string path = Path.Combine(Path.GetTempPath(), "smtp4dev-rspamd-test-" + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(path);
            return path;
        }

        private static void WriteFile(string root, string relativePath, string content)
        {
            string path = Path.Combine(root, relativePath.Replace('/', Path.DirectorySeparatorChar));
            Directory.CreateDirectory(Path.GetDirectoryName(path)!);
            File.WriteAllText(path, content);
        }
    }
}
