using Rnwood.Smtp4dev.Access;
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using Microsoft.AspNetCore.Mvc;
using Rnwood.Smtp4dev.ApiModel;
using System.Linq.Dynamic.Core;
using Microsoft.EntityFrameworkCore;
using Message = Rnwood.Smtp4dev.DbModel.Message;
using Rnwood.Smtp4dev.Server;
using Rnwood.Smtp4dev.Data;
using Rnwood.Smtp4dev.DbModel;
using NSwag.Annotations;
using Rnwood.Smtp4dev.Server.Settings;
using Org.BouncyCastle.Cms;
using StreamLib;
using System.Text;
using System.Text.Json;
using Microsoft.Extensions.Options;
using Rnwood.SmtpServer;
using Microsoft.AspNetCore.Http;
using MimeKit;
using HtmlAgilityPack;
using Serilog;

namespace Rnwood.Smtp4dev.Controllers
{
    [Route("api/[controller]")]
    [ApiController]
    [UseEtagFilterAttribute]
    public class MessagesController : Controller
    {
        private readonly ILogger log = Log.ForContext<MessagesController>();
        
        public MessagesController(IMessagesRepository messagesRepository, ISmtp4devServer server, MimeProcessingService mimeProcessingService,
            HarperService harperService = null, ServerHtmlChecksService htmlChecksService = null, IOptionsMonitor<Server.Settings.ServerOptions> serverOptions = null,
            MessageAnalysisQueue analysisQueue = null)
        {
            this.messagesRepository = messagesRepository;
            this.server = server;
            this.mimeProcessingService = mimeProcessingService;
            this.harperService = harperService;
            this.htmlChecksService = htmlChecksService;
            this.serverOptions = serverOptions;
            this.analysisQueue = analysisQueue;
        }

        private readonly IMessagesRepository messagesRepository;
        private readonly ISmtp4devServer server;
        private readonly MimeProcessingService mimeProcessingService;
        private readonly HarperService harperService;
        private readonly ServerHtmlChecksService htmlChecksService;
        private readonly IOptionsMonitor<Server.Settings.ServerOptions> serverOptions;
        private readonly MessageAnalysisQueue analysisQueue;

        /// <summary>
        /// Returns all new messages in the INBOX folder since the provided message ID. Returns only the summary without message content.
        /// </summary>
        /// <param name="lastSeenMessageId">If not specified all recently received messages will be returned up to the page limit.</param>
        /// <param name="mailboxName">Mailbox name. If not specified, defaults to the mailboxName with name 'Default'</param>
        /// <param name="pageSize">Max number of messages to retrieve. The most recent X are returned.</param>
        /// <returns></returns>
        [HttpGet("new")]
        [AllowMailboxUser(MailboxUserScope.Mailbox)]
        [SwaggerResponse(System.Net.HttpStatusCode.OK, typeof(MessageSummary[]), Description = "")]
        public MessageSummary[] GetNewSummaries(Guid? lastSeenMessageId, string mailboxName = MailboxOptions.DEFAULTNAME, int pageSize = 50)
        {
            return messagesRepository.GetMessageSummaries(mailboxName, MailboxFolder.INBOX)
                .OrderByDescending(m => m.ReceivedDate)
                .ThenByDescending(m => m.Id)
                .AsEnumerable()
                .TakeWhile(m => m.Id != lastSeenMessageId)
                .Select(m => new MessageSummary(m))
                .Take(pageSize)
                .ToArray();
        }

        /// <summary>
        /// Returns a list of message summaries including basic details but not the content.
        /// </summary>
        /// <param name="searchTerms">Case insensitive term to search for in subject, from, to, cc, body content, and attachment filenames</param>
        /// <param name="mailboxName">Mailbox name. If not specified, defaults to the mailboxName with name 'Default'</param>
        /// <param name="folderName">Folder name (for example INBOX or Sent). If not specified, defaults to INBOX.</param>
        /// <param name="sortColumn">Property name from response type to sort by</param>
        /// <param name="sortIsDescending">True if sort should be descending</param>
        /// <param name="page">Page number to retrieve</param>
        /// <param name="pageSize">Max number of items to retrieve</param>
        /// <returns></returns>
        [HttpGet]
        [AllowMailboxUser(MailboxUserScope.Mailbox)]
        [SwaggerResponse(System.Net.HttpStatusCode.OK, typeof(ApiModel.PagedResult<MessageSummary>), Description = "")]
        public ApiModel.PagedResult<MessageSummary> GetSummaries(string searchTerms, string mailboxName = MailboxOptions.DEFAULTNAME, string folderName = MailboxFolder.INBOX, string sortColumn = "receivedDate",
            bool sortIsDescending = true, int page = 1,
            int pageSize = 5)
        {
            IQueryable<DbModel.Projections.MessageSummaryProjection> query = messagesRepository.GetMessageSummaries(mailboxName, folderName);
             
            query = query.OrderBy(sortColumn + (sortIsDescending ? " DESC" : ""));

            if (!string.IsNullOrEmpty(searchTerms))
            {
                var searchTermsLower = searchTerms.ToLower();
                
                // Enhanced search using database fields - no need for message limits
                query = query.Where(m => 
                    // Basic fields
                    m.Subject.ToLower().Contains(searchTermsLower) ||
                    m.From.ToLower().Contains(searchTermsLower) ||
                    m.To.ToLower().Contains(searchTermsLower) ||
                    // Extended fields from database - need to access them through the Message entity
                    (m.MimeMetadata != null && m.MimeMetadata.ToLower().Contains(searchTermsLower)) ||
                    (m.BodyText != null && m.BodyText.ToLower().Contains(searchTermsLower))
                );
            }

            return query
                .Select(m => new MessageSummary(m))
                .GetPaged(page, pageSize);
        }

