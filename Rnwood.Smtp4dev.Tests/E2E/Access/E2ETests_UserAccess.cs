using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.Linq;
using System.Net;
using System.Net.Http;
using System.Text;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;
using MailKit.Security;
using Microsoft.AspNetCore.SignalR.Client;
using MimeKit;
using Xunit;
using Xunit.Abstractions;

namespace Rnwood.Smtp4dev.Tests.E2E.Access
{
    [Collection("E2E")]
    public class E2ETests_UserAccess : E2ETests
    {
        // Everything a user who is not an admin may call. Anything else in the API must answer 403.
        private static readonly string[] OwnMailboxActions =
        {
            "GET /api/Messages", "GET /api/Messages/new", "GET /api/Messages/folders",
            "POST /api/Messages/markAllRead", "DELETE /api/Messages/*"
        };

        private static readonly string[] GeneralActions =
        {
            "GET /api/Server", "GET /api/Mailboxes", "GET /api/Version", "GET /api/ClientSettings"
        };

        private static readonly string[] AdminMessageActions = { "POST /api/Messages/{id}/reply", "POST /api/Messages/{id}/relay" };

        public E2ETests_UserAccess(ITestOutputHelper output) : base(output)
        {
        }

        private static E2ETestOptions CreateOptions()
        {
            var options = new E2ETestOptions();
            var env = options.EnvironmentVariables;
            env["ServerOptions__WebAuthenticationRequired"] = "true";
            string[] names = { "boss", "shop1", "shop2" };
            string[] mailboxes = { "Default", "Shop1", "Shop2" };
            for (int i = 0; i < names.Length; i++)
            {
                env[$"ServerOptions__Users__{i}__Username"] = names[i];
                env[$"ServerOptions__Users__{i}__Password"] = "secret-" + names[i];
                env[$"ServerOptions__Users__{i}__DefaultMailbox"] = mailboxes[i];
            }

            for (int i = 1; i < mailboxes.Length; i++)
            {
                env[$"ServerOptions__Mailboxes__{i - 1}__Name"] = mailboxes[i];
                env[$"ServerOptions__Mailboxes__{i - 1}__Recipients"] = "";
            }

            return options;
        }

        private static string Credentials(string user) =>
            "Basic " + Convert.ToBase64String(Encoding.UTF8.GetBytes($"{user}:secret-{user}"));

        private static HttpClient Client(E2ETestContext context, string user)
        {
            var client = new HttpClient { BaseAddress = context.BaseUrl };
            client.DefaultRequestHeaders.Add("Authorization", Credentials(user));
            return client;
        }

        private void SendMail(E2ETestContext context, string user)
        {
            var message = new MimeMessage();
            message.From.Add(MailboxAddress.Parse("from@example.com"));
            message.To.Add(MailboxAddress.Parse("to@example.com"));
            message.Subject = "mail of " + user;
            message.Body = new TextPart("html") { Text = "<p>body</p>" };

            using var smtp = CreateSmtpClientWithLogging();
            smtp.CheckCertificateRevocation = false;
            smtp.ServerCertificateValidationCallback = (_, _, _, _) => true;
            smtp.Connect("localhost", context.SmtpPortNumber, SecureSocketOptions.StartTls);
            smtp.Authenticate(user, "secret-" + user);
            smtp.Send(message);
            smtp.Disconnect(true);
        }

        private static async Task<JsonElement> GetJson(HttpClient client, string url)
        {
            using HttpResponseMessage response = await client.GetAsync(url);
            string body = await response.Content.ReadAsStringAsync();
            Assert.True(response.IsSuccessStatusCode, $"{url}: {response.StatusCode} {body}");
            return JsonDocument.Parse(body).RootElement;
        }

        private static async Task<string[]> Subjects(HttpClient client, string query = "") =>
            (await GetJson(client, "/api/Messages" + query)).GetProperty("results").EnumerateArray()
            .Select(m => m.GetProperty("subject").GetString()).ToArray();

