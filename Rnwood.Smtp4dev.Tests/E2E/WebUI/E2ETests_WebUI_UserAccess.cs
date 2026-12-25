using System;
using System.Collections.Concurrent;
using System.IO;
using System.Linq;
using System.Net;
using System.Threading.Tasks;
using MailKit.Security;
using Microsoft.Playwright;
using MimeKit;
using Rnwood.Smtp4dev.Tests.E2E.WebUI.PageModel;
using Xunit;
using Xunit.Abstractions;

namespace Rnwood.Smtp4dev.Tests.E2E.WebUI
{
    [Collection("E2ETests")]
    public class E2ETests_WebUI_UserAccess : E2ETestsWebUIBase
    {
        private static readonly string[] AdminTabs = { "Sessions", "Server Log" };
        private static readonly string[] AdminButtons = { "Compose", "Import", "Relay...", "Reply" };

        public E2ETests_WebUI_UserAccess(ITestOutputHelper output) : base(output)
        {
        }

        private static UITestOptions CreateOptions()
        {
            var options = new UITestOptions();
            var env = options.EnvironmentVariables;
            env["ServerOptions__WebAuthenticationRequired"] = "true";
            env["ServerOptions__Users__0__Username"] = "boss";
            env["ServerOptions__Users__0__Password"] = "secret";
            env["ServerOptions__Users__1__Username"] = "shop";
            env["ServerOptions__Users__1__Password"] = "secret";
            env["ServerOptions__Users__1__DefaultMailbox"] = "Shop";
            env["ServerOptions__Mailboxes__0__Name"] = "Shop";
            env["ServerOptions__Mailboxes__0__Recipients"] = "";
            return options;
        }

        private static async Task SendMail(int port, string user, string subject)
        {
            var message = new MimeMessage();
            message.From.Add(MailboxAddress.Parse("from@example.com"));
            message.To.Add(MailboxAddress.Parse("to@example.com"));
            message.Subject = subject;
            message.Body = new TextPart("plain") { Text = "body" };

            using var smtp = new MailKit.Net.Smtp.SmtpClient();
            smtp.CheckCertificateRevocation = false;
            smtp.ServerCertificateValidationCallback = (_, _, _, _) => true;
            await smtp.ConnectAsync("localhost", port, SecureSocketOptions.StartTls);
            await smtp.AuthenticateAsync(user, "secret");
            await smtp.SendAsync(message);
            await smtp.DisconnectAsync(true);
        }

        private static async Task<IPage> OpenAs(IPage page, string user, Uri url)
        {
            IBrowserContext context = await page.Context.Browser.NewContextAsync(new BrowserNewContextOptions
            {
                HttpCredentials = new HttpCredentials { Username = user, Password = "secret" },
                ViewportSize = new ViewportSize { Width = 1500, Height = 800 }
            });
            IPage result = await context.NewPageAsync();
            result.SetDefaultTimeout(30000);
            await result.GotoAsync(url.ToString());
            return result;
        }

        private static ILocator Tab(IPage page, string name) => page.Locator("#maintabs > .el-tabs__header .el-tabs__item").Filter(new() { HasText = name });

        private static ILocator Button(IPage page, string name) =>
            page.Locator(".messagelist .toolbar button:visible, .el-main .hfillpanel .toolbar button:visible").Filter(new() { HasText = name });

        private static Task Screenshot(IPage page, string name)
        {
            string directory = Environment.GetEnvironmentVariable("SMTP4DEV_E2E_SCREENSHOTS");
            return string.IsNullOrEmpty(directory)
                ? Task.CompletedTask
                : page.ScreenshotAsync(new PageScreenshotOptions { Path = Path.Combine(directory, name + ".png") });
        }

