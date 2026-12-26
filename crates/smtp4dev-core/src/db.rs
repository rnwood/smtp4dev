//! SQLite storage layer. Schema, migrations, GUID/date formatting and table names match the
//! EF Core schema exactly so existing smtp4dev databases can be opened in place by both versions.
use anyhow::{anyhow, bail, Context, Result};
use chrono::{DateTime, NaiveDateTime, TimeZone, Utc};
use parking_lot::Mutex;
use rusqlite::{params, Connection, OptionalExtension, Row};
use std::path::{Path, PathBuf};
use uuid::Uuid;

pub const PRODUCT_VERSION: &str = "10.0.16";

pub const MIGRATIONS: &[&str] = &[
    "20181020095712_InitialCreate",
    "20181021072518_AddSessionToMessageReln",
    "20181021105259_AddSessionStartData",
    "20181022132948_AddSessionErrorInfo",
    "20181022163054_AddAttachmentCount",
    "20190310130227_AddMessageUnreadFlag",
    "20200904135503_AddRelayError",
    "20200924120747_AddImapState",
    "20210211134331_AddMessageSecurity",
    "20210731045851_UTCTimeMigration",
    "20210807032903_MessageRelay",
    "20210901140449_Fix_Messages_PK",
    "20240308081358_AddSessionEncoding",
    "20240309084542_AddMessageEightBitTransport",
    "20240425190525_AddMailboxes",
    "20240511110456_AddDeliveredTo",
    "20240515191815_FixSessionMessageCascasing",
    "20250908191900_AddBareLineFeedDetection",
    "20250909000000_AddSessionWarnings",
    "20250910000000_AddMailboxFolders",
    "20250912000000_AddMimeMetadataAndBodyText",
    "20261103111652_EnforceUniqueMailboxFolderNames",
    "20261224093654_AddRspamdSpamScoring",
    "20261224175326_AddSpamScoringDetails",
    "20261224182406_AddSpamThresholds",
    "20261224214644_AddMessageAnalysis",
];

