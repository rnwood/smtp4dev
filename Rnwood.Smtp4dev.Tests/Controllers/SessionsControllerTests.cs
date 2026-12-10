using System;
using System.Linq;
using AwesomeAssertions;
using Rnwood.Smtp4dev.Controllers;
using Rnwood.Smtp4dev.Data;
using Rnwood.Smtp4dev.Tests.DBMigrations.Helpers;
using Xunit;

namespace Rnwood.Smtp4dev.Tests.Controllers
{
    public class SessionsControllerTests
    {
        private static (SessionsController controller, DbModel.Session[] sessions) CreateSqliteControllerWithSessions(int count)
        {
            var context = new Smtp4devDbContext(new SqliteInMemory().ContextOptions);
            var baseDate = new DateTime(2024, 1, 1, 0, 0, 0, DateTimeKind.Utc);
            DbModel.Session[] sessions = Enumerable.Range(0, count)
                .Select(i => new DbModel.Session { StartDate = baseDate.AddMinutes(i), Log = $"Log {i}" })
                .ToArray();
            context.Sessions.AddRange(sessions);
            context.SaveChanges();
            return (new SessionsController(context, null), sessions);
        }

        [Fact]
        public void GetSummaries_Sqlite_NegativePageSize_ReturnsNoResults()
        {
            var (controller, _) = CreateSqliteControllerWithSessions(4);

            var result = controller.GetSummaries(page: 1, pageSize: -1);

            result.RowCount.Should().Be(4);
            result.Results.Should().BeEmpty();
        }

        [Fact]
        public void GetSummaries_Sqlite_PagesInDatabaseOrder()
        {
            var (controller, sessions) = CreateSqliteControllerWithSessions(7);

            var page2 = controller.GetSummaries(page: 2, pageSize: 3);

            page2.RowCount.Should().Be(7);
            page2.PageCount.Should().Be(3);
            page2.CurrentPage.Should().Be(2);
            page2.Results.Select(s => s.Id).Should().Equal(
                sessions.OrderByDescending(s => s.StartDate).Skip(3).Take(3).Select(s => s.Id));
        }
    }
}
