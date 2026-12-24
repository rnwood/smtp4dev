using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading.Tasks;
using Microsoft.EntityFrameworkCore;
using Rnwood.Smtp4dev.DbModel;
using Rnwood.Smtp4dev.DbModel.Projections;
using Rnwood.Smtp4dev.Hubs;
using Rnwood.Smtp4dev.Server;

namespace Rnwood.Smtp4dev.Data
{
    public class MessagesRepository : IMessagesRepository
    {
        private readonly ITaskQueue taskQueue;
        private readonly NotificationsHub notificationsHub;
        private readonly Smtp4devDbContext dbContext;

        public MessagesRepository(ITaskQueue taskQueue, NotificationsHub notificationsHub, Smtp4devDbContext dbContext)
        {
            this.taskQueue = taskQueue;
            this.notificationsHub = notificationsHub;
            this.dbContext = dbContext;
        }

        public Smtp4devDbContext DbContext => this.dbContext;

        public Task MarkAllMessagesRead(string mailbox)
        {
            return taskQueue.QueueTask(() =>
            {
                // More performant to bulk update but will need to test platform compat of SQLitePCLRaw.bundle_e_sqlite3 https://github.com/borisdj/EFCore.BulkExtensions
                var unReadMessages = dbContext.Messages.Where(m => m.Mailbox.Name == mailbox && m.IsUnread);
                foreach (var msg in unReadMessages)
                {
                    msg.IsUnread = false;
                }

                dbContext.SaveChanges();
                notificationsHub.OnMessagesChanged(mailbox).Wait();
            }, true);
        }

        public Task AddMessage(Message message)
        {
            return taskQueue.QueueTask(() =>
            {
                dbContext.Messages.Add(message);
                dbContext.SaveChanges();
                notificationsHub.OnMessagesChanged(message.Mailbox.Name).Wait();
            }, false);
        }

        public Task MarkMessageRead(Guid id)
        {
            return taskQueue.QueueTask(() =>
            {
                var message = dbContext.Messages.Include(m => m.Mailbox).FirstOrDefault(m => m.Id == id);
                if (message?.IsUnread != true) return;
                message.IsUnread = false;
                dbContext.SaveChanges();
                notificationsHub.OnMessagesChanged(message.Mailbox.Name).Wait();
            }, true);
        }

        public IQueryable<Message> GetAllMessages(bool unTracked = true)
        {
            var query = dbContext.Messages;
            return unTracked ? query.AsNoTracking() : query;
        }


        public IQueryable<Message> GetMessages(string mailboxName, string folderName, bool unTracked = true)
        {
            var query = dbContext.Messages
                .Where(m => m.Mailbox != null && m.Mailbox.Name == mailboxName && 
                            m.MailboxFolder.Name == folderName);
            return unTracked ? query.AsNoTracking() : query;
        }

        public IQueryable<MessageSummaryProjection> GetMessageSummaries(string mailboxName, string folderName)
        {
            // Resolve the folder(s) first and filter messages by folder ID only. Filtering via joins on
            // mailbox/folder names makes SQLite read and sort every message row of the mailbox, which
            // reads every message's Data blob (stored inline in the row) and is very slow on large DBs.
            // Filtering on MailboxFolderId lets it use IX_Messages_MailboxFolderId_ReceivedDate.
            List<Guid> folderIds = dbContext.MailboxFolders.AsNoTracking()
                .Where(f => f.Mailbox.Name == mailboxName && f.Name == folderName)
                .Select(f => f.Id)
                .ToList();

            IQueryable<Message> messages;
            if (folderIds.Count == 1)
            {
                // Normal case. A plain equality filter allows SQLite to read rows in index order and
                // stop after the requested page instead of sorting the whole folder.
                Guid folderId = folderIds[0];
                messages = dbContext.Messages.Where(m => m.MailboxFolderId == folderId);
            }
            else
            {
                // Mailbox names are not unique in the schema, so more than one folder can match.
                messages = dbContext.Messages.Where(m => m.MailboxFolderId.HasValue && folderIds.Contains(m.MailboxFolderId.Value));
            }

            return messages
                .Select(m => new MessageSummaryProjection()
                {
                    Id = m.Id,
                    From = m.From,
                    To = m.To,
                    Subject = m.Subject,
                    ReceivedDate = m.ReceivedDate,
                    AttachmentCount = m.AttachmentCount,
                    DeliveredTo = m.DeliveredTo,
                    IsRelayed = m.Relays.Count > 0,
                    IsUnread = m.IsUnread,
                    HasBareLineFeed = m.HasBareLineFeed,
                    MimeMetadata = m.MimeMetadata,
                    BodyText = m.BodyText
                }).AsNoTracking();
        }


        public Task DeleteMessage(Guid id)
        {
            return taskQueue.QueueTask(() =>
            {
                var message = dbContext.Messages.Include(m => m.Mailbox).FirstOrDefault(m => m.Id == id);

                if (message != null)
                {
                    dbContext.Messages.Remove(message);
                    dbContext.SaveChanges();
                    notificationsHub.OnMessagesChanged(message.Mailbox.Name).Wait();
                }
            }, true);
        }

        public Task DeleteAllMessages(string mailbox)
        {
            return taskQueue.QueueTask(() =>
            {
                dbContext.Messages.RemoveRange(dbContext.Messages.Where(m=> m.Mailbox.Name == mailbox));
                dbContext.SaveChanges();
                notificationsHub.OnMessagesChanged(mailbox).Wait();
            }, true);
        }

        public Task<Message> TryGetMessageById(Guid id, bool tracked)
        {
            return this.GetAllMessages(!tracked).SingleOrDefaultAsync(m => m.Id == id);
        }
        
    }
}