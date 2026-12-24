using NSubstitute;
using Rnwood.Smtp4dev.Server;
using Rnwood.Smtp4dev.Tests.TestHelpers;
using Rnwood.SmtpServer;
using Rnwood.SmtpServer.Extensions.Auth;
using Xunit;

namespace Rnwood.Smtp4dev.Tests.Server
{
    public class ScriptingHostTests
    {
        [Fact]
        public void ScriptingExpressions_EvaluateWithJintFour()
        {
            var host = new ScriptingHost(
                new TestOptionsMonitor<Rnwood.Smtp4dev.Server.Settings.RelayOptions>(new Rnwood.Smtp4dev.Server.Settings.RelayOptions
                {
                    AutomaticRelayExpression = "recipient.endsWith('@relay.test') ? recipient.replace('@relay.test', '@target.test') : null"
                }),
                new TestOptionsMonitor<Rnwood.Smtp4dev.Server.Settings.ServerOptions>(new Rnwood.Smtp4dev.Server.Settings.ServerOptions
                {
                    RecipientValidationExpression = "recipient.endsWith('@example.test')",
                    CredentialsValidationExpression = "credentials.username === 'dev' && credentials.password === 'secret'"
                }));

            var session = new ApiModel.Session(new DbModel.Session());
            var connection = Substitute.For<IConnection>();

            Assert.True(host.ValidateRecipient(session, "user@example.test", connection));
            Assert.False(host.ValidateRecipient(session, "user@other.test", connection));

            Assert.Equal(AuthenticationResult.Success, host.ValidateCredentials(session, new PlainAuthenticationCredentials("dev", "secret"), connection));
            Assert.Equal(AuthenticationResult.Failure, host.ValidateCredentials(session, new PlainAuthenticationCredentials("dev", "wrong"), connection));
        }
    }
}