const SCHEMA_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS "ImapState" (
    "Id" TEXT NOT NULL CONSTRAINT "PK_ImapState" PRIMARY KEY,
    "LastUid" INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS "Mailboxes" (
    "Id" TEXT NOT NULL CONSTRAINT "PK_Mailbox" PRIMARY KEY,
    "Name" TEXT NULL
);
CREATE TABLE IF NOT EXISTS "MailboxFolders" (
    "Id" TEXT NOT NULL CONSTRAINT "PK_MailboxFolders" PRIMARY KEY,
    "Name" TEXT NULL,
    "MailboxId" TEXT NOT NULL,
    CONSTRAINT "FK_MailboxFolders_Mailboxes_MailboxId" FOREIGN KEY ("MailboxId") REFERENCES "Mailboxes" ("Id") ON DELETE CASCADE
);
CREATE TABLE IF NOT EXISTS "Sessions" (
    "Id" TEXT NOT NULL CONSTRAINT "PK_Sessions" PRIMARY KEY,
    "Log" TEXT NULL,
    "NumberOfMessages" INTEGER NOT NULL,
    "ClientAddress" TEXT NULL,
    "ClientName" TEXT NULL,
    "EndDate" TEXT NULL,
    "StartDate" TEXT NOT NULL,
    "SessionError" TEXT NULL,
    "SessionErrorType" INTEGER NULL,
    "HasBareLineFeed" INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS "Messages" (
    "Id" TEXT NOT NULL CONSTRAINT "PK_Messages" PRIMARY KEY,
    "AttachmentCount" INTEGER NOT NULL,
    "Data" BLOB NULL,
    "DeliveredTo" TEXT NULL,
    "EightBitTransport" INTEGER NULL,
    "From" TEXT NULL,
    "HasBareLineFeed" INTEGER NOT NULL,
    "ImapUid" INTEGER NOT NULL,
    "IsUnread" INTEGER NOT NULL,
    "MailboxFolderId" TEXT NULL,
    "MailboxId" TEXT NULL,
    "MimeParseError" TEXT NULL,
    "ReceivedDate" TEXT NOT NULL,
    "RelayError" TEXT NULL,
    "SecureConnection" INTEGER NOT NULL,
    "SessionEncoding" TEXT NULL,
    "SessionId" TEXT NULL,
    "Subject" TEXT NULL,
    "To" TEXT NULL,
    "MimeMetadata" TEXT NULL,
    "BodyText" TEXT NULL,
    "SpamIsSpam" INTEGER NULL,
    "SpamRules" TEXT NULL,
    "SpamScore" REAL NULL,
    "SpamThreshold" REAL NULL,
    "SpamAction" TEXT NULL,
    "SpamSymbols" TEXT NULL,
    "SpamThresholds" TEXT NULL,
    "AnalysisResultsJson" TEXT NULL,
    "AnalysisStatus" TEXT NULL,
    "AnalysisSummaryJson" TEXT NULL,
    "AnalysisWarningCount" INTEGER NOT NULL DEFAULT 0,
    CONSTRAINT "FK_Messages_MailboxFolders_MailboxFolderId" FOREIGN KEY ("MailboxFolderId") REFERENCES "MailboxFolders" ("Id") ON DELETE CASCADE,
    CONSTRAINT "FK_Messages_Mailboxes_MailboxId" FOREIGN KEY ("MailboxId") REFERENCES "Mailboxes" ("Id") ON DELETE CASCADE,
    CONSTRAINT "FK_Messages_Sessions_SessionId" FOREIGN KEY ("SessionId") REFERENCES "Sessions" ("Id") ON DELETE SET NULL
);
CREATE TABLE IF NOT EXISTS "MessageRelays" (
    "Id" TEXT NOT NULL CONSTRAINT "PK_MessageRelays" PRIMARY KEY,
    "MessageId" TEXT NOT NULL,
    "To" TEXT NULL,
    "SendDate" TEXT NOT NULL,
    CONSTRAINT "FK_MessageRelays_Messages_MessageId" FOREIGN KEY ("MessageId") REFERENCES "Messages" ("Id") ON DELETE CASCADE
);
CREATE TABLE IF NOT EXISTS "__EFMigrationsHistory" (
    "MigrationId" TEXT NOT NULL CONSTRAINT "PK___EFMigrationsHistory" PRIMARY KEY,
    "ProductVersion" TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS "__EFMigrationsLock" (
    "Id" INTEGER NOT NULL CONSTRAINT "PK___EFMigrationsLock" PRIMARY KEY,
    "Timestamp" TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS "IX_MessageRelays_MessageId" ON "MessageRelays" ("MessageId");
CREATE INDEX IF NOT EXISTS "IX_Messages_MailboxFolderId" ON "Messages" ("MailboxFolderId");
CREATE INDEX IF NOT EXISTS "IX_Messages_MailboxId" ON "Messages" ("MailboxId");
CREATE INDEX IF NOT EXISTS "IX_Messages_SessionId" ON "Messages" ("SessionId");
"#;

#[derive(Debug, Clone, Default)]
pub struct MessageDb {
    pub id: Uuid,
    pub imap_uid: i64,
    pub from: Option<String>,
    pub to: Option<String>,
    pub received_date: DateTime<Utc>,
    pub subject: Option<String>,
    pub data: Vec<u8>,
    pub mime_parse_error: Option<String>,
    pub session_encoding: Option<String>,
    pub session_id: Option<Uuid>,
    pub mailbox_id: Option<Uuid>,
    pub mailbox_name: Option<String>,
    pub mailbox_folder_id: Option<Uuid>,
    pub mailbox_folder_name: Option<String>,
    pub attachment_count: i32,
    pub is_unread: bool,
    pub relay_error: Option<String>,
    pub secure_connection: bool,
    pub eight_bit_transport: Option<bool>,
    pub has_bare_line_feed: bool,
    pub delivered_to: Option<String>,
    pub mime_metadata: Option<String>,
    pub body_text: Option<String>,
    pub spam_score: Option<f64>,
    pub spam_threshold: Option<f64>,
    pub spam_is_spam: Option<bool>,
    pub spam_action: Option<String>,
    pub spam_rules: Option<String>,
    pub spam_symbols: Option<String>,
    pub spam_thresholds: Option<String>,
    pub analysis_status: Option<String>,
    pub analysis_warning_count: i32,
    pub analysis_summary_json: Option<String>,
    pub analysis_results_json: Option<String>,
    pub is_relayed: bool,
}

#[derive(Debug, Clone, Default)]
pub struct NewMessage {
    pub id: Uuid,
    pub imap_uid: i64,
    pub from: Option<String>,
    pub to: String,
    pub received_date: DateTime<Utc>,
    pub subject: Option<String>,
    pub data: Vec<u8>,
    pub mime_parse_error: Option<String>,
    pub session_encoding: Option<String>,
    pub session_id: Option<Uuid>,
    pub mailbox_id: Uuid,
    pub mailbox_folder_id: Option<Uuid>,
    pub attachment_count: i32,
    pub is_unread: bool,
    pub relay_error: Option<String>,
    pub secure_connection: bool,
    pub eight_bit_transport: Option<bool>,
    pub has_bare_line_feed: bool,
    pub delivered_to: String,
    pub mime_metadata: Option<String>,
    pub body_text: Option<String>,
    pub analysis_status: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct SpamUpdate {
    pub score: Option<f64>,
    pub threshold: Option<f64>,
    pub is_spam: Option<bool>,
    pub action: Option<String>,
    pub rules: Option<String>,
    pub symbols: Option<String>,
    pub thresholds: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct SessionDb {
    pub id: Uuid,
    pub log: Option<String>,
    pub client_address: Option<String>,
    pub client_name: Option<String>,
    pub end_date: Option<DateTime<Utc>>,
    pub start_date: DateTime<Utc>,
    pub number_of_messages: i32,
    pub session_error: Option<String>,
    pub session_error_type: Option<i32>,
    pub has_bare_line_feed: bool,
}

#[derive(Debug, Clone)]
pub struct MessageQuery {
    pub mailbox_name: String,
    pub folder_name: String,
    pub search_terms: Option<String>,
    pub sort_column: String,
    pub sort_descending: bool,
    pub page: i32,
    pub page_size: i32,
}

pub struct Database {
    conn: Mutex<Connection>,
    pub path: Option<PathBuf>,
}

impl Database {
    pub fn open(path: Option<&Path>, recreate: bool) -> Result<Self> {
        Self::open_with_log(path, recreate, None)
    }

    pub fn open_with_log(path: Option<&Path>, recreate: bool, log: Option<&crate::serverlog::ServerLog>) -> Result<Self> {
        let conn = match path {
            Some(p) => {
                if recreate && p.exists() {
                    std::fs::remove_file(p).ok();
                }
                let conn = Connection::open(p).with_context(|| format!("Opening SQLite database {}", p.display()))?;
                conn
            }
            None => Connection::open_in_memory().context("Opening in-memory SQLite database")?,
        };
        conn.pragma_update(None, "foreign_keys", "ON")?;
        if path.is_some() {
            conn.pragma_update(None, "journal_mode", "WAL").ok();
            conn.busy_timeout(std::time::Duration::from_secs(10))?;
        }
        let db = Self { conn: Mutex::new(conn), path: path.map(Path::to_path_buf) };
        db.initialize(log)?;
        Ok(db)
    }

    fn initialize(&self, log: Option<&crate::serverlog::ServerLog>) -> Result<()> {
        let mut conn = self.conn.lock();
        let has_history: bool = conn
            .query_row("SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='__EFMigrationsHistory'", [], |r| r.get::<_, i64>(0))
            .map(|n| n > 0)
            .unwrap_or(false);

        let existing_before = if has_history { applied_set(&conn)? } else { std::collections::HashSet::new() };
        let new_migrations: Vec<&str> = MIGRATIONS.iter().copied().filter(|m| !existing_before.contains(*m)).collect();

        if has_history {
            let mut applied: Vec<String> = Vec::new();
            {
                let mut stmt = conn.prepare("SELECT \"MigrationId\" FROM \"__EFMigrationsHistory\"")?;
                let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
                for r in rows { applied.push(r?); }
            }
            let unknown: Vec<&String> = applied.iter().filter(|m| !MIGRATIONS.contains(&m.as_str())).collect();
            if !unknown.is_empty() {
                let list = unknown.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ");
                bail!("Database version mismatch detected. The database contains migrations that are not recognized by this version of smtp4dev: {list}. This usually happens when you're running an older version of smtp4dev against a database that was upgraded by a newer version. To resolve this issue: 1. Upgrade to a newer version of smtp4dev that supports these migrations, or 2. If you want to use this version and don't need to preserve existing data, delete the database file and restart smtp4dev to create a new one.");
            }
        }

        if let Some(log) = log {
            if !new_migrations.is_empty() {
                let joined = new_migrations.join(", ");
                log.info_detailed(
                    "Unknown",
                    format!("Applying database migrations. MigrationCount: {}, Migrations: \"{}\"", new_migrations.len(), joined),
                    format!("Applying database migrations. MigrationCount: {}, Migrations: {}", new_migrations.len(), joined),
                );
                for migration in ["AddMailboxes", "FixSessionMessageCascasing", "AddMailboxFolders"] {
                    if new_migrations.iter().any(|m| m.ends_with(&format!("_{migration}"))) {
                        log.warn_detailed(
                            "Microsoft.EntityFrameworkCore.Migrations",
                            format!("The migration operation '\"PRAGMA foreign_keys = 0;\r\n\"' from migration '\"{migration}\"' cannot be executed in a transaction. If the app is terminated or an unrecoverable error occurs while this operation is being executed then the migration will be left in a partially applied state and would need to be reverted manually before it can be applied again. Create a separate migration that contains just this operation."),
                            format!("The migration operation 'PRAGMA foreign_keys = 0;\r\n' from migration '{migration}' cannot be executed in a transaction. If the app is terminated or an unrecoverable error occurs while this operation is being executed then the migration will be left in a partially applied state and would need to be reverted manually before it can be applied again. Create a separate migration that contains just this operation."),
                        );
                    }
                }
            }
        }

        conn.execute_batch(SCHEMA_SQL).context("Creating/upgrading SMTP4DEV schema")?;
        Self::ensure_columns(&conn)?;
        // The unique folder index is the final state after EnforceUniqueMailboxFolderNames.
        conn.execute_batch(
            "DROP INDEX IF EXISTS \"IX_MailboxFolders_MailboxId\";\nCREATE UNIQUE INDEX IF NOT EXISTS \"IX_MailboxFolders_MailboxId_Name\" ON \"MailboxFolders\" (\"MailboxId\", \"Name\");",
        )?;

        // Record every known migration so EF sees an up-to-date database and never re-applies.
        {
            let existing = applied_set(&conn)?;
            let tx = conn.transaction()?;
            for m in MIGRATIONS {
                if !existing.contains(*m) {
                    tx.execute(
                        "INSERT OR IGNORE INTO \"__EFMigrationsHistory\" (\"MigrationId\", \"ProductVersion\") VALUES (?1, ?2)",
                        params![m, PRODUCT_VERSION],
                    )?;
                }
            }
            tx.commit()?;
        }
        if let Some(log) = log {
            if !new_migrations.is_empty() {
                log.info("Unknown", "Database migrations completed successfully");
            }
        }

        // Ensure IMAP state singleton exists and covers all existing UIDs.
        let state: Option<(String, i64)> = conn
            .query_row("SELECT \"Id\", \"LastUid\" FROM \"ImapState\" LIMIT 1", [], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        let max_uid: i64 = conn.query_row("SELECT COALESCE(MAX(\"ImapUid\"), 0) FROM \"Messages\"", [], |r| r.get(0)).unwrap_or(0);
        match state {
            None => {
                conn.execute(
                    "INSERT INTO \"ImapState\" (\"Id\", \"LastUid\") VALUES (?1, ?2)",
                    params![guid_to_db(Uuid::nil()), max_uid.max(1)],
                )?;
            }
            Some((_, last)) if max_uid > last => {
                conn.execute("UPDATE \"ImapState\" SET \"LastUid\" = ?1", params![max_uid])?;
            }
            _ => {}
        }
        // Backfill DeliveredTo for legacy messages, as .NET Startup does.
        conn.execute("UPDATE \"Messages\" SET \"DeliveredTo\" = \"To\" WHERE \"DeliveredTo\" IS NULL", [])?;
        Ok(())
    }

    fn ensure_columns(conn: &Connection) -> Result<()> {
        let additions: &[(&str, &str)] = &[
            ("Messages", "AttachmentCount INTEGER NOT NULL DEFAULT 0"),
            ("Messages", "Data BLOB NULL"),
            ("Messages", "DeliveredTo TEXT NULL"),
            ("Messages", "EightBitTransport INTEGER NULL"),
            ("Messages", "From TEXT NULL"),
            ("Messages", "HasBareLineFeed INTEGER NOT NULL DEFAULT 0"),
            ("Messages", "ImapUid INTEGER NOT NULL DEFAULT 0"),
            ("Messages", "IsUnread INTEGER NOT NULL DEFAULT 1"),
            ("Messages", "MailboxFolderId TEXT NULL"),
            ("Messages", "MailboxId TEXT NULL"),
            ("Messages", "MimeParseError TEXT NULL"),
            ("Messages", "ReceivedDate TEXT NOT NULL DEFAULT '0001-01-01 00:00:00'"),
            ("Messages", "RelayError TEXT NULL"),
            ("Messages", "SecureConnection INTEGER NOT NULL DEFAULT 0"),
            ("Messages", "SessionEncoding TEXT NULL"),
            ("Messages", "SessionId TEXT NULL"),
            ("Messages", "Subject TEXT NULL"),
            ("Messages", "To TEXT NULL"),
            ("Messages", "MimeMetadata TEXT NULL"),
            ("Messages", "BodyText TEXT NULL"),
            ("Messages", "SpamIsSpam INTEGER NULL"),
            ("Messages", "SpamRules TEXT NULL"),
            ("Messages", "SpamScore REAL NULL"),
            ("Messages", "SpamThreshold REAL NULL"),
            ("Messages", "SpamAction TEXT NULL"),
            ("Messages", "SpamSymbols TEXT NULL"),
            ("Messages", "SpamThresholds TEXT NULL"),
            ("Messages", "AnalysisResultsJson TEXT NULL"),
            ("Messages", "AnalysisStatus TEXT NULL"),
            ("Messages", "AnalysisSummaryJson TEXT NULL"),
            ("Messages", "AnalysisWarningCount INTEGER NOT NULL DEFAULT 0"),
            ("Sessions", "Log TEXT NULL"),
            ("Sessions", "NumberOfMessages INTEGER NOT NULL DEFAULT 0"),
            ("Sessions", "ClientAddress TEXT NULL"),
            ("Sessions", "ClientName TEXT NULL"),
            ("Sessions", "EndDate TEXT NULL"),
            ("Sessions", "StartDate TEXT NOT NULL DEFAULT '0001-01-01 00:00:00'"),
            ("Sessions", "SessionError TEXT NULL"),
            ("Sessions", "SessionErrorType INTEGER NULL"),
            ("Sessions", "HasBareLineFeed INTEGER NOT NULL DEFAULT 0"),
        ];
        for (table, def) in additions {
            let mut stmt = conn.prepare(&format!("PRAGMA table_info(\"{table}\")"))?;
            let cols: Vec<String> = stmt.query_map([], |r| r.get::<_, String>(1))?.filter_map(Result::ok).collect();
            let col_name = def.split_whitespace().next().unwrap();
            if !cols.iter().any(|c| c.eq_ignore_ascii_case(col_name)) {
                conn.execute_batch(&format!("ALTER TABLE \"{table}\" ADD COLUMN {def};"))?;
            }
        }
        Ok(())
    }

    pub fn ensure_mailbox_and_folders(&self, name: &str) -> Result<MailboxRecord> {
        let mut conn = self.conn.lock();
        let tx = conn.transaction()?;
        let mb = Self::find_mailbox_tx(&tx, name)?.unwrap_or_else(|| {
            let id = Uuid::new_v4();
            tx.execute("INSERT INTO \"Mailboxes\" (\"Id\", \"Name\") VALUES (?1, ?2)", params![guid_to_db(id), name]).unwrap();
            MailboxRecord { id, name: name.to_string(), folders: Vec::new() }
        });
        for folder in ["INBOX", "Sent"] {
            if !mb.folders.iter().any(|f| f.name.as_deref().map(|n| n.eq_ignore_ascii_case(folder)).unwrap_or(false)) {
                let fid = Uuid::new_v4();
                tx.execute(
                    "INSERT INTO \"MailboxFolders\" (\"Id\", \"Name\", \"MailboxId\") VALUES (?1, ?2, ?3)",
                    params![guid_to_db(fid), folder, guid_to_db(mb.id)],
                )?;
            }
        }
        tx.commit()?;
        drop(conn);
        self.mailbox(name)?.ok_or_else(|| anyhow!("Mailbox disappeared"))
    }

    fn find_mailbox_tx(tx: &rusqlite::Transaction, name: &str) -> Result<Option<MailboxRecord>> {
        let row: Option<(String, Option<String>)> = tx
            .query_row("SELECT \"Id\", \"Name\" FROM \"Mailboxes\" WHERE \"Name\" = ?1 COLLATE NOCASE LIMIT 1", params![name], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        let Some((id_s, name)) = row else { return Ok(None) };
        let id = db_to_guid(&id_s)?;
        let mut stmt = tx.prepare("SELECT \"Id\", \"Name\" FROM \"MailboxFolders\" WHERE \"MailboxId\" = ?1 ORDER BY \"Name\"")?;
        let folders: Vec<MailboxFolderRecord> = stmt
            .query_map(params![guid_to_db(id)], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?)))
            .and_then(|it| it.collect::<rusqlite::Result<Vec<_>>>())?
            .into_iter()
            .map(|(fid, fname)| Ok(MailboxFolderRecord { id: db_to_guid(&fid)?, name: fname, mailbox_id: id }))
            .collect::<Result<Vec<_>>>()?;
        Ok(Some(MailboxRecord { id, name: name.unwrap_or_default(), folders }))
    }

    pub fn mailbox(&self, name: &str) -> Result<Option<MailboxRecord>> {
        let conn = self.conn.lock();
        let row: Option<(String, Option<String>)> = conn
            .query_row("SELECT \"Id\", \"Name\" FROM \"Mailboxes\" WHERE \"Name\" = ?1 COLLATE NOCASE LIMIT 1", params![name], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        let Some((id_s, name)) = row else { return Ok(None) };
        let id = db_to_guid(&id_s)?;
        let mut stmt = conn.prepare("SELECT \"Id\", \"Name\" FROM \"MailboxFolders\" WHERE \"MailboxId\" = ?1 ORDER BY \"Name\"")?;
        let folders = stmt
            .query_map(params![guid_to_db(id)], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?
            .into_iter()
            .map(|(fid, fname)| Ok(MailboxFolderRecord { id: db_to_guid(&fid)?, name: fname, mailbox_id: id }))
            .collect::<Result<Vec<_>>>()?;
        Ok(Some(MailboxRecord { id, name: name.unwrap_or_default(), folders }))
    }

    pub fn mailboxes(&self) -> Result<Vec<MailboxRecord>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare("SELECT \"Name\" FROM \"Mailboxes\" ORDER BY rowid")?;
        let names: Vec<String> = stmt.query_map([], |r| r.get::<_, Option<String>>(0))?.filter_map(|r| r.ok().flatten()).collect();
        drop(stmt);
        drop(conn);
        let mut out = Vec::new();
        for n in names {
            if let Some(m) = self.mailbox(&n)? { out.push(m); }
        }
        Ok(out)
    }

    /// Deletes database mailboxes that are no longer present in configuration,
    /// matching the reference server's `DoCleanup` mailbox cleanup.
    pub fn delete_mailboxes_not_named(&self, keep_names: &[String]) -> Result<Vec<String>> {
        let conn = self.conn.lock();
        let rows: Vec<(String, Option<String>)> = {
            let mut stmt = conn.prepare("SELECT \"Id\", \"Name\" FROM \"Mailboxes\"")?;
            let mapped = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?)))?;
            let mut out = Vec::new();
            for r in mapped { out.push(r?); }
            out
        };
        let mut deleted = Vec::new();
        for (id, name) in rows {
            let name_value = name.unwrap_or_default();
            if !keep_names.iter().any(|keep| keep.eq_ignore_ascii_case(&name_value)) {
                conn.execute("DELETE FROM \"Mailboxes\" WHERE \"Id\" = ?1", params![id])?;
                deleted.push(name_value);
            }
        }
        Ok(deleted)
    }

    pub fn ensure_folder(&self, mailbox_name: &str, folder_name: &str) -> Result<MailboxFolderRecord> {
        let mb = self.ensure_mailbox_and_folders(mailbox_name)?;
        if let Some(f) = mb.folders.iter().find(|f| f.name.as_deref().map(|n| n.eq_ignore_ascii_case(folder_name)).unwrap_or(false)) {
            return Ok(f.clone());
        }
        let id = Uuid::new_v4();
        let mut conn = self.conn.lock();
        conn.execute(
            "INSERT INTO \"MailboxFolders\" (\"Id\", \"Name\", \"MailboxId\") VALUES (?1, ?2, ?3)",
            params![guid_to_db(id), folder_name, guid_to_db(mb.id)],
        )?;
        Ok(MailboxFolderRecord { id, name: Some(folder_name.to_string()), mailbox_id: mb.id })
    }

    pub fn next_imap_uid_preview(&self) -> Result<i64> {
        let conn = self.conn.lock();
        let last: i64 = conn.query_row("SELECT \"LastUid\" FROM \"ImapState\" LIMIT 1", [], |r| r.get(0)).optional()?.unwrap_or(1);
        Ok(last.max(1) + 1)
    }

    pub fn next_imap_uid(&self, conn: &Connection) -> Result<i64> {
        let last: i64 = conn.query_row("SELECT \"LastUid\" FROM \"ImapState\" LIMIT 1", [], |r| r.get(0)).optional()?.unwrap_or(1);
        let next = last.max(1) + 1;
        conn.execute("UPDATE \"ImapState\" SET \"LastUid\" = ?1", params![next])?;
        Ok(next)
    }

    pub fn insert_message(&self, mut msg: NewMessage, keep: i32) -> Result<MessageDb> {
        let mut conn = self.conn.lock();
        let tx = conn.transaction()?;
        if msg.id.is_nil() { msg.id = Uuid::new_v4(); }
        if msg.imap_uid <= 0 {
            msg.imap_uid = self.next_imap_uid(&tx)?;
        }
        let status = msg.analysis_status.clone();
        tx.execute(
            "INSERT INTO \"Messages\" (\"Id\", \"AttachmentCount\", \"Data\", \"DeliveredTo\", \"EightBitTransport\", \"From\", \"HasBareLineFeed\", \"ImapUid\", \"IsUnread\", \"MailboxFolderId\", \"MailboxId\", \"MimeParseError\", \"ReceivedDate\", \"RelayError\", \"SecureConnection\", \"SessionEncoding\", \"SessionId\", \"Subject\", \"To\", \"MimeMetadata\", \"BodyText\", \"AnalysisStatus\", \"AnalysisWarningCount\") VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,0)",
            params![
                guid_to_db(msg.id),
                msg.attachment_count,
                msg.data,
                msg.delivered_to,
                opt_bool_db(msg.eight_bit_transport),
                msg.from,
                msg.has_bare_line_feed as i32,
                msg.imap_uid,
                msg.is_unread as i32,
                msg.mailbox_folder_id.map(guid_to_db),
                guid_to_db(msg.mailbox_id),
                msg.mime_parse_error,
                date_to_db(msg.received_date),
                msg.relay_error,
                msg.secure_connection as i32,
                msg.session_encoding,
                msg.session_id.map(guid_to_db),
                msg.subject,
                msg.to,
                msg.mime_metadata,
                msg.body_text,
                status,
            ],
        )?;
        if keep > 0 {
            let ids: Vec<String> = {
                let mut stmt = tx.prepare(
                    "SELECT \"Id\" FROM \"Messages\" WHERE \"MailboxId\" = ?1 ORDER BY \"ReceivedDate\" DESC, \"ImapUid\" DESC LIMIT -1 OFFSET ?2",
                )?;
                let rows = stmt.query_map(params![guid_to_db(msg.mailbox_id), keep], |r| r.get::<_, String>(0))?;
                rows.collect::<rusqlite::Result<Vec<_>>>()?
            };
            for old in ids {
                tx.execute("DELETE FROM \"Messages\" WHERE \"Id\" = ?1", params![old])?;
            }
        }
        tx.commit()?;
        drop(conn);
        self.message_by_id(msg.id)?.ok_or_else(|| anyhow!("Inserted message not found"))
    }

    pub fn message_by_id(&self, id: Uuid) -> Result<Option<MessageDb>> {
        let conn = self.conn.lock();
        let sql = format!("{} WHERE m.\"Id\" = ?1 LIMIT 1", MESSAGE_SELECT);
        let row = conn.query_row(&sql, params![guid_to_db(id)], map_message_row).optional()?;
        row.transpose()
    }

    pub fn query_messages(&self, q: &MessageQuery) -> Result<(Vec<MessageDb>, i32)> {
        let conn = self.conn.lock();
        let sort_col = match q.sort_column.to_ascii_lowercase().as_str() {
            "receiveddate" => "m.\"ReceivedDate\"",
            "subject" => "m.\"Subject\"",
            "from" => "m.\"From\"",
            "to" => "m.\"To\"",
            "attachmentcount" => "m.\"AttachmentCount\"",
            "isunread" => "m.\"IsUnread\"",
            "deliveredto" => "m.\"DeliveredTo\"",
            _ => "m.\"ReceivedDate\"",
        };
        let dir = if q.sort_descending { "DESC" } else { "ASC" };
        let has_search = q.search_terms.as_ref().map(|s| !s.trim().is_empty()).unwrap_or(false);
        let search_term = q.search_terms.clone().unwrap_or_default();
        // Reference GetSummaries searches Subject/From/To/MimeMetadata/BodyText
        // using case-insensitive literal Contains (not DeliveredTo or raw Data).
        let search_sql = if has_search {
            " AND (instr(lower(coalesce(m.\"Subject\",'')), lower(?3)) > 0 OR instr(lower(coalesce(m.\"From\",'')), lower(?3)) > 0 OR instr(lower(coalesce(m.\"To\",'')), lower(?3)) > 0 OR instr(lower(coalesce(m.\"MimeMetadata\",'')), lower(?3)) > 0 OR instr(lower(coalesce(m.\"BodyText\",'')), lower(?3)) > 0)"
        } else {
            ""
        };
        let filter_sql = format!("WHERE mb.\"Name\" = ?1 AND mf.\"Name\" = ?2{search_sql}");
        let from_sql = "FROM \"Messages\" m JOIN \"Mailboxes\" mb ON mb.\"Id\" = m.\"MailboxId\" JOIN \"MailboxFolders\" mf ON mf.\"Id\" = m.\"MailboxFolderId\"";
        let count: i32 = if has_search {
            conn.query_row(&format!("SELECT COUNT(*) {from_sql} {filter_sql}"), params![q.mailbox_name, q.folder_name, search_term], |r| r.get(0)).unwrap_or(0)
        } else {
            conn.query_row(&format!("SELECT COUNT(*) {from_sql} {filter_sql}"), params![q.mailbox_name, q.folder_name], |r| r.get(0)).unwrap_or(0)
        };
        let page = q.page.max(1);
        let size = q.page_size.max(1);
        let offset = (page - 1) * size;
        let summary_select = message_summary_select();
        let messages: Vec<MessageDb> = if has_search {
            let sql = format!(
                "{} {filter_sql} ORDER BY {sort_col} {dir}, m.\"ImapUid\" {dir} LIMIT ?4 OFFSET ?5",
                summary_select
            );
            let mut stmt = conn.prepare(&sql)?;
            let rows = stmt.query_map(params![q.mailbox_name, q.folder_name, search_term, size, offset], map_message_row)?;
            let mut out = Vec::new();
            for r in rows { out.push(r??); }
            out
        } else {
            let sql = format!(
                "{} {filter_sql} ORDER BY {sort_col} {dir}, m.\"ImapUid\" {dir} LIMIT ?3 OFFSET ?4",
                summary_select
            );
            let mut stmt = conn.prepare(&sql)?;
            let rows = stmt.query_map(params![q.mailbox_name, q.folder_name, size, offset], map_message_row)?;
            let mut out = Vec::new();
            for r in rows { out.push(r??); }
            out
        };
        Ok((messages, count))
    }

    pub fn new_messages(&self, mailbox: &str, last_seen: Option<Uuid>, page_size: i32) -> Result<Vec<MessageDb>> {
        let conn = self.conn.lock();
        let limit = page_size.max(0) as i64;
        if limit == 0 { return Ok(Vec::new()); }
        let summary_select = message_summary_select();
        let inbox_clause = "mb.\"Name\" = ?1 AND m.\"MailboxFolderId\" = (SELECT f.\"Id\" FROM \"MailboxFolders\" f JOIN \"Mailboxes\" x ON x.\"Id\"=f.\"MailboxId\" WHERE x.\"Name\"=?1 AND f.\"Name\"='INBOX')";
        let cutoff: Option<(String, i64)> = if let Some(id) = last_seen {
            conn.query_row(
                "SELECT \"ReceivedDate\", \"ImapUid\" FROM \"Messages\" WHERE \"Id\" = ?1",
                params![guid_to_db(id)],
                |r| Ok((r.get(0)?, r.get(1)?)),
            ).optional()?
        } else {
            None
        };
        let mut out = Vec::new();
        if let Some((cut_date, cut_uid)) = cutoff {
            // Fetch only rows at/after the last-seen position, newest first, and
            // stop at the last-seen row, matching the reference TakeWhile.
            let sql = format!(
                "{} WHERE {inbox_clause} AND (m.\"ReceivedDate\" > ?2 OR (m.\"ReceivedDate\" = ?2 AND m.\"ImapUid\" >= ?3)) ORDER BY m.\"ReceivedDate\" DESC, m.\"ImapUid\" DESC LIMIT ?4",
                summary_select
            );
            let mut stmt = conn.prepare(&sql)?;
            let rows = stmt.query_map(params![mailbox, cut_date, cut_uid, limit], map_message_row)?;
            for r in rows {
                let m = r??;
                if Some(m.id) == last_seen { break; }
                out.push(m);
            }
        } else {
            let sql = format!(
                "{} WHERE {inbox_clause} ORDER BY m.\"ReceivedDate\" DESC, m.\"ImapUid\" DESC LIMIT ?2",
                summary_select
            );
            let mut stmt = conn.prepare(&sql)?;
            let rows = stmt.query_map(params![mailbox, limit], map_message_row)?;
            for r in rows { out.push(r??); }
        }
        Ok(out)
    }

    pub fn mark_read(&self, id: Uuid) -> Result<Option<String>> {
        let conn = self.conn.lock();
        let mb: Option<String> = conn
            .query_row(
                "SELECT mb.\"Name\" FROM \"Messages\" m JOIN \"Mailboxes\" mb ON mb.\"Id\"=m.\"MailboxId\" WHERE m.\"Id\"=?1",
                params![guid_to_db(id)],
                |r| r.get(0),
            )
            .optional()?;
        if mb.is_some() {
            conn.execute("UPDATE \"Messages\" SET \"IsUnread\" = 0 WHERE \"Id\" = ?1", params![guid_to_db(id)])?;
        }
        Ok(mb)
    }

    pub fn mark_all_read(&self, mailbox: &str) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute(
            "UPDATE \"Messages\" SET \"IsUnread\" = 0 WHERE \"MailboxId\" = (SELECT \"Id\" FROM \"Mailboxes\" WHERE \"Name\" = ?1 COLLATE NOCASE)",
            params![mailbox],
        )?;
        Ok(())
    }

    pub fn delete_message(&self, id: Uuid) -> Result<Option<String>> {
        let conn = self.conn.lock();
        let mb: Option<String> = conn
            .query_row(
                "SELECT mb.\"Name\" FROM \"Messages\" m JOIN \"Mailboxes\" mb ON mb.\"Id\"=m.\"MailboxId\" WHERE m.\"Id\"=?1",
                params![guid_to_db(id)],
                |r| r.get(0),
            )
            .optional()?;
        if mb.is_some() {
            conn.execute("DELETE FROM \"Messages\" WHERE \"Id\" = ?1", params![guid_to_db(id)])?;
        }
        Ok(mb)
    }

    pub fn delete_all_messages(&self, mailbox: &str) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute(
            "DELETE FROM \"Messages\" WHERE \"MailboxId\" = (SELECT \"Id\" FROM \"Mailboxes\" WHERE \"Name\" = ?1 COLLATE NOCASE)",
            params![mailbox],
        )?;
        Ok(())
    }

    pub fn delete_messages(&self, ids: &[Uuid]) -> Result<()> {
        let mut conn = self.conn.lock();
        let tx = conn.transaction()?;
        for id in ids {
            tx.execute("DELETE FROM \"Messages\" WHERE \"Id\" = ?1", params![guid_to_db(*id)])?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn set_spam(&self, id: Uuid, spam: &SpamUpdate) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute(
            "UPDATE \"Messages\" SET \"SpamScore\"=?2, \"SpamThreshold\"=?3, \"SpamIsSpam\"=?4, \"SpamAction\"=?5, \"SpamRules\"=?6, \"SpamSymbols\"=?7, \"SpamThresholds\"=?8 WHERE \"Id\"=?1",
            params![
                guid_to_db(id),
                spam.score,
                spam.threshold,
                opt_bool_db(spam.is_spam),
                spam.action,
                spam.rules,
                spam.symbols,
                spam.thresholds,
            ],
        )?;
        Ok(())
    }

    pub fn set_analysis(&self, id: Uuid, status: &str, warning_count: i32, summary_json: &str, results_json: &str) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute(
            "UPDATE \"Messages\" SET \"AnalysisStatus\"=?2, \"AnalysisWarningCount\"=?3, \"AnalysisSummaryJson\"=?4, \"AnalysisResultsJson\"=?5 WHERE \"Id\"=?1",
            params![guid_to_db(id), status, warning_count, summary_json, results_json],
        )?;
        Ok(())
    }

    pub fn set_analysis_status(&self, id: Uuid, status: &str) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute("UPDATE \"Messages\" SET \"AnalysisStatus\"=?2 WHERE \"Id\"=?1", params![guid_to_db(id), status])?;
        Ok(())
    }

    pub fn set_relay_error(&self, id: Uuid, error: Option<&str>) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute("UPDATE \"Messages\" SET \"RelayError\"=?2 WHERE \"Id\"=?1", params![guid_to_db(id), error])?;
        Ok(())
    }

    pub fn add_relay(&self, message_id: Uuid, to: &str) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO \"MessageRelays\" (\"Id\", \"MessageId\", \"To\", \"SendDate\") VALUES (?1, ?2, ?3, ?4)",
            params![guid_to_db(Uuid::new_v4()), guid_to_db(message_id), to, date_to_db(Utc::now())],
        )?;
        Ok(())
    }

    // ---------- Sessions ----------

    pub fn insert_session(&self, session: &SessionDb, keep: i32) -> Result<()> {
        let mut conn = self.conn.lock();
        let tx = conn.transaction()?;
        tx.execute(
            "INSERT INTO \"Sessions\" (\"Id\",\"Log\",\"NumberOfMessages\",\"ClientAddress\",\"ClientName\",\"EndDate\",\"StartDate\",\"SessionError\",\"SessionErrorType\",\"HasBareLineFeed\") VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
            params![
                guid_to_db(session.id),
                session.log,
                session.number_of_messages,
                session.client_address,
                session.client_name,
                session.end_date.map(date_to_db),
                date_to_db(session.start_date),
                session.session_error,
                session.session_error_type,
                session.has_bare_line_feed as i32,
            ],
        )?;
        if keep > 0 {
            let ids: Vec<String> = {
                let mut stmt = tx.prepare("SELECT \"Id\" FROM \"Sessions\" WHERE \"EndDate\" IS NOT NULL ORDER BY \"EndDate\" DESC LIMIT -1 OFFSET ?1")?;
                let rows = stmt.query_map(params![keep], |r| r.get::<_, String>(0))?;
                rows.collect::<rusqlite::Result<Vec<_>>>()?
            };
            for old in ids {
                tx.execute("DELETE FROM \"Sessions\" WHERE \"Id\" = ?1", params![old])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn trim_sessions(&self, keep: i32) -> Result<()> {
        if keep <= 0 { return Ok(()); }
        let conn = self.conn.lock();
        let old: Vec<String> = {
            let mut stmt = conn.prepare("SELECT \"Id\" FROM \"Sessions\" WHERE \"EndDate\" IS NOT NULL ORDER BY \"EndDate\" DESC LIMIT -1 OFFSET ?1")?;
            let rows = stmt.query_map(params![keep], |r| r.get::<_, String>(0))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        for id in old {
            conn.execute("DELETE FROM \"Sessions\" WHERE \"Id\" = ?1", params![id])?;
        }
        Ok(())
    }

    pub fn update_session(&self, session: &SessionDb) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute(
            "UPDATE \"Sessions\" SET \"Log\"=?2, \"NumberOfMessages\"=?3, \"ClientAddress\"=?4, \"ClientName\"=?5, \"EndDate\"=?6, \"SessionError\"=?7, \"SessionErrorType\"=?8, \"HasBareLineFeed\"=?9 WHERE \"Id\"=?1",
            params![
                guid_to_db(session.id),
                session.log,
                session.number_of_messages,
                session.client_address,
                session.client_name,
                session.end_date.map(date_to_db),
                session.session_error,
                session.session_error_type,
                session.has_bare_line_feed as i32,
            ],
        )?;
        Ok(())
    }

    pub fn sessions(&self, page: i32, page_size: i32) -> Result<(Vec<SessionDb>, i32)> {
        let conn = self.conn.lock();
        let count: i32 = conn.query_row("SELECT COUNT(*) FROM \"Sessions\"", [], |r| r.get(0)).unwrap_or(0);
        let page = page.max(1);
        let size = page_size.max(1);
        let mut stmt = conn.prepare("SELECT \"Id\",\"Log\",\"NumberOfMessages\",\"ClientAddress\",\"ClientName\",\"EndDate\",\"StartDate\",\"SessionError\",\"SessionErrorType\",\"HasBareLineFeed\" FROM \"Sessions\" ORDER BY \"StartDate\" DESC LIMIT ?1 OFFSET ?2")?;
        let rows = stmt.query_map(params![size, (page - 1) * size], map_session_row)?;
        let mut out = Vec::new();
        for r in rows { out.push(r??); }
        Ok((out, count))
    }

    pub fn session(&self, id: Uuid) -> Result<Option<SessionDb>> {
        let conn = self.conn.lock();
        let r = conn.query_row("SELECT \"Id\",\"Log\",\"NumberOfMessages\",\"ClientAddress\",\"ClientName\",\"EndDate\",\"StartDate\",\"SessionError\",\"SessionErrorType\",\"HasBareLineFeed\" FROM \"Sessions\" WHERE \"Id\"=?1", params![guid_to_db(id)], map_session_row).optional()?;
        Ok(r.transpose()?)
    }

    pub fn delete_session(&self, id: Uuid) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute("DELETE FROM \"Sessions\" WHERE \"Id\"=?1", params![guid_to_db(id)])?;
        Ok(())
    }

    pub fn delete_all_ended_sessions(&self) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute("DELETE FROM \"Sessions\" WHERE \"EndDate\" IS NOT NULL", [])?;
        Ok(())
    }

    /// Latest messages across all mailboxes (used by the TUI Messages tab).
    pub fn tui_messages(&self, limit: i64) -> Result<Vec<MessageDb>> {
        let conn = self.conn.lock();
        let sql = format!("{} ORDER BY m.\"ReceivedDate\" DESC, m.\"ImapUid\" DESC LIMIT ?1", MESSAGE_SELECT);
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(params![limit], map_message_row)?;
        let mut out = Vec::new();
        for r in rows { out.push(r??); }
        Ok(out)
    }

    /// Latest ended sessions (used by the TUI Sessions tab).
    pub fn tui_sessions(&self, limit: i64) -> Result<Vec<SessionDb>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare("SELECT \"Id\",\"Log\",\"NumberOfMessages\",\"ClientAddress\",\"ClientName\",\"EndDate\",\"StartDate\",\"SessionError\",\"SessionErrorType\",\"HasBareLineFeed\" FROM \"Sessions\" WHERE \"EndDate\" IS NOT NULL ORDER BY \"StartDate\" DESC LIMIT ?1")?;
        let rows = stmt.query_map(params![limit], map_session_row)?;
        let mut out = Vec::new();
        for r in rows { out.push(r??); }
        Ok(out)
    }

    pub fn message_count_for_session(&self, session_id: Uuid) -> Result<i64> {
        let conn = self.conn.lock();
        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM \"Messages\" WHERE \"SessionId\" = ?1",
            params![guid_to_db(session_id)],
            |r| r.get(0),
        )?;
        Ok(count)
    }

    pub fn first_mailbox_name(&self) -> Result<String> {
        let conn = self.conn.lock();
        let name: Option<String> = conn.query_row("SELECT \"Name\" FROM \"Mailboxes\" LIMIT 1", [], |r| r.get(0)).optional()?;
        Ok(name.unwrap_or_else(|| "Default".to_string()))
    }



    // ---------- IMAP mailbox folder operations ----------

    pub fn folders(&self, mailbox_name: &str) -> Result<Vec<MailboxFolderRecord>> {
        let conn = self.conn.lock();
        let mb_id: Option<String> = conn.query_row("SELECT \"Id\" FROM \"Mailboxes\" WHERE \"Name\" = ?1 COLLATE NOCASE LIMIT 1", params![mailbox_name], |r| r.get(0)).optional()?;
        let Some(mb_id) = mb_id else { return Ok(Vec::new()) };
        let mb_uuid = db_to_guid(&mb_id)?;
        let mut stmt = conn.prepare("SELECT \"Id\", \"Name\" FROM \"MailboxFolders\" WHERE \"MailboxId\" = ?1")?;
        let rows = stmt.query_map(params![mb_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?)))?;
        let mut out = Vec::new();
        for r in rows {
            let (id, name) = r?;
            out.push(MailboxFolderRecord { id: db_to_guid(&id)?, name, mailbox_id: mb_uuid });
        }
        Ok(out)
    }

    pub fn get_folder(&self, mailbox_name: &str, folder_name: &str) -> Result<Option<MailboxFolderRecord>> {
        Ok(self.folders(mailbox_name)?.into_iter().find(|f| f.name.as_deref() == Some(folder_name)))
    }

    pub fn unread_counts(&self, mailbox_name: Option<&str>) -> Result<std::collections::BTreeMap<String, std::collections::BTreeMap<String, i32>>> {
        let conn = self.conn.lock();
        let sql = "SELECT mb.\"Name\", COALESCE(mf.\"Name\", 'INBOX'), COUNT(*) \
                   FROM \"Messages\" m \
                   JOIN \"Mailboxes\" mb ON mb.\"Id\" = m.\"MailboxId\" \
                   LEFT JOIN \"MailboxFolders\" mf ON mf.\"Id\" = m.\"MailboxFolderId\" \
                   WHERE COALESCE(m.\"IsUnread\", 0) <> 0 AND (?1 IS NULL OR mb.\"Name\" = ?1 COLLATE NOCASE) \
                   GROUP BY mb.\"Name\", COALESCE(mf.\"Name\", 'INBOX')";
        let mut stmt = conn.prepare(sql)?;
        let rows = stmt.query_map(params![mailbox_name], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)))?;
        let mut out: std::collections::BTreeMap<String, std::collections::BTreeMap<String, i32>> = std::collections::BTreeMap::new();
        for row in rows {
            let (mailbox, folder, count) = row?;
            out.entry(mailbox).or_default().insert(folder, count as i32);
        }
        Ok(out)
    }

    pub fn create_folder(&self, mailbox_name: &str, folder_name: &str) -> std::result::Result<(), String> {
        let mb = self.ensure_mailbox_and_folders(mailbox_name).map_err(|e| e.to_string())?;
        if folder_name.is_empty() { return Err("Invalid folder name".into()); }
        if mb.folders.iter().any(|f| f.name.as_deref() == Some(folder_name)) { return Err(format!("Folder '{folder_name}' already exists")); }
        let conn = self.conn.lock();
        let id = Uuid::new_v4();
        conn.execute("INSERT INTO \"MailboxFolders\" (\"Id\", \"Name\", \"MailboxId\") VALUES (?1, ?2, ?3)", params![guid_to_db(id), folder_name, guid_to_db(mb.id)])
            .map_err(|e| if e.to_string().contains("UNIQUE") { format!("Folder '{folder_name}' already exists") } else { e.to_string() })?;
        Ok(())
    }

    pub fn delete_folder(&self, mailbox_name: &str, folder_name: &str) -> std::result::Result<(), String> {
        let Some(folder) = self.get_folder(mailbox_name, folder_name).map_err(|e| e.to_string())? else { return Err(format!("Folder '{folder_name}' does not exist")); };
        let conn = self.conn.lock();
        conn.execute("DELETE FROM \"Messages\" WHERE \"MailboxFolderId\" = ?1", params![guid_to_db(folder.id)]).map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM \"MailboxFolders\" WHERE \"Id\" = ?1", params![guid_to_db(folder.id)]).map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn rename_folder(&self, mailbox_name: &str, old_name: &str, new_name: &str) -> std::result::Result<(), String> {
        let Some(folder) = self.get_folder(mailbox_name, old_name).map_err(|e| e.to_string())? else { return Err(format!("Folder '{old_name}' does not exist")); };
        let conn = self.conn.lock();
        conn.execute("UPDATE \"MailboxFolders\" SET \"Name\" = ?2 WHERE \"Id\" = ?1", params![guid_to_db(folder.id), new_name]).map_err(|e| if e.to_string().contains("UNIQUE") { format!("Folder '{new_name}' already exists") } else { e.to_string() })?;
        Ok(())
    }

    pub fn copy_message_to_folder(&self, source_id: Uuid, target_mailbox_id: Uuid, target_folder_id: Uuid) -> Result<Option<Uuid>> {
        let Some(src) = self.message_by_id(source_id)? else { return Ok(None) };
        let mut conn = self.conn.lock();
        let tx = conn.transaction()?;
        let new_id = Uuid::new_v4();
        let uid = self.next_imap_uid(&tx)?;
        tx.execute(
            "INSERT INTO \"Messages\" (\"Id\",\"AttachmentCount\",\"Data\",\"DeliveredTo\",\"EightBitTransport\",\"From\",\"HasBareLineFeed\",\"ImapUid\",\"IsUnread\",\"MailboxFolderId\",\"MailboxId\",\"MimeParseError\",\"ReceivedDate\",\"RelayError\",\"SecureConnection\",\"SessionEncoding\",\"SessionId\",\"Subject\",\"To\",\"MimeMetadata\",\"BodyText\",\"SpamIsSpam\",\"SpamRules\",\"SpamScore\",\"SpamThreshold\",\"SpamAction\",\"SpamSymbols\",\"SpamThresholds\",\"AnalysisStatus\",\"AnalysisWarningCount\",\"AnalysisSummaryJson\",\"AnalysisResultsJson\") VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,?25,?26,?27,?28,?29,?30,?31,?32)",
            params![
                guid_to_db(new_id), src.attachment_count, src.data, src.delivered_to, opt_bool_db(src.eight_bit_transport), src.from, src.has_bare_line_feed as i32, uid, src.is_unread as i32, guid_to_db(target_folder_id), guid_to_db(target_mailbox_id), src.mime_parse_error, date_to_db(src.received_date), src.relay_error, src.secure_connection as i32, src.session_encoding, src.session_id.map(guid_to_db), src.subject, src.to, src.mime_metadata, src.body_text, opt_bool_db(src.spam_is_spam), src.spam_rules, src.spam_score, src.spam_threshold, src.spam_action, src.spam_symbols, src.spam_thresholds, src.analysis_status, src.analysis_warning_count, src.analysis_summary_json, src.analysis_results_json,
            ],
        )?;
        tx.commit()?;
        Ok(Some(new_id))
    }

    pub fn trim_all(&self, keep_messages: i32, keep_sessions: i32) -> Result<()> {
        let conn = self.conn.lock();
        if keep_messages > 0 {
            let mailboxes: Vec<String> = {
                let mut stmt = conn.prepare("SELECT \"Id\" FROM \"Mailboxes\"")?;
                let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
                rows.collect::<rusqlite::Result<Vec<_>>>()?
            };
            for mb in mailboxes {
                let old: Vec<String> = {
                    let mut stmt = conn.prepare("SELECT \"Id\" FROM \"Messages\" WHERE \"MailboxId\" = ?1 ORDER BY \"ReceivedDate\" DESC, \"ImapUid\" DESC LIMIT -1 OFFSET ?2")?;
                    let rows = stmt.query_map(params![mb, keep_messages], |r| r.get::<_, String>(0))?;
                    rows.collect::<rusqlite::Result<Vec<_>>>()?
                };
                for id in old { conn.execute("DELETE FROM \"Messages\" WHERE \"Id\" = ?1", params![id])?; }
            }
        }
        if keep_sessions > 0 {
            let old: Vec<String> = {
                let mut stmt = conn.prepare("SELECT \"Id\" FROM \"Sessions\" WHERE \"EndDate\" IS NOT NULL ORDER BY \"EndDate\" DESC LIMIT -1 OFFSET ?1")?;
                let rows = stmt.query_map(params![keep_sessions], |r| r.get::<_, String>(0))?;
                rows.collect::<rusqlite::Result<Vec<_>>>()?
            };
            for id in old { conn.execute("DELETE FROM \"Sessions\" WHERE \"Id\" = ?1", params![id])?; }
        }
        Ok(())
    }

    pub fn cleanup_orphan_messages(&self) -> Result<()> {
        let conn = self.conn.lock();
        let default_id: Option<String> = conn.query_row("SELECT \"Id\" FROM \"Mailboxes\" WHERE \"Name\" = 'Default' COLLATE NOCASE LIMIT 1", [], |r| r.get(0)).optional()?;
        if let Some(mid) = default_id {
            conn.execute("UPDATE \"Messages\" SET \"MailboxId\" = ?1 WHERE \"MailboxId\" IS NULL", params![mid])?;
            let inbox: Option<String> = conn.query_row("SELECT \"Id\" FROM \"MailboxFolders\" WHERE \"MailboxId\" = ?1 AND \"Name\" = 'INBOX'", params![mid], |r| r.get(0)).optional()?;
            if let Some(fid) = inbox {
                conn.execute("UPDATE \"Messages\" SET \"MailboxFolderId\" = ?1 WHERE \"MailboxFolderId\" IS NULL AND \"MailboxId\" = ?2", params![fid, mid])?;
            }
        }
        Ok(())
    }

    pub fn mailbox_id_by_name(&self, name: &str) -> Result<Option<Uuid>> {
        let conn = self.conn.lock();
        let id: Option<String> = conn.query_row("SELECT \"Id\" FROM \"Mailboxes\" WHERE \"Name\" = ?1 COLLATE NOCASE LIMIT 1", params![name], |r| r.get(0)).optional()?;
        id.map(|s| db_to_guid(&s)).transpose()
    }

    pub fn update_message_spam_and_analysis(&self, id: Uuid, spam: &SpamUpdate) -> Result<()> { self.set_spam(id, spam) }

    pub fn analysis_backfill_ids(&self) -> Result<Vec<Uuid>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare("SELECT \"Id\" FROM \"Messages\" WHERE \"AnalysisStatus\" IS NULL OR TRIM(\"AnalysisStatus\") = '' OR \"AnalysisStatus\" = 'pending'")?;
        let mut out = Vec::new();
        for r in stmt.query_map([], |r| r.get::<_, String>(0))? {
            out.push(db_to_guid(&r?)?);
        }
        Ok(out)
    }

    pub fn messages_in_mailbox_with_status(&self, mailbox: &str, folder: &str) -> Result<Vec<MessageDb>> {
        let conn = self.conn.lock();
        // IMAP/POP3 sequence order is ascending UID (oldest message is sequence 1), matching the reference.
        let mut stmt = conn.prepare(&format!("{} WHERE mb.\"Name\" = ?1 AND mf.\"Name\" = ?2 ORDER BY m.\"ImapUid\" ASC, m.\"ReceivedDate\" ASC", MESSAGE_SELECT))?;
        let rows = stmt.query_map(params![mailbox, folder], map_message_row)?;
        let mut out = Vec::new();
        for r in rows { out.push(r??); }
        Ok(out)
    }

    pub fn message_data_all(&self) -> Result<Vec<MessageDb>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(&format!("{} ORDER BY m.\"ReceivedDate\" ASC", MESSAGE_SELECT))?;
        let rows = stmt.query_map([], map_message_row)?;
        let mut out = Vec::new();
        for r in rows { out.push(r??); }
        Ok(out)
    }

    pub fn messages_in_folder(&self, mailbox_name: &str, folder_mailbox_ids: &[Uuid], exclude_folder: Option<&str>) -> Result<Vec<MessageDb>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(&format!("{} WHERE mb.\"Name\" = ?1 ORDER BY m.\"ImapUid\" ASC", MESSAGE_SELECT))?;
        let rows = stmt.query_map(params![mailbox_name], map_message_row)?;
        let mut out = Vec::new();
        for r in rows {
            let m = r??;
            let folder_name = m.mailbox_folder_name.clone().unwrap_or_default();
            let folder_name = folder_name.as_str();
            if folder_name.eq_ignore_ascii_case("INBOX") || folder_name.eq_ignore_ascii_case("Sent") {
                if let Some(ex) = exclude_folder {
                    if folder_name.eq_ignore_ascii_case(ex) { continue; }
                }
                out.push(m);
            } else if folder_mailbox_ids.contains(&m.mailbox_folder_id.unwrap_or_else(Uuid::nil)) {
                out.push(m);
            }
        }
        Ok(out)
    }
}