        private async Task<Message> GetDbMessage(Guid id, bool tracked)
        {
            return (await this.messagesRepository.TryGetMessageById(id, tracked)) ??
                   throw new FileNotFoundException($"Message with id {id} was not found.");
        }

        /// <summary>
        /// Returns the full message details for a message.
        /// </summary>
        /// <param name="id">The message ID to get.</param>
        /// <returns></returns>
        [HttpGet("{id}")]
        [AllowMailboxUser(MailboxUserScope.Message)]
        [SwaggerResponse(System.Net.HttpStatusCode.OK, typeof(ApiModel.Message), Description = "")]
        [SwaggerResponse(System.Net.HttpStatusCode.NotFound, typeof(void), Description = "If the message does not exist")]
        public async Task<ApiModel.Message> GetMessage(Guid id)
        {
            return new ApiModel.Message(await GetDbMessage(id, false));
        }

        private const int MAX_ATTACHMENT_SIZE = 10 * 1024 * 1024; // 10 MB per file
        
        private async Task<List<Server.AttachmentInfo>> ProcessAttachments(List<IFormFile> attachments)
        {
            if (attachments == null || attachments.Count == 0)
            {
                return null;
            }

            var attachmentInfos = new List<Server.AttachmentInfo>();
            foreach (var file in attachments)
            {
                // Validate file size
                if (file.Length > MAX_ATTACHMENT_SIZE)
                {
                    throw new ArgumentException($"Attachment '{file.FileName}' exceeds maximum size of {MAX_ATTACHMENT_SIZE / (1024 * 1024)} MB");
                }

                var memoryStream = new MemoryStream();
                try
                {
                    await file.CopyToAsync(memoryStream);
                    memoryStream.Position = 0;
                    
                    attachmentInfos.Add(new Server.AttachmentInfo
                    {
                        FileName = file.FileName,
                        ContentType = file.ContentType ?? "application/octet-stream",
                        Content = memoryStream
                    });
                }
                catch (Exception ex) when (ex is IOException || ex is ArgumentException)
                {
                    // Clean up on error
                    memoryStream.Dispose();
                    foreach (var info in attachmentInfos)
                    {
                        info.Content?.Dispose();
                    }
                    log.Error(ex, "Failed to process attachment: {fileName}", file.FileName);
                    throw;
                }
            }
            return attachmentInfos;
        }

