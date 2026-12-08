using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.Json.Serialization;
using System.Threading.Tasks;
using Microsoft.AspNetCore.Mvc;
using Microsoft.Extensions.Configuration;
using MimeKit;
using Rnwood.Smtp4dev.Data;
using Rnwood.Smtp4dev.DbModel;
using Rnwood.Smtp4dev.Server.Settings;

namespace Rnwood.Smtp4dev.Controllers
{
    [ApiController]
    [Route("api")]
    public sealed class MailHogApiCompatibilityController : ControllerBase
    {
        private const int DefaultLimit = 50;
        private const int MaxLimit = 250;

        private readonly IMessagesRepository messagesRepository;
        private readonly IConfiguration configuration;

        public MailHogApiCompatibilityController(IMessagesRepository messagesRepository, IConfiguration configuration)
        {
            this.messagesRepository = messagesRepository;
            this.configuration = configuration;
        }

        [HttpGet("v2/messages")]
        public IActionResult GetV2Messages([FromQuery] int start = 0, [FromQuery] int limit = DefaultLimit)
        {
            if (!IsEnabled)
            {
                return NotFound();
            }

            var query = GetInboxMessages();
            var total = query.Count();
            var messages = query
                .Skip(Math.Max(start, 0))
                .Take(ClampLimit(limit))
                .AsEnumerable()
                .Select(ToMailHogMessage)
                .ToArray();

            return Ok(new MailHogMessagesResult
            {
                Total = total,
                Count = messages.Length,
                Start = Math.Max(start, 0),
                Items = messages
            });
        }

        [HttpGet("v2/search")]
        public IActionResult SearchV2Messages([FromQuery] string kind, [FromQuery] string query, [FromQuery] int start = 0, [FromQuery] int limit = DefaultLimit)
        {
            if (!IsEnabled)
            {
                return NotFound();
            }

            if (string.IsNullOrWhiteSpace(query) || kind is not ("from" or "to" or "containing"))
            {
                return BadRequest();
            }

            var searchText = query.ToLowerInvariant();
            var matchingMessages = GetInboxMessages()
                .AsEnumerable()
                .Where(message =>
                {
                    var rawData = Encoding.Latin1.GetString(message.Data ?? Array.Empty<byte>());
                    var headers = ParseHeaders(rawData);
                    return kind switch
                    {
                        "from" => HeaderContains(headers, "From", searchText) ||
                                  (headers.ContainsKey("From") == false && Contains(message.From, searchText)),
                        "to" => HeaderContains(headers, "To", searchText) || Contains(message.To, searchText),
                        _ => rawData.Contains(searchText, StringComparison.OrdinalIgnoreCase) ||
                             Contains(message.Subject, searchText) ||
                             Contains(message.From, searchText) ||
                             Contains(message.To, searchText) ||
                             Contains(message.BodyText, searchText) ||
                             Contains(message.MimeMetadata, searchText)
                    };
                })
                .ToArray();
            var total = matchingMessages.Length;
            var messages = matchingMessages
                .Skip(Math.Max(start, 0))
                .Take(ClampLimit(limit))
                .Select(ToMailHogMessage)
                .ToArray();

            return Ok(new MailHogMessagesResult
            {
                Total = total,
                Count = messages.Length,
                Start = Math.Max(start, 0),
                Items = messages
            });
        }

        [HttpGet("v1/messages")]
        public IActionResult GetV1Messages()
        {
            if (!IsEnabled)
            {
                return NotFound();
            }

            return Ok(GetInboxMessages()
                .AsEnumerable()
                .Select(ToMailHogMessage)
                .ToArray());
        }

        [HttpGet("v1/messages/{id}")]
        public IActionResult GetV1Message(Guid id)
        {
            if (!IsEnabled)
            {
                return NotFound();
            }

            var message = GetInboxMessages().FirstOrDefault(candidate => candidate.Id == id);
            return message == null ? NotFound() : Ok(ToMailHogMessage(message));
        }

        [HttpDelete("v1/messages")]
        public async Task<IActionResult> DeleteV1Messages()
        {
            if (!IsEnabled)
            {
                return NotFound();
            }

            await messagesRepository.DeleteAllMessages(MailboxOptions.DEFAULTNAME);
            return Ok();
        }

        [HttpDelete("v1/messages/{id}")]
        public async Task<IActionResult> DeleteV1Message(Guid id)
        {
            if (!IsEnabled)
            {
                return NotFound();
            }

            if (GetInboxMessages().Any(message => message.Id == id))
            {
                await messagesRepository.DeleteMessage(id);
            }
            return Ok();
        }