#[derive(Debug, Clone)]
pub struct MailboxRecord {
    pub id: Uuid,
    pub name: String,
    pub folders: Vec<MailboxFolderRecord>,
}

#[derive(Debug, Clone)]
pub struct MailboxFolderRecord {
    pub id: Uuid,
    pub name: Option<String>,
    pub mailbox_id: Uuid,
}

const MESSAGE_SELECT: &str = r#"SELECT m."Id", m."ImapUid", m."From", m."To", m."ReceivedDate", m."Subject", m."Data", m."MimeParseError", m."SessionEncoding", m."SessionId", m."MailboxId", mb."Name", m."MailboxFolderId", mf."Name", m."AttachmentCount", m."IsUnread", m."RelayError", m."SecureConnection", m."EightBitTransport", m."HasBareLineFeed", m."DeliveredTo", m."MimeMetadata", m."BodyText", m."SpamScore", m."SpamThreshold", m."SpamIsSpam", m."SpamAction", m."SpamRules", m."SpamSymbols", m."SpamThresholds", m."AnalysisStatus", m."AnalysisWarningCount", m."AnalysisSummaryJson", m."AnalysisResultsJson", (SELECT COUNT(*) FROM "MessageRelays" r WHERE r."MessageId" = m."Id") FROM "Messages" m LEFT JOIN "Mailboxes" mb ON mb."Id" = m."MailboxId" LEFT JOIN "MailboxFolders" mf ON mf."Id" = m."MailboxFolderId""#;

