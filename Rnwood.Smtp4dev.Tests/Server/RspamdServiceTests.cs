using AwesomeAssertions;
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
              "symbols": {
                "R_SPF_FAIL": { "name": "R_SPF_FAIL", "score": 1.0 },
                "MIME_GOOD": { "name": "MIME_GOOD", "score": -0.1 },
                "ZERO_RULE": { "name": "ZERO_RULE", "score": 0.0 },
                "FORGED_SENDER": { "name": "FORGED_SENDER", "score": 7.5 }
              }
            }
            """;

            var result = RspamdService.ParseResponse(json);

            result.Score.Should().Be(8.5);
            result.Threshold.Should().Be(15.0);
            result.Action.Should().Be("add header");
            result.IsSpam.Should().BeTrue();
            result.Rules.Should().Equal("R_SPF_FAIL", "MIME_GOOD", "FORGED_SENDER");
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
            result.Rules.Should().Equal("MIME_GOOD");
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
    }
}