        /// <summary>
        /// Replies to the message with the specified ID using the configured relay SMTP server.
        /// Accepts either text/html (for body only) or multipart/form-data (for body with optional attachments).
        /// </summary>
        /// <param name="id">The Id of the message to reply to</param>
        /// <param name="to">List of email addresses separated by commas</param>
        /// <param name="cc">List of email addresses separated by commas</param>
        /// <param name="bcc">List of email addresses separated by commas</param>
        /// <param name="from">Email address</param>
        /// <param name="deliverToAll">True if the message should be delivered to the CC and BCC recipients in addition to the TO recipients. When false, the message is only delivered to the TO recipients, but the message headers will show the specified other recipients.</param>
        /// <param name="subject">The subject of message</param>
        /// <param name="bodyHtml">HTML body content (when using multipart/form-data, or as body when using text/html)</param>
        /// <param name="attachments">Optional files to attach (when using multipart/form-data)</param>
        /// <returns></returns>
        [HttpPost("{id}/reply")]
        [Consumes("text/html", "multipart/form-data")]
        [SwaggerResponse(System.Net.HttpStatusCode.OK, typeof(void), Description = "")]
        [SwaggerResponse(System.Net.HttpStatusCode.NotFound, typeof(void), Description = "If the message does not exist")]
        [SwaggerResponse(System.Net.HttpStatusCode.InternalServerError, typeof(void), Description = "If message fails to send.")]
        public async Task<IActionResult> Reply(
            Guid id, 
            string to, 
            string cc, 
            string bcc, 
            string from, 
            bool deliverToAll, 
            string subject, 
            [FromForm] string bodyHtml = null,
            [FromForm] List<IFormFile> attachments = null)
        {
            // Handle different content types
            if (HttpContext.Request.ContentType?.StartsWith("text/html") == true)
            {
                bodyHtml = await HttpContext.Request.Body.ReadStringAsync(Encoding.UTF8);
            }

            var origMessage = new ApiModel.Message(await GetDbMessage(id, false));
            var origMessageId = origMessage.Headers.FirstOrDefault(h => h.Name.Equals("Message-Id", StringComparison.OrdinalIgnoreCase))?.Value ?? "";


            Dictionary<string, string> headers = new Dictionary<string, string>();
            headers["References"] = (
                origMessageId
                + " " +
                origMessage.Headers.FirstOrDefault(h => h.Name.Equals("References"))?.Value ?? "").Trim();

            if (!string.IsNullOrEmpty(origMessageId))
            {
                headers["In-Reply-To"] = origMessageId;
            }

            var toRecips = to?.Split(",", StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries) ?? [];
            var ccRecips = cc?.Split(",", StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries) ?? [];
            var bccRecips = bcc?.Split(",", StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries) ?? [];

            List<string> envelopeRecips = deliverToAll ? [.. toRecips, .. ccRecips, .. bccRecips] : [.. toRecips];

            // Process attachments if provided
            var attachmentInfos = await ProcessAttachments(attachments);

            this.server.Send(headers,
                toRecips,
                ccRecips,
                from, envelopeRecips.Distinct().ToArray(), subject, bodyHtml, attachmentInfos);

            return Ok();
        }

        /// <summary>
        /// Sends a message via the configured upstream/relay SMTP server.
        /// Accepts either text/html (for body only) or multipart/form-data (for body with optional attachments).
        /// </summary>
        /// <param name="to">List of email addresses separated by commas</param>
        /// <param name="cc">List of email addresses separated by commas</param>
        /// <param name="bcc">List of email addresses separated by commas</param>
        /// <param name="from">Email address</param>
        /// <param name="deliverToAll">True if the message should be delivered to the CC and BCC recipients in addition to the TO recipients. When false, the message is only delivered to the TO recipients, but the message headers will show the specified other recipients.</param>
        /// <param name="subject">The subject of message</param>
        /// <param name="bodyHtml">HTML body content (when using multipart/form-data)</param>
        /// <param name="attachments">Optional files to attach (when using multipart/form-data)</param>
        /// <returns></returns>
        [HttpPost("send")]
        [Consumes("text/html", "multipart/form-data")]
        [SwaggerResponse(System.Net.HttpStatusCode.OK, typeof(void), Description = "")]
        [SwaggerResponse(System.Net.HttpStatusCode.InternalServerError, typeof(void), Description = "If message fails to send.")]
        public async Task<IActionResult> Send(
            string to, 
            string cc, 
            string bcc, 
            string from, 
            bool deliverToAll, 
            string subject,
            [FromForm] string bodyHtml = null,
            [FromForm] List<IFormFile> attachments = null)
        {
            // Handle different content types
            if (HttpContext.Request.ContentType?.StartsWith("text/html") == true)
            {
                bodyHtml = await HttpContext.Request.Body.ReadStringAsync(Encoding.UTF8);
            }

            Dictionary<string, string> headers = new Dictionary<string, string>();
      
            var toRecips = to?.Split(",", StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries) ?? [];
            var ccRecips = cc?.Split(",", StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries) ?? [];
            var bccRecips = bcc?.Split(",", StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries) ?? [];

            List<string> envelopeRecips = deliverToAll ? [.. toRecips, .. ccRecips, .. bccRecips] : [.. toRecips];

            // Process attachments if provided
            var attachmentInfos = await ProcessAttachments(attachments);

            this.server.Send(headers,
                toRecips,
                ccRecips,
                from, envelopeRecips.Distinct().ToArray(), subject, bodyHtml, attachmentInfos);

            return Ok();
        }

