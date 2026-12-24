using System.Globalization;
using Microsoft.Data.Sqlite;
using Microsoft.EntityFrameworkCore;
using Namotion.Reflection;
using Rnwood.Smtp4dev.DbModel;

namespace Rnwood.Smtp4dev.Data
{
    public class Smtp4devDbContext : DbContext
    {
        public Smtp4devDbContext(DbContextOptions<Smtp4devDbContext> options)
            : base(options)
        {

        }


        protected override void OnModelCreating(ModelBuilder modelBuilder)
        {
            UtcDateTimeValueConverter.Apply(modelBuilder);

            modelBuilder.Entity<MessageRelay>()
                .HasOne(r => r.Message)
                .WithMany(x => x.Relays)
                .HasForeignKey(x => x.MessageId)
                .OnDelete(DeleteBehavior.Cascade)
                .IsRequired();

            // MailboxFolder relationships
            modelBuilder.Entity<Mailbox>()
                .HasMany<MailboxFolder>(m => m.MailboxFolders)
                .WithOne(f => f.Mailbox)
                .HasForeignKey(f => f.MailboxId)
                .OnDelete(DeleteBehavior.Cascade);

            modelBuilder.Entity<MailboxFolder>()
                .HasMany<Message>(f => f.Messages)
                .WithOne(m => m.MailboxFolder)
                .HasForeignKey(m => m.MailboxFolderId)
                .OnDelete(DeleteBehavior.Cascade);

            modelBuilder.Entity<MailboxFolder>()
                .HasIndex(f => new { f.MailboxId, f.Name })
                .IsUnique();

            // Keep legacy relationship for backwards compatibility
            modelBuilder.Entity<Mailbox>()
                .HasMany<Message>()
                    .WithOne(m => m.Mailbox)
                    .OnDelete(DeleteBehavior.Cascade);

            modelBuilder.Entity<Message>()
                .HasOne<Session>(x => x.Session)
               .WithMany()
                .OnDelete(DeleteBehavior.SetNull);

            // Message lists and trimming filter by folder/mailbox and order by ReceivedDate.
            // Without these, SQLite has to read every row (including the large Data blob) to sort.
            modelBuilder.Entity<Message>()
                .HasIndex(m => new { m.MailboxFolderId, m.ReceivedDate });

            // MailboxId is a shadow property, so it can only be referenced by name.
            modelBuilder.Entity<Message>()
                .HasIndex("MailboxId", nameof(Message.ReceivedDate));

            base.OnModelCreating(modelBuilder);
        }

        public DbSet<MessageRelay> MessageRelays { get; set; }
        public DbSet<Message> Messages { get; set; }
        public DbSet<Session> Sessions { get; set; }

        public DbSet<ImapState> ImapState { get; set; }

        public DbSet<Mailbox> Mailboxes { get; set; }
        public DbSet<MailboxFolder> MailboxFolders { get; set; }
    }
}