using MailKit.Net.Smtp;
using MailKit.Security;
using Microsoft.Playwright;
using MimeKit;
using Rnwood.Smtp4dev.Tests.E2E.WebUI.PageModel;
using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;
using Xunit;
using Xunit.Abstractions;

namespace Rnwood.Smtp4dev.Tests.E2E.WebUI
{
    [Collection("E2ETests")]
    public class E2ETests_WebUI_MessageAnalysis : E2ETestsWebUIBase
    {
        public E2ETests_WebUI_MessageAnalysis(ITestOutputHelper output) : base(output)
        {
        }

        [Fact]
        public void MessageAppearsBeforeAnalysisAndWarningsUpdateLive()
        {
            RunUITestAsync(nameof(MessageAppearsBeforeAnalysisAndWarningsUpdateLive), async (page, baseUrl, smtpPortNumber) =>
            {
                await page.GotoAsync(baseUrl.ToString());
                var homePage = new HomePage(page);
                await homePage.WaitForTabsAsync();

                string subject = "Analysis pending " + Guid.NewGuid().ToString("N");
                await HomePage.SendTestEmailAsync(
                    smtpPortNumber,
                    subject,
                    "from@example.com",
                    "to@example.com",
                    "This are a test message. I could of finished it earlier.",
                    GetCertvalidationCallbackHandler());

                var messageRow = await homePage.WaitForMessageRowAsync(subject, timeoutSeconds: 30);
                Assert.NotNull(messageRow);

                var row = page.Locator(".messagelist table.el-table__body tr", new() { HasTextString = subject }).First;
                await row.Locator(".warning-cell .is-loading").WaitForAsync(new LocatorWaitForOptions { Timeout = 15000 });

                var badge = row.Locator(".warning-count-badge");
                await badge.WaitForAsync(new LocatorWaitForOptions { State = WaitForSelectorState.Visible, Timeout = 90000 });
                string badgeText = (await badge.InnerTextAsync()).Trim();
                Assert.True(int.TryParse(badgeText, out int warningCount) && warningCount > 0,
                    $"Expected warning count > 0 after live analysis update, got '{badgeText}'");

                await row.Locator(".warning-cell").HoverAsync();
                var popover = page.Locator(".message-warnings-popover:visible").First;
                await popover.WaitForAsync(new LocatorWaitForOptions { State = WaitForSelectorState.Visible, Timeout = 10000 });
                string popoverText = await popover.InnerTextAsync();
                Assert.Contains("Grammar", popoverText);
                Assert.Contains("Spam", popoverText);
                Assert.Contains("HTML Validation", popoverText);
                Assert.Contains("could of", popoverText);

                string search = Uri.EscapeDataString(subject);
                using var summaries = await FetchJsonAsync(page, $"api/Messages?mailboxName=Default&folderName=INBOX&searchTerms={search}&pageSize=10");
                var item = summaries.RootElement.GetProperty("results").EnumerateArray()
                    .First(result => result.GetProperty("subject").GetString() == subject);
                string messageId = item.GetProperty("id").GetString();
                Assert.Equal("complete", item.GetProperty("analysisStatus").GetString());
                Assert.True(item.GetProperty("warningCount").GetInt32() > 0);
                Assert.True(item.GetProperty("analysis").GetProperty("categories").TryGetProperty("grammar", out _));

                using var analysis = await FetchJsonAsync(page, $"api/Messages/{messageId}/analysis");
                Assert.Equal("complete", analysis.RootElement.GetProperty("status").GetString());
                Assert.True(analysis.RootElement.GetProperty("warnings").GetArrayLength() > 0);
                var checks = analysis.RootElement.GetProperty("checks");
                Assert.Equal("complete", checks.GetProperty("spam").GetProperty("status").GetString());
                Assert.Equal("complete", checks.GetProperty("grammar").GetProperty("status").GetString());
                Assert.True(checks.GetProperty("grammar").GetProperty("lints").GetArrayLength() > 0);
            }, new UITestOptions
            {
                EnvironmentVariables = new Dictionary<string, string>
                {
                    ["SMTP4DEV_ANALYSIS_DELAY_MS"] = "30000"
                }
            });
        }