        [HttpGet("v1/messages/{id}/download")]
        public IActionResult DownloadV1Message(Guid id)
        {
            if (!IsEnabled)
            {
                return NotFound();
            }

            var message = GetInboxMessages().FirstOrDefault(candidate => candidate.Id == id);
            if (message == null)
            {
                return NotFound();
            }

            return File(message.Data ?? Array.Empty<byte>(), "message/rfc822", $"{id}.eml");
        }

        [HttpGet("v1/messages/{id}/mime/part/{part}/download")]
        public async Task<IActionResult> DownloadV1MimePart(Guid id, int part)
        {
            if (!IsEnabled)
            {
                return NotFound();
            }

            var message = GetInboxMessages().FirstOrDefault(candidate => candidate.Id == id);
            if (message?.Data == null)
            {
                return NotFound();
            }

            using var stream = new MemoryStream(message.Data);
            var mimeMessage = await MimeMessage.LoadAsync(stream);
            var multipart = mimeMessage.Body as Multipart;
            if (multipart == null || part < 0 || part >= multipart.Count)
            {
                return NotFound();
            }

            if (multipart[part] is MimePart mimePart && mimePart.Content != null)
            {
                using var partStream = new MemoryStream();
                await mimePart.Content.DecodeToAsync(partStream);
                return File(partStream.ToArray(), mimePart.ContentType?.MimeType ?? "application/octet-stream");
            }

            using var entityStream = new MemoryStream();
            await multipart[part].WriteToAsync(entityStream);
            return File(entityStream.ToArray(), multipart[part].ContentType?.MimeType ?? "application/octet-stream");
        }

        private bool IsEnabled => configuration.GetValue<bool>("SMTP4DEV_MAILHOG_API_COMPATIBILITY");

        private IQueryable<Message> GetInboxMessages()
        {
            return messagesRepository.GetMessages(MailboxOptions.DEFAULTNAME, MailboxFolder.INBOX)
                .OrderByDescending(message => message.ReceivedDate)
                .ThenByDescending(message => message.Id);
        }

        private static int ClampLimit(int limit)
        {
            return limit <= 0 ? DefaultLimit : Math.Min(limit, MaxLimit);
        }

        private static bool HeaderContains(Dictionary<string, string[]> headers, string name, string searchText)
        {
            return headers.TryGetValue(name, out var values) &&
                   values.Any(value => Contains(value, searchText));
        }

        private static bool Contains(string value, string searchText)
        {
            return value?.Contains(searchText, StringComparison.OrdinalIgnoreCase) == true;
        }

        private static MailHogMessage ToMailHogMessage(Message message)
        {
            var data = message.Data ?? Array.Empty<byte>();
            var rawData = Encoding.Latin1.GetString(data);
            MimeMessage mimeMessage = null;
            if (string.IsNullOrEmpty(message.MimeParseError) && data.Length > 0)
            {
                using var stream = new MemoryStream(data);
                mimeMessage = MimeMessage.Load(stream);
            }

            Dictionary<string, string[]> headers;
            if (mimeMessage == null)
            {
                headers = ParseHeaders(rawData);
            }
            else
            {
                var allHeaders = mimeMessage.Headers.AsEnumerable();
                if (mimeMessage.Body != null)
                {
                    allHeaders = allHeaders.Concat(mimeMessage.Body.Headers);
                }
                headers = ToHeaderDictionary(allHeaders);
            }
            var content = ToContent(rawData, headers, mimeMessage?.Body as Multipart);
            var envelopeRecipients = SplitAddresses(message.To);

            return new MailHogMessage
            {
                Id = message.Id.ToString(),
                From = ToPath(message.From),
                To = envelopeRecipients.Select(ToPath).ToArray(),
                Content = content,
                Created = message.ReceivedDate,
                Mime = content.Mime,
                Raw = new MailHogRaw
                {
                    From = message.From ?? string.Empty,
                    To = envelopeRecipients,
                    Data = rawData,
                    Helo = message.Session?.ClientName ?? string.Empty
                }
            };
        }

        private static MailHogContent ToContent(string raw, Dictionary<string, string[]> headers, Multipart multipart)
        {
            var separator = FindHeaderSeparator(raw, out var separatorLength);
            var body = separator < 0 ? raw : raw[(separator + separatorLength)..];
            var content = new MailHogContent
            {
                Headers = headers,
                Body = body,
                Size = Encoding.Latin1.GetByteCount(raw)
            };

            if (multipart != null)
            {
                content.Mime = new MailHogMime
                {
                    Parts = multipart
                        .Select(entity => ToContent(entity))
                        .ToArray()
                };
            }

            return content;
        }

        private static MailHogContent ToContent(MimeEntity entity)
        {
            using var stream = new MemoryStream();
            entity.WriteTo(stream);
            var raw = Encoding.Latin1.GetString(stream.ToArray())
                .Replace("\r\n", "\n")
                .Replace("\n", "\r\n");
            return ToContent(raw, ToHeaderDictionary(entity.Headers), entity as Multipart);
        }