/// Summary/list queries do not need the raw EML blob; selecting NULL for Data
/// keeps the column layout while avoiding loading potentially huge bodies.
fn message_summary_select() -> String {
    MESSAGE_SELECT.replacen("m.\"Data\"", "NULL AS \"Data\"", 1)
}

fn map_message_row(row: &Row<'_>) -> rusqlite::Result<Result<MessageDb>> {
    macro_rules! get_uuid {
        ($i:expr) => { db_to_guid(&row.get::<_, String>($i)?) as Result<Uuid> };
    }
    macro_rules! get_opt_uuid {
        ($i:expr) => { match row.get::<_, Option<String>>($i)? { Some(s) => Ok::<Option<Uuid>, anyhow::Error>(Some(db_to_guid(&s)?)), None => Ok::<Option<Uuid>, anyhow::Error>(None) } };
    }
    macro_rules! get_date {
        ($i:expr) => { db_to_date(&row.get::<_, String>($i)?) };
    }
    let result: Result<MessageDb> = (|| {
        Ok(MessageDb {
            id: get_uuid!(0)?,
            imap_uid: row.get(1).map_err(|e| anyhow!(e))?,
            from: row.get(2).map_err(|e| anyhow!(e))?,
            to: row.get(3).map_err(|e| anyhow!(e))?,
            received_date: get_date!(4)?,
            subject: row.get(5).map_err(|e| anyhow!(e))?,
            data: row.get::<_, Option<Vec<u8>>>(6).map_err(|e| anyhow!(e))?.unwrap_or_default(),
            mime_parse_error: row.get(7).map_err(|e| anyhow!(e))?,
            session_encoding: row.get(8).map_err(|e| anyhow!(e))?,
            session_id: get_opt_uuid!(9)?,
            mailbox_id: get_opt_uuid!(10)?,
            mailbox_name: row.get(11).map_err(|e| anyhow!(e))?,
            mailbox_folder_id: get_opt_uuid!(12)?,
            mailbox_folder_name: row.get(13).map_err(|e| anyhow!(e))?,
            attachment_count: row.get(14).map_err(|e| anyhow!(e))?,
            is_unread: row.get::<_, i64>(15).map_err(|e| anyhow!(e))? != 0,
            relay_error: row.get(16).map_err(|e| anyhow!(e))?,
            secure_connection: row.get::<_, i64>(17).map_err(|e| anyhow!(e))? != 0,
            eight_bit_transport: row.get::<_, Option<i64>>(18).map_err(|e| anyhow!(e))?.map(|v| v != 0),
            has_bare_line_feed: row.get::<_, i64>(19).map_err(|e| anyhow!(e))? != 0,
            delivered_to: row.get(20).map_err(|e| anyhow!(e))?,
            mime_metadata: row.get(21).map_err(|e| anyhow!(e))?,
            body_text: row.get(22).map_err(|e| anyhow!(e))?,
            spam_score: row.get(23).map_err(|e| anyhow!(e))?,
            spam_threshold: row.get(24).map_err(|e| anyhow!(e))?,
            spam_is_spam: row.get::<_, Option<i64>>(25).map_err(|e| anyhow!(e))?.map(|v| v != 0),
            spam_action: row.get(26).map_err(|e| anyhow!(e))?,
            spam_rules: row.get(27).map_err(|e| anyhow!(e))?,
            spam_symbols: row.get(28).map_err(|e| anyhow!(e))?,
            spam_thresholds: row.get(29).map_err(|e| anyhow!(e))?,
            analysis_status: row.get(30).map_err(|e| anyhow!(e))?,
            analysis_warning_count: row.get(31).map_err(|e| anyhow!(e))?,
            analysis_summary_json: row.get(32).map_err(|e| anyhow!(e))?,
            analysis_results_json: row.get(33).map_err(|e| anyhow!(e))?,
            is_relayed: row.get::<_, i64>(34).map_err(|e| anyhow!(e))? > 0,
        })
    })();
    Ok(result)
}