        /// <summary>
        /// Marks a single message as read
        /// </summary>
        /// <param name="id">The ID of the message to mark read.</param>
        /// <returns></returns>
        [HttpPost("{id}/markRead")]
        [AllowMailboxUser(MailboxUserScope.Message)]
        [SwaggerResponse(System.Net.HttpStatusCode.OK, typeof(void), Description = "")]
        public Task MarkMessageRead(Guid id)
        {
            return messagesRepository.MarkMessageRead(id);
        }

        /// <summary>
        /// Marks all messages as read.
        /// </summary>
        /// <returns></returns>
        [HttpPost("markAllRead")]
        [AllowMailboxUser(MailboxUserScope.Mailbox)]
        [SwaggerResponse(System.Net.HttpStatusCode.OK, typeof(void), Description = "")]
        public Task MarkAllRead(string mailboxName = MailboxOptions.DEFAULTNAME)
        {
            return messagesRepository.MarkAllMessagesRead(mailboxName);
        }

        /// <summary>
        /// Downloads message in .eml (message/rfc822) format.
        /// </summary>
        /// <param name="id">The ID of the message to download</param>
        /// <returns></returns>
        [HttpGet("{id}/download")]
        [AllowMailboxUser(MailboxUserScope.Message)]
        [SwaggerResponse(System.Net.HttpStatusCode.OK, typeof(FileStreamResult), Description = "")]
        [SwaggerResponse(System.Net.HttpStatusCode.NotFound, typeof(void), Description = "If the message does not exist")]
        [ResponseCache(Location = ResponseCacheLocation.None, NoStore = true)]