        private static Dictionary<string, string[]> ToHeaderDictionary(IEnumerable<Header> headers)
        {
            return headers
                .GroupBy(header => header.Field, StringComparer.OrdinalIgnoreCase)
                .ToDictionary(group => group.Key, group => group.Select(header => header.Value).ToArray(), StringComparer.OrdinalIgnoreCase);
        }

        private static Dictionary<string, string[]> ParseHeaders(string raw)
        {
            var separator = FindHeaderSeparator(raw, out _);
            var headerBlock = separator < 0 ? raw : raw[..separator];
            var result = new Dictionary<string, List<string>>(StringComparer.OrdinalIgnoreCase);
            string currentHeader = null;

            foreach (var line in headerBlock.Split(new[] { "\r\n", "\n" }, StringSplitOptions.None))
            {
                if ((line.StartsWith(' ') || line.StartsWith('\t')) && currentHeader != null)
                {
                    var values = result[currentHeader];
                    values[^1] += line;
                    continue;
                }

                var colon = line.IndexOf(':');
                if (colon <= 0)
                {
                    currentHeader = null;
                    continue;
                }

                currentHeader = line[..colon];
                if (!result.TryGetValue(currentHeader, out var currentValues))
                {
                    currentValues = new List<string>();
                    result.Add(currentHeader, currentValues);
                }

                currentValues.Add(line[(colon + 1)..].TrimStart());
            }

            return result.ToDictionary(header => header.Key, header => header.Value.ToArray(), StringComparer.OrdinalIgnoreCase);
        }

        private static int FindHeaderSeparator(string raw, out int separatorLength)
        {
            var separator = raw.IndexOf("\r\n\r\n", StringComparison.Ordinal);
            if (separator >= 0)
            {
                separatorLength = 4;
                return separator;
            }

            separator = raw.IndexOf("\n\n", StringComparison.Ordinal);
            separatorLength = separator >= 0 ? 2 : 0;
            return separator;
        }

        private static string[] SplitAddresses(string addresses)
        {
            return (addresses ?? string.Empty)
                .Split(',', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries);
        }

        private static MailHogPath ToPath(string address)
        {
            var normalizedAddress = (address ?? string.Empty).Trim().TrimStart('<').TrimEnd('>');
            var at = normalizedAddress.LastIndexOf('@');
            return new MailHogPath
            {
                Relays = Array.Empty<string>(),
                Mailbox = at < 0 ? normalizedAddress : normalizedAddress[..at],
                Domain = at < 0 ? string.Empty : normalizedAddress[(at + 1)..],
                Params = string.Empty
            };
        }

        private sealed class MailHogMessagesResult
        {
            [JsonPropertyName("total")]
            public int Total { get; init; }

            [JsonPropertyName("count")]
            public int Count { get; init; }

            [JsonPropertyName("start")]
            public int Start { get; init; }

            [JsonPropertyName("items")]
            public MailHogMessage[] Items { get; init; }
        }

        private sealed class MailHogMessage
        {
            [JsonPropertyName("ID")]
            public string Id { get; init; }

            [JsonPropertyName("From")]
            public MailHogPath From { get; init; }

            [JsonPropertyName("To")]
            public MailHogPath[] To { get; init; }

            [JsonPropertyName("Content")]
            public MailHogContent Content { get; init; }

            [JsonPropertyName("Created")]
            public DateTime Created { get; init; }

            [JsonPropertyName("MIME")]
            public MailHogMime Mime { get; init; }

            [JsonPropertyName("Raw")]
            public MailHogRaw Raw { get; init; }
        }

        private sealed class MailHogPath
        {
            [JsonPropertyName("Relays")]
            public string[] Relays { get; init; }

            [JsonPropertyName("Mailbox")]
            public string Mailbox { get; init; }

            [JsonPropertyName("Domain")]
            public string Domain { get; init; }

            [JsonPropertyName("Params")]
            public string Params { get; init; }
        }

        private sealed class MailHogContent
        {
            [JsonPropertyName("Headers")]
            public Dictionary<string, string[]> Headers { get; init; }

            [JsonPropertyName("Body")]
            public string Body { get; init; }

            [JsonPropertyName("Size")]
            public int Size { get; init; }

            [JsonPropertyName("MIME")]
            public MailHogMime Mime { get; set; }
        }

        private sealed class MailHogMime
        {
            [JsonPropertyName("Parts")]
            public MailHogContent[] Parts { get; init; }
        }

        private sealed class MailHogRaw
        {
            [JsonPropertyName("From")]
            public string From { get; init; }

            [JsonPropertyName("To")]
            public string[] To { get; init; }

            [JsonPropertyName("Data")]
            public string Data { get; init; }

            [JsonPropertyName("Helo")]
            public string Helo { get; init; }
        }
    }
}
