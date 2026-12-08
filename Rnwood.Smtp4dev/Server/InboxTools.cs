using System;
using System.ComponentModel;
using System.Linq;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;
using ModelContextProtocol.Server;
using Rnwood.Smtp4dev.Data;
using Rnwood.Smtp4dev.DbModel;
using Rnwood.Smtp4dev.Server.Settings;

namespace Rnwood.Smtp4dev.Server
{
    [McpServerToolType]
    public sealed class InboxTools
    {
        private const int MaxBodyLength = 2000;
        private readonly IMessagesRepository messagesRepository;

        public InboxTools(IMessagesRepository messagesRepository)
        {
            this.messagesRepository = messagesRepository;
        }

        [McpServerTool(Name = "search_inbox")]
        [Description("Searches a mailbox inbox and returns matching message summaries with a plain-text body excerpt.")]
        public string SearchInbox(
            [Description("Case-insensitive text to search in the subject, sender, recipients, and body.")] string searchTerms = "",
            [Description("Mailbox name. Defaults to Default.")] string mailboxName = MailboxOptions.DEFAULTNAME,
            [Description("Maximum number of messages to return (1-50).")] int limit = 10)
        {
            var matches = FindMessages(searchTerms, mailboxName, null, Math.Clamp(limit, 1, 50));
            return JsonSerializer.Serialize(matches);
        }

        [McpServerTool(Name = "wait_for_message")]
        [Description("Waits for a new inbox message matching the search text, for up to 60 seconds.")]
        public async Task<string> WaitForMessage(
            [Description("Case-insensitive text to search in the subject, sender, recipients, and body.")] string searchTerms = "",
            [Description("Mailbox name. Defaults to Default.")] string mailboxName = MailboxOptions.DEFAULTNAME,
            [Description("How many seconds to wait (1-60).")] int timeoutSeconds = 30,
            CancellationToken cancellationToken = default)
        {
            var startedAt = DateTime.Now;
            var deadline = DateTime.UtcNow.AddSeconds(Math.Clamp(timeoutSeconds, 1, 60));

            while (true)
            {
                var match = FindMessages(searchTerms, mailboxName, startedAt, 1).FirstOrDefault();
                if (match != null)
                {
                    return JsonSerializer.Serialize(new { timedOut = false, message = match });
                }

                var delay = deadline - DateTime.UtcNow;
                if (delay <= TimeSpan.Zero)
                {
                    return JsonSerializer.Serialize(new { timedOut = true, message = (InboxMessage)null });
                }

                await Task.Delay(delay < TimeSpan.FromMilliseconds(250) ? delay : TimeSpan.FromMilliseconds(250), cancellationToken);
            }
        }

        private InboxMessage[] FindMessages(string searchTerms, string mailboxName, DateTime? receivedAfter, int limit)
        {
            var query = messagesRepository.GetMessageSummaries(mailboxName, MailboxFolder.INBOX);

            if (!string.IsNullOrWhiteSpace(searchTerms))
            {
                var searchText = searchTerms.Trim().ToLowerInvariant();
                query = query.Where(message =>
                    (message.Subject ?? "").ToLower().Contains(searchText) ||
                    (message.From ?? "").ToLower().Contains(searchText) ||
                    (message.To ?? "").ToLower().Contains(searchText) ||
                    (message.BodyText ?? "").ToLower().Contains(searchText));
            }

            if (receivedAfter.HasValue)
            {
                query = query.Where(message => message.ReceivedDate >= receivedAfter.Value);
            }

            return query
                .OrderByDescending(message => message.ReceivedDate)
                .Take(limit)
                .AsEnumerable()
                .Select(message => new InboxMessage(
                    message.Id,
                    message.ReceivedDate,
                    message.From,
                    message.To?.Split(',', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries) ?? Array.Empty<string>(),
                    message.Subject,
                    Excerpt(message.BodyText)))
                .ToArray();
        }

        private static string Excerpt(string body)
        {
            if (string.IsNullOrEmpty(body) || body.Length <= MaxBodyLength)
            {
                return body ?? "";
            }

            return body[..MaxBodyLength];
        }

        private sealed record InboxMessage(Guid Id, DateTime ReceivedDate, string From, string[] To, string Subject, string BodyText);
    }
}