        public async Task<FileStreamResult> DownloadMessage(Guid id)
        {
            Message result = await GetDbMessage(id, false);
            return new FileStreamResult(new MemoryStream(result.Data), "message/rfc822") { FileDownloadName = $"{id}.eml" };
        }
        /// <summary>
        /// Attempt to relay the specified message either to the original recipients or to those specified.
        /// </summary>
        /// <param name="id">The ID of the message to relay.</param>
        /// <param name="options"></param>
        /// <returns></returns>
        [HttpPost("{id}/relay")]
        public async Task<IActionResult> RelayMessage(Guid id, [FromBody] MessageRelayOptions options)
        {
            var message = await GetDbMessage(id, true);
            var relayResult = server.TryRelayMessage(message,
                options?.OverrideRecipientAddresses?.Length > 0
                    ? options?.OverrideRecipientAddresses.Select(a => MailboxAddress.Parse(a)).ToArray()
                    : null);

            if (relayResult.Exceptions.Any())
            {
                var relayErrorSummary = string.Join(". ", relayResult.Exceptions.Select(e => e.Key.Address + ": " + e.Value.Message));
                return Problem("Failed to relay to recipients: " + relayErrorSummary);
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

        /// <summary>
        /// Returns the MIME part contents for the specified message and part.
        /// </summary>
        /// <param name="id">Message ID</param>
        /// <param name="partid">Part ID</param>
        /// <param name="download">Whether to return the part as a downloadable attachment</param>
        /// <returns></returns>
        [HttpGet("{id}/part/{partid}/content")]
        [AllowMailboxUser(MailboxUserScope.Message)]
        [SwaggerResponse(System.Net.HttpStatusCode.OK, typeof(string), Description = "")]
        [SwaggerResponse(System.Net.HttpStatusCode.NotFound, typeof(void), Description = "If the message or part does not exist")]
        [ResponseCache(Location = ResponseCacheLocation.None, NoStore = true)]
        public async Task<FileStreamResult> GetPartContent(Guid id, string partid, bool download=false)
        {
            return ApiModel.Message.GetPartContent(await GetMessage(id), partid, download);
        }

        /// <summary>
        /// Returns the source text of MIME part contents for the specified message and part.
        /// </summary>
        /// <param name="id">Message ID</param>
        /// <param name="partid">Part ID</param>
        /// <returns></returns>
        [HttpGet("{id}/part/{partid}/source")]
        [AllowMailboxUser(MailboxUserScope.Message)]
        [SwaggerResponse(System.Net.HttpStatusCode.OK, typeof(string), Description = "")]
        [SwaggerResponse(System.Net.HttpStatusCode.NotFound, typeof(void), Description = "If the message or part does not exist")]
        [ResponseCache(Location = ResponseCacheLocation.None, NoStore = true)]
        public async Task<string> GetPartSource(Guid id, string partid)
        {
            return ApiModel.Message.GetPartContentAsText(await GetMessage(id), partid);
        }

        /// <summary>
        /// Returns the raw source of MIME part contents for the specified message and part.
        /// </summary>
        /// RAW source is before any content decoding steps like base64.
        /// <param name="id">Message ID</param>
        /// <param name="partid">Part ID</param>
        /// <returns></returns>
        [HttpGet("{id}/part/{partid}/raw")]
        [AllowMailboxUser(MailboxUserScope.Message)]
        [SwaggerResponse(System.Net.HttpStatusCode.OK, typeof(string), Description = "")]
        [SwaggerResponse(System.Net.HttpStatusCode.NotFound, typeof(void), Description = "If the message or part does not exist")]
        [ResponseCache(Location = ResponseCacheLocation.None, NoStore = true)]
        public async Task<string> GetPartSourceRaw(Guid id, string partid)
        {
            return ApiModel.Message.GetPartSource(await GetMessage(id), partid);
        }

        /// <summary>
        /// Returns the rolled-up analysis result for the message, including spam, grammar, HTML compatibility,
        /// HTML validation and MIME findings. Queues analysis if it has not started yet.
        /// </summary>
        [HttpGet("{id}/analysis")]
        [AllowMailboxUser(MailboxUserScope.Message)]
        [SwaggerResponse(System.Net.HttpStatusCode.OK, typeof(MessageAnalysisDetails), Description = "")]
        [SwaggerResponse(System.Net.HttpStatusCode.NotFound, typeof(void), Description = "If the message does not exist")]
        [ResponseCache(Location = ResponseCacheLocation.None, NoStore = true)]
        public async Task<ActionResult<MessageAnalysisDetails>> GetMessageAnalysis(Guid id)
        {
            var dbMessage = await messagesRepository.TryGetMessageById(id, false);
            if (dbMessage == null)
            {
                return NotFound();
            }

            string status = dbMessage.AnalysisStatus;
            if (string.IsNullOrWhiteSpace(status) || status == AnalysisStatuses.NotAnalyzed || status == AnalysisStatuses.Pending)
            {
                if (analysisQueue != null)
                {
                    analysisQueue.Enqueue(id);
                    status = AnalysisStatuses.Pending;
                }
            }

            return Ok(MessageAnalysisJson.BuildDetails(dbMessage, status));
        }

        /// <summary>
        /// Queues (or re-queues) analysis for the message.
        /// </summary>
        [HttpPost("{id}/analysis")]
        [AllowMailboxUser(MailboxUserScope.Message)]
        [SwaggerResponse(System.Net.HttpStatusCode.Accepted, typeof(MessageAnalysisDetails), Description = "Analysis queued")]
        [SwaggerResponse(System.Net.HttpStatusCode.NotFound, typeof(void), Description = "If the message does not exist")]
        [ResponseCache(Location = ResponseCacheLocation.None, NoStore = true)]
        public async Task<ActionResult<MessageAnalysisDetails>> QueueMessageAnalysis(Guid id)
        {
            var dbMessage = await messagesRepository.TryGetMessageById(id, true);
            if (dbMessage == null)
            {
                return NotFound();
            }

            string previousStatus = dbMessage.AnalysisStatus;
            string previousSummary = dbMessage.AnalysisSummaryJson;
            string previousResults = dbMessage.AnalysisResultsJson;
            int previousWarningCount = dbMessage.AnalysisWarningCount;

            dbMessage.AnalysisStatus = AnalysisStatuses.Pending;
            dbMessage.AnalysisSummaryJson = null;
            dbMessage.AnalysisResultsJson = null;
            dbMessage.AnalysisWarningCount = 0;
            if (messagesRepository.DbContext != null)
            {
                await messagesRepository.DbContext.SaveChangesAsync();
            }

            bool queued = analysisQueue == null || analysisQueue.Enqueue(id, forceRerun: true);
            if (!queued)
            {
                dbMessage.AnalysisStatus = previousStatus;
                dbMessage.AnalysisSummaryJson = previousSummary;
                dbMessage.AnalysisResultsJson = previousResults;
                dbMessage.AnalysisWarningCount = previousWarningCount;
                if (messagesRepository.DbContext != null)
                {
                    await messagesRepository.DbContext.SaveChangesAsync();
                }

                return new ObjectResult("The background analysis queue is unavailable.") { StatusCode = 503 };
            }

            return Accepted(MessageAnalysisJson.BuildDetails(dbMessage, AnalysisStatuses.Pending));
        }

        /// <summary>
        /// Checks the message body grammar with the bundled Harper WebAssembly runtime.
        /// </summary>
        [HttpGet("{id}/grammar")]
        [AllowMailboxUser(MailboxUserScope.Message)]
        [SwaggerResponse(System.Net.HttpStatusCode.OK, typeof(HarperScanResult), Description = "")]
        [SwaggerResponse(System.Net.HttpStatusCode.NotFound, typeof(void), Description = "If the message does not exist")]
        [ResponseCache(Location = ResponseCacheLocation.None, NoStore = true)]
        public async Task<ActionResult<HarperScanResult>> GetMessageGrammar(Guid id)
        {
            var dbMessage = await messagesRepository.TryGetMessageById(id, false);
            if (dbMessage == null)
            {
                return NotFound();
            }

            if (harperService == null)
            {
                return Ok(new HarperScanResult
                {
                    Status = "unavailable",
                    Error = "The bundled Harper WASI grammar runtime is not available."
                });
            }

            var apiMessage = new ApiModel.Message(dbMessage);
            string text = apiMessage.MimeMessage != null
                ? mimeProcessingService.ExtractBodyText(apiMessage.MimeMessage)
                : Encoding.UTF8.GetString(dbMessage.Data ?? Array.Empty<byte>());

            return Ok(await harperService.CheckAsync(text));
        }

        /// <summary>
        /// Checks the HTML body compatibility using the server-side HTML compatibility checker.
        /// </summary>
        [HttpGet("{id}/html-compatibility")]
        [AllowMailboxUser(MailboxUserScope.Message)]
        [SwaggerResponse(System.Net.HttpStatusCode.OK, typeof(List<HtmlCompatibilityWarning>), Description = "")]
        [SwaggerResponse(System.Net.HttpStatusCode.NotFound, typeof(void), Description = "If the message does not exist")]
        [ResponseCache(Location = ResponseCacheLocation.None, NoStore = true)]
        public async Task<ActionResult<List<HtmlCompatibilityWarning>>> GetMessageHtmlCompatibility(Guid id)
        {
            var dbMessage = await messagesRepository.TryGetMessageById(id, false);
            if (dbMessage == null)
            {
                return NotFound();
            }

            var apiMessage = new ApiModel.Message(dbMessage);
            if (!apiMessage.HasHtmlBody || htmlChecksService == null || serverOptions?.CurrentValue.DisableHtmlCompatibilityCheck == true)
            {
                return Ok(new List<HtmlCompatibilityWarning>());
            }

            string html = apiMessage.MimeMessage?.HtmlBody ?? "";
            return Ok(await htmlChecksService.CheckCompatibilityAsync(html));
        }

        /// <summary>
        /// Validates the HTML body using the server-side HTML validator.
        /// </summary>
        [HttpGet("{id}/html-validation")]
        [AllowMailboxUser(MailboxUserScope.Message)]
        [SwaggerResponse(System.Net.HttpStatusCode.OK, typeof(object), Description = "")]
        [SwaggerResponse(System.Net.HttpStatusCode.NotFound, typeof(void), Description = "If the message does not exist")]
        [ResponseCache(Location = ResponseCacheLocation.None, NoStore = true)]
        public async Task<ActionResult<JsonElement>> GetMessageHtmlValidation(Guid id)
        {
            var dbMessage = await messagesRepository.TryGetMessageById(id, false);
            if (dbMessage == null)
            {
                return NotFound();
            }

            var apiMessage = new ApiModel.Message(dbMessage);
            if (!apiMessage.HasHtmlBody || htmlChecksService == null || serverOptions?.CurrentValue.DisableHtmlValidation == true)
            {
                using var empty = JsonDocument.Parse("[]");
                return Ok(empty.RootElement.Clone());
            }

            string html = apiMessage.MimeMessage?.HtmlBody ?? "";
            string config = serverOptions?.CurrentValue.HtmlValidateConfig ?? "{}";
            return Ok(await htmlChecksService.ValidateHtmlAsync(html, config));
        }

        /// <summary>
        /// Returns the raw source text of the specified message.
        /// </summary>
        /// RAW source is before any content decoding steps like base64.
        /// <param name="id">Message ID</param>
        /// <returns></returns>
        [HttpGet("{id}/raw")]
        [AllowMailboxUser(MailboxUserScope.Message)]
        [ResponseCache(Location = ResponseCacheLocation.None, NoStore = true)]
        [SwaggerResponse(System.Net.HttpStatusCode.OK, typeof(string), Description = "")]
        [SwaggerResponse(System.Net.HttpStatusCode.NotFound, typeof(void), Description = "If the message does not exist")]
        public async Task<string> GetMessageSourceRaw(Guid id)
        {
            ApiModel.Message message = await GetMessage(id);
            var encoding = message.MimeMessage?.Body?.ContentType.CharsetEncoding ?? ApiModel.Message.GetSessionEncodingOrAssumed(message);
            return encoding.GetString(message.Data);
        }

        /// <summary>
        /// Returns the source text of the specified message.
        /// </summary>
        /// <param name="id">Message ID</param>
        /// <returns></returns>
        [HttpGet("{id}/source")]
        [AllowMailboxUser(MailboxUserScope.Message)]
        [SwaggerResponse(System.Net.HttpStatusCode.OK, typeof(string), Description = "")]
        [SwaggerResponse(System.Net.HttpStatusCode.NotFound, typeof(void), Description = "If the message does not exist")]
        [ResponseCache(Location = ResponseCacheLocation.None, NoStore = true)]
        public async Task<string> GetMessageSource(Guid id)
        {
            ApiModel.Message message = await GetMessage(id);

            return message.MimeMessage?.HtmlBody ?? message.MimeMessage?.TextBody ?? "";
        }

        /// <summary>
        /// Returns the plain text body of the specified message if one exists.
        /// </summary>
        /// <param name="id">The ID of the message to get body of.</param>
        /// <returns></returns>
        [HttpGet("{id}/plaintext")]
        [AllowMailboxUser(MailboxUserScope.Message)]
        [SwaggerResponse(System.Net.HttpStatusCode.OK, typeof(string), Description = "")]
        [SwaggerResponse(System.Net.HttpStatusCode.NotFound, typeof(void), Description = "If the message or part does not exist")]
        [ResponseCache(Location = ResponseCacheLocation.None, NoStore = true)]
        public async Task<ActionResult<string>> GetMessagePlainText(Guid id)
        {
            ApiModel.Message message = await GetMessage(id);

            if (message.MimeMessage == null)
            {
                return Content(ApiModel.Message.GetSessionEncodingOrAssumed(message).GetString(message.Data));
            }

            string plaintext = message.MimeMessage?.TextBody;
            if (plaintext == null)
            {
                return NotFound("MIME message does not have a plain text body");
            }

            return plaintext;
        }

        /// <summary>
        /// Returns the HTML text body of the specified message if one exists.
        /// </summary>
        /// <param name="id">The ID of the message to get body of.</param>
        /// <returns></returns>

        [HttpGet("{id}/html")]
        [AllowMailboxUser(MailboxUserScope.Message)]

        [SwaggerResponse(System.Net.HttpStatusCode.OK, typeof(string), Description = "")]
        [SwaggerResponse(System.Net.HttpStatusCode.NotFound, typeof(void), Description = "If the message or part does not exist")]
        [ResponseCache(Location = ResponseCacheLocation.None, NoStore = true)]
        public async Task<ActionResult<string>> GetMessageHtml(Guid id)
        {
            ApiModel.Message message = await GetMessage(id);

            string html = message.MimeMessage?.HtmlBody;

            if (html == null)
            {
                return NotFound("Message does not have a HTML body");
            }

            HtmlDocument doc = new HtmlDocument();
            doc.LoadHtml(html);


            HtmlNodeCollection imageElements = doc.DocumentNode.SelectNodes("//img[starts-with(@src, 'cid:')]");

            if (imageElements != null)
            {
                foreach (HtmlNode imageElement in imageElements)
                {
                    string cid = imageElement.Attributes["src"].Value.Replace("cid:", "", StringComparison.OrdinalIgnoreCase);

                    var part = message.Parts.Flatten(p => p.ChildParts).FirstOrDefault(p => p.ContentId == cid);

                    imageElement.Attributes["src"].Value = $"api/Messages/{id.ToString()}/part/{part?.Id ?? "notfound"}/content";
                }
            }

            return doc.DocumentNode.OuterHtml;
        }

        /// <summary>
        /// Deletes the specified message.
        /// </summary>
        /// <param name="id">Message ID</param>
        /// <returns></returns>
        [HttpDelete("{id}")]
        [AllowMailboxUser(MailboxUserScope.Message)]
        [SwaggerResponse(System.Net.HttpStatusCode.OK, typeof(void), Description = "")]
        public async Task Delete(Guid id)
        {
            log.Information("Deleting message. MessageId: {messageId}", id);
            await messagesRepository.DeleteMessage(id);
        }

        /// <summary>
        /// Imports a single EML file as a new message.
        /// </summary>
        /// <param name="mailboxName">Mailbox name to import the message into</param>
        /// <returns>The ID of the imported message</returns>
        [HttpPut]
        [Consumes("message/rfc822")]
        [SwaggerResponse(System.Net.HttpStatusCode.OK, typeof(Guid), Description = "ID of the imported message")]
        [SwaggerResponse(System.Net.HttpStatusCode.BadRequest, typeof(void), Description = "If the EML content is invalid")]
        public async Task<ActionResult<Guid>> ImportMessage(string mailboxName = MailboxOptions.DEFAULTNAME)
        {
            try
            {
                // Read EML content from request body
                byte[] emlData;
                using (var stream = new MemoryStream())
                {
                    await HttpContext.Request.Body.CopyToAsync(stream);
                    emlData = stream.ToArray();
                }

                if (emlData.Length == 0)
                {
                    return BadRequest("EML content is empty");
                }

                // Parse EML file using MimeKit to extract basic info  
                using var emlStream = new MemoryStream(emlData);
                var mimeMessage = await MimeMessage.LoadAsync(emlStream);
                
                // Create ImportedMessage instance
                var importedMessage = new ImportedMessage(emlData);

                // Extract recipients from the EML file
                var recipients = new List<string>();
                if (mimeMessage.To?.Any() == true)
                {
                    recipients.AddRange(mimeMessage.To.OfType<MailboxAddress>().Select(a => a.Address));
                }
                if (mimeMessage.Cc?.Any() == true)
                {
                    recipients.AddRange(mimeMessage.Cc.OfType<MailboxAddress>().Select(a => a.Address));
                }
                if (mimeMessage.Bcc?.Any() == true)
                {
                    recipients.AddRange(mimeMessage.Bcc.OfType<MailboxAddress>().Select(a => a.Address));
                }

                // If no recipients found, use a default one
                if (!recipients.Any())
                {
                    recipients.Add("imported@localhost");
                }

                // Set up the ImportedMessage properties
                foreach (var recipient in recipients)
                {
                    importedMessage.AddRecipient(recipient);
                }
                importedMessage.From = mimeMessage.From?.OfType<MailboxAddress>().FirstOrDefault()?.Address ?? "imported@localhost";

                // Convert using existing MessageConverter
                var messageConverter = new MessageConverter(mimeProcessingService);
                var dbMessage = await messageConverter.ConvertAsync(importedMessage, recipients.ToArray());

                // Set the mailbox
                var dbContext = messagesRepository.DbContext;
                var mailbox = await dbContext.Mailboxes.FirstOrDefaultAsync(m => m.Name == mailboxName);
                if (mailbox == null)
                {
                    mailbox = new Mailbox { Name = mailboxName };
                    dbContext.Mailboxes.Add(mailbox);
                    await dbContext.SaveChangesAsync();
                }

                dbMessage.Mailbox = mailbox;
                dbMessage.MailboxFolder = await dbContext.MailboxFolders.FirstOrDefaultAsync(f => f.Mailbox.Name == mailboxName && f.Name == MailboxFolder.INBOX);
                dbMessage.IsUnread = true;

                dbMessage.ImapUid = ImapUidAllocator.AllocateNextUid(dbContext);

                // Add to database first so the imported message appears immediately; analysis runs in the background.
                dbContext.Messages.Add(dbMessage);
                await dbContext.SaveChangesAsync();
                analysisQueue?.Enqueue(dbMessage.Id);

                return Ok(dbMessage.Id);
            }
            catch (Exception ex)
            {
                log.Error(ex, "Failed to import EML file. ExceptionType: {exceptionType}", ex.GetType().Name);
                return BadRequest($"Failed to import EML: {ex.Message}");
            }
        }


        /// <summary>
        /// Deletes all messages.
        /// </summary>
        /// <returns></returns>
        [HttpDelete("*")]
        [AllowMailboxUser(MailboxUserScope.Mailbox)]
        [SwaggerResponse(System.Net.HttpStatusCode.OK, typeof(void), Description = "")]
        public async Task DeleteAll(string mailboxName = MailboxOptions.DEFAULTNAME)
        {
            log.Information("Deleting all messages. Mailbox: {mailboxName}", mailboxName);
            await messagesRepository.DeleteAllMessages(mailboxName);
        }

        /// <summary>
        /// Returns available folders for the specified mailbox.
        /// </summary>
        /// <param name="mailboxName">Mailbox name. If not specified, defaults to the mailboxName with name 'Default'</param>
        /// <returns></returns>
        [HttpGet("folders")]
        [AllowMailboxUser(MailboxUserScope.Mailbox)]
        [SwaggerResponse(System.Net.HttpStatusCode.OK, typeof(string[]), Description = "")]
        public string[] GetFolders(string mailboxName = MailboxOptions.DEFAULTNAME)
        {
            using var dbContext = messagesRepository.DbContext;
            return dbContext.MailboxFolders
                .Where(f => f.Mailbox.Name == mailboxName)
                .Select(f => f.Name)
                .OrderBy(f => f == MailboxFolder.INBOX ? 0 : f == MailboxFolder.SENT ? 1 : 2).ThenBy(f => f)
                .ToArray();
        }
    }
}