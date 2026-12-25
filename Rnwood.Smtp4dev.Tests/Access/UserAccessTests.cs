using System;
using System.Linq;
using System.Reflection;
using System.Security.Claims;
using System.Threading.Tasks;
using AwesomeAssertions;
using Microsoft.AspNetCore.Mvc;
using Microsoft.AspNetCore.Mvc.Routing;
using Microsoft.AspNetCore.SignalR;
using NSubstitute;
using Rnwood.Smtp4dev.Access;
using Rnwood.Smtp4dev.Controllers;
using Rnwood.Smtp4dev.Hubs;
using Rnwood.Smtp4dev.Server;
using Rnwood.Smtp4dev.Server.Settings;
using Rnwood.Smtp4dev.Service;
using Rnwood.Smtp4dev.Tests.TestHelpers;
using Xunit;

namespace Rnwood.Smtp4dev.Tests.Access
{
    public class UserAccessTests
    {
        private static UserOptions User(string name, string mailbox, bool isAdmin = false) =>
            new() { Username = name, Password = "p", DefaultMailbox = mailbox, IsAdmin = isAdmin };

        private static ServerOptions Options(params UserOptions[] users) => new() { WebAuthenticationRequired = true, Users = users };

        private static ClaimsPrincipal Principal(string name) =>
            new(new ClaimsIdentity(new[] { new Claim(ClaimTypes.Name, name) }, "Basic"));

        [Fact]
        public void WithoutWebAuthentication_EveryoneHasFullAccess()
        {
            ServerOptions options = Options(User("shop", "Shop")) with { WebAuthenticationRequired = false };

            UserAccess.Resolve(options, new ClaimsPrincipal()).IsAdmin.Should().BeTrue();
        }

        [Fact]
        public void NobodyMarked_DefaultMailboxUsersAreAdmins()
        {
            ServerOptions options = Options(User("a", "Default"), User("b", null), User("shop", "Shop"));

            UserAccess.Resolve(options, Principal("a")).IsAdmin.Should().BeTrue();
            UserAccess.Resolve(options, Principal("B")).IsAdmin.Should().BeTrue();
            UserAccess.Resolve(options, Principal("shop")).IsAdmin.Should().BeFalse();
        }

        [Fact]
        public void SomebodyMarked_OnlyMarkedUsersAreAdmins()
        {
            ServerOptions options = Options(User("a", "Default"), User("boss", "Shop", isAdmin: true));

            UserAccess.Resolve(options, Principal("boss")).IsAdmin.Should().BeTrue();
            UserAccess defaultUser = UserAccess.Resolve(options, Principal("a"));
            defaultUser.IsAdmin.Should().BeFalse();
            defaultUser.CanAccessMailbox("Default").Should().BeTrue();
            defaultUser.CanAccessMailbox("Shop").Should().BeFalse();
        }

        [Fact]
        public void UnknownOrAnonymousUser_HasNoAccess()
        {
            ServerOptions options = Options(User("a", "Default"));

            foreach (ClaimsPrincipal principal in new[] { null, new ClaimsPrincipal(), Principal("removed") })
            {
                UserAccess access = UserAccess.Resolve(options, principal);
                access.IsAdmin.Should().BeFalse();
                access.CanAccessMailbox("Default").Should().BeFalse();
                access.CanAccessMailbox(null).Should().BeFalse();
            }
        }

        [Fact]
        public void EveryOpenedAction_HasTheParameterItsScopeChecks()
        {
            var opened = typeof(ServerController).Assembly.GetTypes()
                .Where(t => typeof(ControllerBase).IsAssignableFrom(t))
                .SelectMany(t => t.GetMethods(BindingFlags.Public | BindingFlags.Instance | BindingFlags.DeclaredOnly))
                .Select(m => (Method: m, Attribute: m.GetCustomAttribute<AllowMailboxUserAttribute>()))
                .Where(a => a.Attribute != null)
                .ToList();

            opened.Count(a => a.Attribute.Scope == MailboxUserScope.Mailbox).Should().Be(5);
            opened.Count(a => a.Attribute.Scope == MailboxUserScope.Message).Should().Be(16);

            foreach (var (method, attribute) in opened)
            {
                var parameters = method.GetParameters();
                bool hasMailbox = parameters.Any(p => p.Name == "mailboxName" && p.ParameterType == typeof(string));
                bool hasMessage = parameters.Any(p => p.Name == "id" && p.ParameterType == typeof(Guid));

                hasMailbox.Should().Be(attribute.Scope == MailboxUserScope.Mailbox, method.Name);
                hasMessage.Should().Be(attribute.Scope == MailboxUserScope.Message, method.Name);
            }
        }

        [Fact]
        public async Task Notifications_AreSentOnlyToUsersWithAccess()
        {
            var clients = new ConnectedClients(new TestOptionsMonitor<ServerOptions>(Options(User("a", "Default"), User("shop", "Shop"), User("other", "Other"))));
            clients.Add("admin", Principal("a"));
            clients.Add("shop", Principal("shop"));
            clients.Add("other", Principal("other"));
            clients.Add("anonymous", null);

            string[] receivers = null;
            var hubContext = Substitute.For<IHubContext<ClientNotificationsHub>>();
            hubContext.Clients.Clients(Arg.Do<System.Collections.Generic.IReadOnlyList<string>>(c => receivers = c.OrderBy(i => i).ToArray()));
            var hub = new NotificationsHub(hubContext, clients);

            await hub.OnMessagesChanged("Shop");
            receivers.Should().Equal("admin", "shop");
            await hub.OnFoldersChanged("Default");
            receivers.Should().Equal("admin");
            await hub.OnMessageAnalysisChanged(Guid.NewGuid(), "Other", new object());
            receivers.Should().Equal("admin", "other");
            await hub.OnServerLogReceived(new LogEntry());
            receivers.Should().Equal("admin");
            await hub.OnMessagesChanged("*");
            receivers.Should().HaveCount(4);
            await hub.OnSessionsChanged();
            receivers.Should().Equal("admin");
        }

        [Fact]
        public void SettingsWithoutAnyAdmin_AreNotSaved()
        {
            var environment = Substitute.For<IHostingEnvironmentHelper>();
            environment.SettingsAreEditable.Returns(true);
            var controller = new ServerController(Substitute.For<ISmtp4devServer>(), null, null,
                new TestOptionsMonitor<ServerOptions>(new ServerOptions()), null, null, null, null, environment);

            ActionResult result = controller.UpdateServer(new ApiModel.Server
            {
                WebAuthenticationRequired = true,
                Users = new[] { User("shop", "Shop") }
            });

            result.Should().BeOfType<BadRequestObjectResult>();
        }
    }
}
