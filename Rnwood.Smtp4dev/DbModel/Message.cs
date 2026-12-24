using System;
using System.Collections.Generic;
using System.ComponentModel.DataAnnotations;
using System.Data.Entity.Core.Objects.DataClasses;

namespace Rnwood.Smtp4dev.DbModel
{
    public class Message
    {
        [Key] public Guid Id { get; set; }

        public long ImapUid { get; internal set; }

        public string From { get; set; }
        public string To { get; set; }
        public DateTime ReceivedDate { get; set; }

        public string Subject { get; set; }

        public byte[] Data { get; set; }

        public string MimeParseError { get; set; }
        
        public string SessionEncoding { get; set; }

        public Session Session { get; set; }

        public Mailbox Mailbox { get; set; }
        public Guid? MailboxFolderId { get; set; }
        public MailboxFolder MailboxFolder { get; set; }
        public int AttachmentCount { get; set; }

        public bool IsUnread { get; set; }
        public string RelayError { get; internal set; }

        public bool SecureConnection { get; set; }
        
        public bool? EightBitTransport { get; set; }
        
        public bool HasBareLineFeed { get; set; }

        /// <summary>
        /// Rspamd score, if the message was scored. Null when scoring is disabled or unavailable.
        /// </summary>
        public double? SpamScore { get; set; }

        /// <summary>
        /// Rspamd required score threshold at the time the message was scored.
        /// </summary>
        public double? SpamThreshold { get; set; }

        /// <summary>
        /// Whether Rspamd classified the message as spam.
        /// </summary>
        public bool? SpamIsSpam { get; set; }

        /// <summary>
        /// Rspamd recommended action (for example "no action", "add header" or "reject").
        /// </summary>
        public string SpamAction { get; set; }

        /// <summary>
        /// JSON array of Rspamd symbol names that were triggered.
        /// </summary>
        public string SpamRules { get; set; }

        /// <summary>
        /// JSON array of Rspamd symbols with their scores, highest score first.
        /// </summary>
        public string SpamSymbols { get; set; }

        /// <summary>
        /// JSON object of Rspamd action thresholds (for example greylist, add header, reject).
        /// </summary>
        public string SpamThresholds { get; set; }

        /// <summary>
        /// Current analysis status for the message (pending, partial, complete, failed, or null for not analysed).
        /// </summary>
        public string AnalysisStatus { get; set; }

        /// <summary>
        /// Rolled-up count of warnings/errors across all message analysis checks.
        /// </summary>
        public int AnalysisWarningCount { get; set; }

        /// <summary>
        /// Compact JSON roll-up summary used by the message list and real-time UI updates.
        /// </summary>
        public string AnalysisSummaryJson { get; set; }

        /// <summary>
        /// Full JSON results for each analysis check and unified findings.
        /// </summary>
        public string AnalysisResultsJson { get; set; }

        /// <summary>
        /// JSON metadata extracted from MIME message including CC recipients, attachment filenames, etc.
        /// </summary>
        public string MimeMetadata { get; set; }
        
        /// <summary>
        /// Plain text body content extracted from MIME message for searching
        /// </summary>
        public string BodyText { get; set; }

        public virtual List<MessageRelay> Relays { get; set; } = new List<MessageRelay>();
        public string DeliveredTo { get; set; }

        public void AddRelay(MessageRelay messageRelay)
        {
            messageRelay.Message = this;
            this.Relays.Add(messageRelay);
        }
    }
}