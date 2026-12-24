using AwesomeAssertions;
using Microsoft.EntityFrameworkCore;
using Rnwood.Smtp4dev.Data;
using Rnwood.Smtp4dev.DbModel;
using Xunit;

namespace Rnwood.Smtp4dev.Tests.Data
{
    public class SpamScoringModelTests
    {
        [Fact]
        public void SpamScorePropertiesHaveExplicitValueComparers()
        {
            var options = new DbContextOptionsBuilder<Smtp4devDbContext>()
                .UseSqlite("Data Source=:memory:")
                .Options;

            using var context = new Smtp4devDbContext(options);
            var entityType = context.Model.FindEntityType(typeof(Message));
            entityType.Should().NotBeNull();

            foreach (var propertyName in new[] { nameof(Message.SpamScore), nameof(Message.SpamThreshold) })
            {
                var property = entityType.FindProperty(propertyName);
                property.Should().NotBeNull();
                property.GetValueComparer().Should().NotBeNull();
                property.GetValueComparer().Should().BeOfType<Microsoft.EntityFrameworkCore.ChangeTracking.ValueComparer<double?>>();
                property.GetProviderValueComparer().Should().NotBeNull();
                property.GetProviderValueComparer().Should().BeOfType<Microsoft.EntityFrameworkCore.ChangeTracking.ValueComparer<double?>>();
            }
        }

        [Fact]
        public void MessageSummaryParsesSpamThresholds()
        {
            var dbMessage = new Rnwood.Smtp4dev.DbModel.Message
            {
                SpamThresholds = "{\"reject\":15,\"add header\":6,\"greylist\":4}"
            };

            var summary = new Rnwood.Smtp4dev.ApiModel.MessageSummary(dbMessage);

            summary.SpamThresholds.Should().ContainKey("reject").WhoseValue.Should().Be(15);
            summary.SpamThresholds.Should().ContainKey("add header").WhoseValue.Should().Be(6);
            summary.SpamThresholds.Should().ContainKey("greylist").WhoseValue.Should().Be(4);
        }
    }
}