        [Fact]
        public void AnalysisTabShowsAllChecksAndGrammarIssueHighlightsPreview()
        {
            RunUITestAsync(nameof(AnalysisTabShowsAllChecksAndGrammarIssueHighlightsPreview), async (page, baseUrl, smtpPortNumber) =>
            {
                await page.GotoAsync(baseUrl.ToString());
                var homePage = new HomePage(page);
                await homePage.WaitForTabsAsync();

                string subject = "Analysis details " + Guid.NewGuid().ToString("N");
                await SendHtmlEmailAsync(
                    smtpPortNumber,
                    subject,
                    "<html><body><p>Hello team,</p>" +
                    "<p>I could of finished it earlier, but I didnt have enough time.</p>" +
                    "<p><img src=\"https://example.com/image.png\"></p></body></html>");

                var messageRow = await homePage.WaitForMessageRowAsync(subject, timeoutSeconds: 30);
                Assert.NotNull(messageRow);

                var row = page.Locator(".messagelist table.el-table__body tr", new() { HasTextString = subject }).First;
                var badge = row.Locator(".warning-count-badge");
                await badge.WaitForAsync(new LocatorWaitForOptions { State = WaitForSelectorState.Visible, Timeout = 60000 });

                await row.Locator("td").Nth(4).ClickAsync();
                await page.Locator(".messageview .el-tab-pane").First.WaitForAsync();

                var topTabs = page.Locator(".messageview > div > .el-tabs > .el-tabs__header .el-tabs__item");
                string[] topTabTexts = (await topTabs.AllInnerTextsAsync()).Select(text => text.Trim()).ToArray();
                Assert.DoesNotContain(topTabTexts, text => text == "Spam" || text == "Grammar");
                Assert.Contains(topTabTexts, text => text.Contains("Analysis"));

                await topTabs.Filter(new() { HasTextString = "Analysis" }).First.ClickAsync();

                var analysisTabs = page.Locator(".messageview .el-tabs .el-tabs__item");
                await analysisTabs.Filter(new() { HasTextString = "Spam" }).First.WaitForAsync();
                string[] analysisTabTexts = (await analysisTabs.AllInnerTextsAsync()).Select(text => text.Trim()).ToArray();
                Assert.Contains(analysisTabTexts, text => text.StartsWith("Spam"));
                Assert.Contains(analysisTabTexts, text => text.StartsWith("Grammar"));
                Assert.Contains(analysisTabTexts, text => text.StartsWith("HTML Compatibility"));
                Assert.Contains(analysisTabTexts, text => text.StartsWith("HTML Validation"));

                await analysisTabs.Filter(new() { HasTextString = "Spam" }).First.ClickAsync();
                await page.Locator(".spamreport").WaitForAsync(new LocatorWaitForOptions { State = WaitForSelectorState.Visible, Timeout = 30000 });
                Assert.Contains("Score", await page.Locator(".spamreport").InnerTextAsync());

                await analysisTabs.Filter(new() { HasTextString = "HTML Compatibility" }).First.ClickAsync();
                await page.Locator(".messageview .el-tab-pane .table:visible .el-table__body tr").First.WaitForAsync(new LocatorWaitForOptions { State = WaitForSelectorState.Visible, Timeout = 30000 });

                await analysisTabs.Filter(new() { HasTextString = "HTML Validation" }).First.ClickAsync();
                await page.Locator(".messageview .el-tab-pane .table:visible .el-table__body tr").First.WaitForAsync(new LocatorWaitForOptions { State = WaitForSelectorState.Visible, Timeout = 30000 });

                await analysisTabs.Filter(new() { HasTextString = "Grammar" }).First.ClickAsync();
                var grammarRow = page.Locator(".grammartable .el-table__body tr", new() { HasTextString = "could of" }).First;
                await grammarRow.WaitForAsync(new LocatorWaitForOptions { State = WaitForSelectorState.Visible, Timeout = 30000 });
                await grammarRow.ClickAsync();

                await page.WaitForTimeoutAsync(1000);
                var activeTab = await page.Locator(".messageview > div > .el-tabs > .el-tabs__header .el-tabs__item.is-active").InnerTextAsync();
                Assert.Contains("View", activeTab);

                bool foundHighlight = false;
                foreach (var frame in page.Frames)
                {
                    var marks = frame.Locator("mark.grammar-highlight");
                    if (await marks.CountAsync() > 0)
                    {
                        Assert.Equal("could of", (await marks.First.InnerTextAsync()).Trim());
                        foundHighlight = true;
                        break;
                    }
                }
                Assert.True(foundHighlight, "Expected grammar issue to be highlighted in the message preview");
            });
        }

        private static async Task SendHtmlEmailAsync(int smtpPort, string subject, string htmlBody)
        {
            using var smtpClient = new SmtpClient();
            smtpClient.SslProtocols = System.Security.Authentication.SslProtocols.Tls12;
            smtpClient.ServerCertificateValidationCallback = (s, c, h, e) => true;
            smtpClient.CheckCertificateRevocation = false;

            var message = new MimeMessage();
            message.To.Add(MailboxAddress.Parse("user@example.com"));
            message.From.Add(MailboxAddress.Parse("test@example.com"));
            message.Subject = subject;
            message.Body = new TextPart("html") { Text = htmlBody };

            await smtpClient.ConnectAsync("localhost", smtpPort, SecureSocketOptions.StartTls,
                new CancellationTokenSource(TimeSpan.FromSeconds(10)).Token);
            await smtpClient.SendAsync(message);
            await smtpClient.DisconnectAsync(true, new CancellationTokenSource(TimeSpan.FromSeconds(10)).Token);
        }

        private static async Task<JsonDocument> FetchJsonAsync(IPage page, string relativeUrl)
        {
            string json = await page.EvaluateAsync<string>(
                "async (url) => { const response = await fetch(url); if (!response.ok) throw new Error('HTTP ' + response.status); return await response.text(); }",
                relativeUrl);
            return JsonDocument.Parse(json);
        }
    }
}