        private static async Task<string> WaitForMessage(HttpClient client, string mailbox)
        {
            for (int i = 0; i < 50; i++)
            {
                JsonElement results = (await GetJson(client, "/api/Messages?mailboxName=" + mailbox)).GetProperty("results");
                if (results.GetArrayLength() > 0)
                {
                    return results[0].GetProperty("id").GetString();
                }

                await Task.Delay(200);
            }

            throw new TimeoutException("No message in " + mailbox);
        }

        private static async Task<HttpStatusCode> Call(HttpClient client, string method, string url, string query = "")
        {
            using var request = new HttpRequestMessage(new HttpMethod(method), url + query);
            if (method is "POST" or "PUT")
            {
                // Sending and replying take the message body as HTML, importing takes the message source.
                bool isHtml = url.EndsWith("/send") || url.EndsWith("/reply");
                string contentType = method == "PUT" ? "message/rfc822" : isHtml ? "text/html" : "application/json";
                request.Content = new StringContent(isHtml ? "<p>body</p>" : "{}", Encoding.UTF8, contentType);
            }

            using HttpResponseMessage response = await client.SendAsync(request);
            return response.StatusCode;
        }

        [Fact]
        public void MailboxUser_SeesOnlyOwnMailbox()
        {
            RunE2ETest(context => CheckMailboxUser(context).GetAwaiter().GetResult(), CreateOptions());
        }

