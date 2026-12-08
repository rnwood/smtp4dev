using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.Json;
using System.Text.Json.Serialization;
using System.Threading.Tasks;
using Microsoft.AspNetCore.Mvc;
using Microsoft.Extensions.Configuration;
using MimeKit;
using Rnwood.Smtp4dev.Data;
using Rnwood.Smtp4dev.DbModel;
using Rnwood.Smtp4dev.Server;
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
        private readonly ISmtp4devServer server;
        private readonly IConfiguration configuration;

        public MailHogApiCompatibilityController(
            IMessagesRepository messagesRepository,
            ISmtp4devServer server,
            IConfiguration configuration)
        {
            this.messagesRepository = messagesRepository;
            this.server = server;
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

        [HttpPost("v1/messages/{id}/release")]
        public async Task<IActionResult> ReleaseV1Message(Guid id)
        {
            if (!IsEnabled)
            {
                return NotFound();
            }

            MailHogReleaseRequest request;
            try
            {
                request = await JsonSerializer.DeserializeAsync<MailHogReleaseRequest>(
                    Request.Body,
                    new JsonSerializerOptions { PropertyNameCaseInsensitive = true });
            }
            catch (JsonException)
            {
                return BadRequest("The release request body must be valid JSON.");
            }

            return ReleaseV1Message(id, request);
        }

        [NonAction]
        public IActionResult ReleaseV1Message(Guid id, MailHogReleaseRequest request)
        {
            if (!IsEnabled)
            {
                return NotFound();
            }

            var message = GetInboxMessages(unTracked: false).FirstOrDefault(candidate => candidate.Id == id);
            if (message == null)
            {
                return NotFound();
            }

            if (request == null)
            {
                return BadRequest("A release configuration is required.");
            }

            var profile = ResolveOutgoingProfile(request);
            if (!string.IsNullOrWhiteSpace(request.Name) && profile == null)
            {
                return BadRequest($"MH_OUTGOING_SMTP does not contain a server named '{request.Name}'.");
            }

            var host = request.Host ?? profile?.Host;
            var port = request.Port ?? request.Post ?? profile?.Port;
            var email = request.Email ?? profile?.Email;

            if (string.IsNullOrWhiteSpace(host) || !port.HasValue || port.Value < 1 || port.Value > 65535 ||
                string.IsNullOrWhiteSpace(email))
            {
                return BadRequest("Release requires an SMTP host, port, and recipient email address.");
            }

            MailboxAddress recipient;
            try
            {
                recipient = MailboxAddress.Parse(email);
            }
            catch (ParseException)
            {
                return BadRequest("The release recipient email address is invalid.");
            }

            var relayOptions = new RelayOptions
            {
                SmtpServer = host,
                SmtpPort = port.Value,
                Login = request.Username ?? profile?.Username ?? string.Empty,
                Password = request.Password ?? profile?.Password ?? string.Empty,
                AuthenticationMechanism = request.Mechanism ?? profile?.Mechanism ?? string.Empty
            };
            var relayResult = server.TryRelayMessage(message, new[] { recipient }, relayOptions);

            if (relayResult.Exceptions.Any())
            {
                var relayErrorSummary = string.Join(". ", relayResult.Exceptions.Select(e => e.Key.Address + ": " + e.Value.Message));
                return Problem("Failed to release message: " + relayErrorSummary);
            }

            if (relayResult.WasRelayed)
            {
                foreach (var relay in relayResult.RelayRecipients)
                {
                    message.AddRelay(new MessageRelay { SendDate = relay.RelayDate, To = relay.Email });
                }

                messagesRepository.DbContext.SaveChanges();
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

        private IQueryable<Message> GetInboxMessages(bool unTracked = true)
        {
            return messagesRepository.GetMessages(MailboxOptions.DEFAULTNAME, MailboxFolder.INBOX, unTracked)
                .OrderByDescending(message => message.ReceivedDate)
                .ThenByDescending(message => message.Id);
        }

        private static int ClampLimit(int limit)
        {
            return limit <= 0 ? DefaultLimit : Math.Min(limit, MaxLimit);
        }

        private MailHogOutgoingSmtpProfile ResolveOutgoingProfile(MailHogReleaseRequest request)
        {
            if (string.IsNullOrWhiteSpace(request.Name) &&
                !string.IsNullOrWhiteSpace(request.Host) &&
                (request.Port.HasValue || request.Post.HasValue) &&
                !string.IsNullOrWhiteSpace(request.Email))
            {
                return null;
            }

            var path = configuration["MH_OUTGOING_SMTP"];
            if (string.IsNullOrWhiteSpace(path))
            {
                return null;
            }

            var profiles = JsonSerializer.Deserialize<Dictionary<string, MailHogOutgoingSmtpProfile>>(
                System.IO.File.ReadAllText(path),
                new JsonSerializerOptions { PropertyNameCaseInsensitive = true })
                ?? throw new JsonException("MH_OUTGOING_SMTP must contain a JSON object.");

            if (!string.IsNullOrWhiteSpace(request.Name))
            {
                var namedProfile = profiles.FirstOrDefault(profile =>
                    string.Equals(profile.Key, request.Name, StringComparison.OrdinalIgnoreCase) ||
                    string.Equals(profile.Value?.Name, request.Name, StringComparison.OrdinalIgnoreCase));
                return namedProfile.Value;
            }

            return profiles.Count == 1 ? profiles.Values.Single() : null;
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

        private sealed class MailHogOutgoingSmtpProfile
        {
            public string Name { get; init; }
            public string Host { get; init; }

            [JsonNumberHandling(JsonNumberHandling.AllowReadingFromString)]
            public int? Port { get; init; }

            public string Email { get; init; }
            public string Username { get; init; }
            public string Password { get; init; }
            public string Mechanism { get; init; }
        }
    }

    public sealed class MailHogReleaseRequest
    {
        [JsonPropertyName("host")]
        public string Host { get; init; }

        [JsonPropertyName("port")]
        [JsonNumberHandling(JsonNumberHandling.AllowReadingFromString)]
        public int? Port { get; init; }

        [JsonPropertyName("post")]
        [JsonNumberHandling(JsonNumberHandling.AllowReadingFromString)]
        public int? Post { get; init; }

        [JsonPropertyName("email")]
        public string Email { get; init; }

        [JsonPropertyName("username")]
        public string Username { get; init; }

        [JsonPropertyName("password")]
        public string Password { get; init; }

        [JsonPropertyName("mechanism")]
        public string Mechanism { get; init; }

        [JsonPropertyName("name")]
        public string Name { get; init; }
    }
}