        [Fact]
        public void MailboxUser_SeesOnlyWhatTheyCanUse()
        {
            RunUITestAsync(nameof(MailboxUser_SeesOnlyWhatTheyCanUse), async (page, baseUrl, smtpPort) =>
            {
                await SendMail(smtpPort, "shop", "mail of shop");
                IPage shop = await OpenAs(page, "shop", baseUrl);
                var refused = new ConcurrentQueue<string>();
                shop.Response += (_, r) => { if (r.Status == (int)HttpStatusCode.Forbidden) refused.Enqueue(r.Request.Method + " " + r.Url); };

                var home = new HomePage(shop);
                var row = await home.WaitForMessageRowAsync("mail of shop");
                Assert.NotNull(row);
                await row.ClickAsync();
                await Button(shop, "Download").First.WaitForAsync();

                foreach (string tab in AdminTabs)
                {
                    Assert.Equal(0, await Tab(shop, tab).CountAsync());
                }

                foreach (string button in AdminButtons)
                {
                    Assert.Equal(0, await Button(shop, button).CountAsync());
                }

                Assert.Equal(1, await Button(shop, "Delete").CountAsync());
                Assert.Equal("Shop", (await shop.Locator(".mailbox-name").InnerTextAsync()).Trim());
                Assert.Contains("listening on port", await shop.Locator(".serverstatus-text").InnerTextAsync());
                await Screenshot(shop, "shop-main");

                // New mail still appears by itself
                await SendMail(smtpPort, "shop", "second mail");
                Assert.NotNull(await home.WaitForMessageRowAsync("second mail"));

                // Settings contain only those stored in the browser, and can be saved
                await home.OpenSettingsAsync();
                ILocator dialog = shop.Locator(".el-dialog:visible");
                await dialog.GetByText("Page size").WaitForAsync();
                Assert.Equal(new[] { "User Settings" }, (await dialog.Locator(".el-tabs__item").AllInnerTextsAsync()).Select(t => t.Trim()));
                await Screenshot(shop, "shop-settings");
                await home.SettingsDialog.SaveAsync();
                await dialog.WaitForAsync(new() { State = WaitForSelectorState.Hidden });

                // Direct links to the admin pages lead to the messages
                foreach (string path in new[] { "#/sessions", "#/serverlog" })
                {
                    await shop.GotoAsync(new Uri(baseUrl, path).ToString());
                    await shop.WaitForURLAsync(u => u.Contains("#/messages"));
                    IPage fresh = await OpenAs(page, "shop", new Uri(baseUrl, path));
                    await fresh.WaitForURLAsync(u => u.Contains("#/messages"));
                    Assert.Contains("Messages", await new HomePage(fresh).GetActiveTabNameAsync());
                }

                Assert.Empty(refused);
            }, CreateOptions());
        }

        [Fact]
        public void Admin_SeesEverything()
        {
            RunUITestAsync(nameof(Admin_SeesEverything), async (page, baseUrl, smtpPort) =>
            {
                await SendMail(smtpPort, "boss", "mail of boss");
                IPage boss = await OpenAs(page, "boss", baseUrl);
                var home = new HomePage(boss);
                var row = await home.WaitForMessageRowAsync("mail of boss");
                Assert.NotNull(row);
                await row.ClickAsync();
                await Button(boss, "Download").First.WaitForAsync();

                foreach (string button in AdminButtons)
                {
                    Assert.NotEqual(0, await Button(boss, button).CountAsync());
                }

                Assert.Equal(0, await boss.Locator(".mailbox-name").CountAsync());
                await Screenshot(boss, "admin-main");

                // The sessions tab is created after the connection and must still update by itself
                await home.NavigateToSessionsAsync();
                await home.WaitForSessionRowAsync();
                ILocator rows = boss.Locator(".sessionlist table.el-table__body tr");
                int before = await rows.CountAsync();
                await SendMail(smtpPort, "boss", "another mail");
                await Assertions.Expect(rows).ToHaveCountAsync(before + 1);
                await home.NavigateToServerLogAsync();

                await home.OpenSettingsAsync();
                ILocator dialog = boss.Locator(".el-dialog:visible");
                ILocator usersTab = dialog.Locator(".el-tabs__item").Filter(new() { HasText = "Users" });
                await usersTab.ClickAsync();
                Assert.Equal(2, await dialog.GetByRole(AriaRole.Checkbox, new() { Name = "Admin" }).CountAsync());
                await Screenshot(boss, "admin-users");
            }, CreateOptions());
        }
    }
}