        private async Task CheckMailboxUser(E2ETestContext context)
        {
            using HttpClient boss = Client(context, "boss");
            using HttpClient shop1 = Client(context, "shop1");
            using var anonymous = new HttpClient { BaseAddress = context.BaseUrl };

            var received = new ConcurrentQueue<string>();
            await using HubConnection hub = new HubConnectionBuilder()
                .WithUrl(new Uri(context.BaseUrl, "/hubs/notifications"), o => o.Headers["Authorization"] = Credentials("shop1"))
                .Build();
            hub.On<string>("messageschanged", mailbox => received.Enqueue("messages " + mailbox));
            hub.On<JsonElement>("serverlogreceived", _ => received.Enqueue("log"));
            hub.On("sessionschanged", () => received.Enqueue("sessions"));
            await hub.StartAsync();

            foreach (string user in new[] { "boss", "shop2", "shop1" })
            {
                SendMail(context, user);
            }

            string foreignId = await WaitForMessage(boss, "Shop2");
            string defaultId = await WaitForMessage(boss, "Default");
            string ownId = await WaitForMessage(boss, "Shop1");

            Assert.Equal(HttpStatusCode.Unauthorized, await Call(anonymous, "GET", "/api/Messages"));

            // Mailboxes
            Assert.Equal(new[] { "Shop1" }, (await GetJson(shop1, "/api/Mailboxes")).EnumerateArray().Select(m => m.GetProperty("name").GetString()));
            Assert.Equal(3, (await GetJson(boss, "/api/Mailboxes")).GetArrayLength());

            // Without a mailbox name the user gets their own mailbox, not the default one.
            Assert.Equal(new[] { "mail of shop1" }, await Subjects(shop1));
            Assert.Equal(new[] { "mail of shop1" }, await Subjects(shop1, "?mailboxName="));
            Assert.Equal(new[] { "mail of shop1" }, await Subjects(shop1, "?mailboxName=Shop1"));
            Assert.Equal(new[] { "mail of boss" }, await Subjects(boss));

            // Server state without secrets
            string serverText = (await GetJson(shop1, "/api/Server")).GetRawText();
            Assert.DoesNotContain("secret-", serverText);
            Assert.DoesNotContain("shop2", serverText, StringComparison.OrdinalIgnoreCase);
            JsonElement server = JsonDocument.Parse(serverText).RootElement;
            Assert.Equal("Shop1", server.GetProperty("currentUserDefaultMailboxName").GetString());
            Assert.False(server.GetProperty("currentUserIsAdmin").GetBoolean());
            Assert.False(server.GetProperty("settingsAreEditable").GetBoolean());
            JsonElement bossServer = await GetJson(boss, "/api/Server");
            Assert.True(bossServer.GetProperty("currentUserIsAdmin").GetBoolean());
            Assert.Equal(3, bossServer.GetProperty("users").GetArrayLength());

            // Every action of the API, as listed by the server itself
            JsonElement paths = (await GetJson(shop1, "/api/v1/swagger.json")).GetProperty("paths");
            var problems = new List<string>();
            int count = 0;

            foreach (JsonProperty path in paths.EnumerateObject())
            {
                foreach (JsonProperty operation in path.Value.EnumerateObject())
                {
                    string method = operation.Name.ToUpperInvariant();
                    string action = $"{method} {path.Name}";
                    count++;

                    if (GeneralActions.Contains(action))
                    {
                        continue;
                    }

                    bool isMessage = path.Name.StartsWith("/api/Messages/{id}") && !AdminMessageActions.Contains(action);
                    HttpStatusCode expected = isMessage ? HttpStatusCode.NotFound : HttpStatusCode.Forbidden;

                    foreach (string id in new[] { foreignId, defaultId })
                    {
                        string url = path.Name.Replace("{id}", id).Replace("{partid}", "0");
                        string query = "";
                        if (action is "POST /api/Messages/send" or "POST /api/Messages/{id}/reply")
                        {
                            query = "?from=a@example.com&to=b@example.com&subject=s";
                        }
                        else if (OwnMailboxActions.Contains(action))
                        {
                            query = "?mailboxName=" + (id == foreignId ? "Shop2" : "Default");
                        }

                        HttpStatusCode actual = await Call(shop1, method, url, query);
                        output.WriteLine($"{action}: {(int)actual}");
                        if (actual != expected)
                        {
                            problems.Add($"{action}: {actual} instead of {expected}");
                        }
                    }
                }
            }

            Assert.Empty(problems);
            Assert.True(count >= 35, $"Only {count} actions found");

            // Nothing of the others was changed by those calls.
            Assert.Equal(new[] { "mail of shop2" }, await Subjects(boss, "?mailboxName=Shop2"));
            Assert.Equal(new[] { "mail of boss" }, await Subjects(boss));
            Assert.True((await GetJson(boss, "/api/Messages?mailboxName=Shop2")).GetProperty("results")[0].GetProperty("isUnread").GetBoolean());

            // Own message
            foreach (string part in new[] { "", "/source", "/raw", "/html", "/download" })
            {
                Assert.Equal(HttpStatusCode.OK, await Call(shop1, "GET", $"/api/Messages/{ownId}{part}"));
            }

            Assert.Equal(HttpStatusCode.OK, await Call(shop1, "POST", $"/api/Messages/{ownId}/markRead"));
            Assert.Equal(HttpStatusCode.OK, await Call(shop1, "DELETE", $"/api/Messages/{ownId}"));
            Assert.Empty(await Subjects(shop1));

            // Deleting everything without a mailbox name must not touch the default mailbox.
            Assert.Equal(HttpStatusCode.OK, await Call(shop1, "DELETE", "/api/Messages/*"));
            Assert.Equal(new[] { "mail of boss" }, await Subjects(boss));

            // Admin
            Assert.Equal(HttpStatusCode.OK, await Call(boss, "GET", $"/api/Messages/{foreignId}"));
            Assert.Equal(HttpStatusCode.OK, await Call(boss, "GET", "/api/Sessions"));
            Assert.Equal(HttpStatusCode.OK, await Call(boss, "GET", "/api/ServerLog"));

            // Notifications
            SpinWait.SpinUntil(() => received.Contains("messages Shop1"), TimeSpan.FromSeconds(10));
            Assert.NotEmpty(received);
            Assert.All(received, n => Assert.Equal("messages Shop1", n));
        }
    }
}