fn map_session_row(row: &Row<'_>) -> rusqlite::Result<Result<SessionDb>> {
    let result: Result<SessionDb> = (|| {
        Ok(SessionDb {
            id: db_to_guid(&row.get::<_, String>(0)?)?,
            log: row.get(1).map_err(|e| anyhow!(e))?,
            number_of_messages: row.get(2).map_err(|e| anyhow!(e))?,
            client_address: row.get(3).map_err(|e| anyhow!(e))?,
            client_name: row.get(4).map_err(|e| anyhow!(e))?,
            end_date: row.get::<_, Option<String>>(5).map_err(|e| anyhow!(e))?.map(|s| db_to_date(&s)).transpose()?,
            start_date: db_to_date(&row.get::<_, String>(6).map_err(|e| anyhow!(e))?)?,
            session_error: row.get(7).map_err(|e| anyhow!(e))?,
            session_error_type: row.get(8).map_err(|e| anyhow!(e))?,
            has_bare_line_feed: row.get::<_, i64>(9).map_err(|e| anyhow!(e))? != 0,
        })
    })();
    Ok(result)
}

fn applied_set(conn: &Connection) -> Result<std::collections::HashSet<String>> {
    let mut stmt = conn.prepare("SELECT \"MigrationId\" FROM \"__EFMigrationsHistory\"")?;
    let mut set = std::collections::HashSet::new();
    for r in stmt.query_map([], |r| r.get::<_, String>(0))? {
        set.insert(r?);
    }
    Ok(set)
}

pub fn guid_to_db(id: Uuid) -> String {
    id.to_string().to_ascii_uppercase()
}

pub fn db_to_guid(s: &str) -> Result<Uuid> {
    Uuid::parse_str(s.trim()).with_context(|| format!("Invalid GUID in database: {s}"))
}

fn opt_bool_db(v: Option<bool>) -> Option<i32> {
    v.map(|b| b as i32)
}

pub fn date_to_db(d: DateTime<Utc>) -> String {
    d.format("%Y-%m-%d %H:%M:%S%.f").to_string()
}

pub fn db_to_date(s: &str) -> Result<DateTime<Utc>> {
    let s = s.trim();
    if let Ok(d) = DateTime::parse_from_rfc3339(s) {
        return Ok(d.with_timezone(&Utc));
    }
    for fmt in ["%Y-%m-%d %H:%M:%S%.f", "%Y-%m-%d %H:%M:%S", "%Y-%m-%dT%H:%M:%S%.f", "%Y-%m-%dT%H:%M:%S"] {
        if let Ok(naive) = NaiveDateTime::parse_from_str(s, fmt) {
            return Ok(Utc.from_utc_datetime(&naive));
        }
    }
    bail!("Invalid date value in database: {s}")
}
