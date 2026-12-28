//! Dedicated local-first SQLite WAL + FTS5 database (`mail.db`) for Mail mode.
//!
//! Split by subject mirroring `src-tauri/src/storage/db/` (ADR 0113):
//! - `accounts`: accounts, identities, sync state, settings, mail sessions, blob LRU
//! - `messages`: mailboxes, messages, thread aggregation, FTS5 search
//! - `outbox`: crash-safe Undo Send submission queue
//! - `links`: Space Links and Space Mail Rules

mod accounts;
mod blobs;
mod classification_rules;
mod messages;
mod outbox;
pub(crate) mod reminders;
mod rows;
mod search_query;
pub(crate) mod smart_views;
mod snooze;
#[cfg(test)]
mod tests;
mod threads;

pub use accounts::MailSyncState;
pub use blobs::{MailBlobRecord, MailSessionRecord};
pub use snooze::SnoozeRow;

use std::collections::HashSet;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::Connection;

use crate::mail::error::MailError;
use crate::mail::types::{AccountSyncStatus, AuthKind, OutboxStatus, ProviderKind, SmartCategory};

const SCHEMA_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS mail_accounts (
    id TEXT PRIMARY KEY,
    provider TEXT NOT NULL,
    auth_kind TEXT NOT NULL,
    email TEXT NOT NULL,
    display_name TEXT,
    jmap_account_id TEXT,
    status TEXT NOT NULL,
    last_error TEXT,
    last_synced_at INTEGER,
    credential_backend TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL,
    session_url TEXT
);

CREATE TABLE IF NOT EXISTS mail_identities (
    id TEXT NOT NULL,
    account_id TEXT NOT NULL,
    name TEXT NOT NULL,
    email TEXT NOT NULL,
    reply_to TEXT NOT NULL,
    text_signature TEXT NOT NULL,
    html_signature TEXT NOT NULL,
    may_delete INTEGER NOT NULL,
    PRIMARY KEY (account_id, id),
    FOREIGN KEY (account_id) REFERENCES mail_accounts(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS mail_mailboxes (
    id TEXT NOT NULL,
    account_id TEXT NOT NULL,
    name TEXT NOT NULL,
    parent_id TEXT,
    role TEXT,
    sort_order INTEGER NOT NULL,
    total_emails INTEGER NOT NULL,
    unread_emails INTEGER NOT NULL,
    total_threads INTEGER NOT NULL,
    unread_threads INTEGER NOT NULL,
    PRIMARY KEY (account_id, id),
    FOREIGN KEY (account_id) REFERENCES mail_accounts(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS mail_threads (
    id TEXT NOT NULL,
    account_id TEXT NOT NULL,
    subject TEXT NOT NULL,
    snippet TEXT NOT NULL,
    participants_json TEXT NOT NULL,
    last_received_at INTEGER NOT NULL,
    message_count INTEGER NOT NULL,
    unread_count INTEGER NOT NULL,
    is_flagged INTEGER NOT NULL,
    has_attachments INTEGER NOT NULL,
    smart_category TEXT NOT NULL,
    smart_category_override TEXT,
    mailbox_ids_json TEXT NOT NULL,
    PRIMARY KEY (account_id, id),
    FOREIGN KEY (account_id) REFERENCES mail_accounts(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS mail_messages (
    id TEXT NOT NULL,
    account_id TEXT NOT NULL,
    thread_id TEXT NOT NULL,
    mailbox_ids_json TEXT NOT NULL,
    from_json TEXT NOT NULL,
    to_json TEXT NOT NULL,
    cc_json TEXT NOT NULL,
    bcc_json TEXT NOT NULL,
    reply_to_json TEXT NOT NULL,
    subject TEXT NOT NULL,
    received_at INTEGER NOT NULL,
    sent_at INTEGER,
    preview TEXT NOT NULL,
    text_body TEXT,
    html_body_sanitized TEXT,
    has_remote_images INTEGER NOT NULL,
    is_seen INTEGER NOT NULL,
    is_flagged INTEGER NOT NULL,
    is_draft INTEGER NOT NULL,
    is_junk INTEGER NOT NULL DEFAULT 0,
    smart_category TEXT NOT NULL,
    auth_results_json TEXT,
    list_unsubscribe TEXT,
    headers_json TEXT NOT NULL,
    message_id TEXT,
    in_reply_to_json TEXT NOT NULL DEFAULT '[]',
    references_json TEXT NOT NULL DEFAULT '[]',
    PRIMARY KEY (account_id, id),
    FOREIGN KEY (account_id) REFERENCES mail_accounts(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS mail_attachments (
    account_id TEXT NOT NULL,
    message_id TEXT NOT NULL,
    blob_id TEXT NOT NULL,
    part_id TEXT NOT NULL,
    name TEXT,
    mime_type TEXT NOT NULL,
    size INTEGER NOT NULL,
    cid TEXT,
    is_inline INTEGER NOT NULL,
    PRIMARY KEY (account_id, message_id, blob_id, part_id),
    FOREIGN KEY (account_id, message_id) REFERENCES mail_messages(account_id, id) ON DELETE CASCADE
);

CREATE VIRTUAL TABLE IF NOT EXISTS mail_messages_fts USING fts5(
    account_id UNINDEXED,
    message_id UNINDEXED,
    thread_id UNINDEXED,
    subject,
    sender,
    text_body
);

CREATE TABLE IF NOT EXISTS mail_sync_state (
    account_id TEXT PRIMARY KEY,
    mailbox_state TEXT NOT NULL,
    thread_state TEXT NOT NULL,
    email_state TEXT NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    -- THE HIGHEST `received_at` SEEN FOR THIS ACCOUNT — the new-mail watermark.
    -- NULL means "never counted", which is NOT the same as 0: a NULL row must not
    -- be read as "every message is new", or the first sync after this column
    -- lands would alert on the entire mailbox. The writer treats NULL as
    -- "seed silently, do not alert"; see `count_and_advance_new_mail_watermark`.
    new_mail_watermark_ms INTEGER,
    FOREIGN KEY (account_id) REFERENCES mail_accounts(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS mail_outbox (
    id TEXT PRIMARY KEY,
    account_id TEXT NOT NULL,
    draft_email_id TEXT NOT NULL,
    identity_id TEXT NOT NULL,
    subject TEXT NOT NULL,
    to_summary TEXT NOT NULL,
    send_at_ms INTEGER NOT NULL,
    status TEXT NOT NULL,
    attempts INTEGER NOT NULL,
    last_error TEXT,
    created_at_ms INTEGER NOT NULL,
    FOREIGN KEY (account_id) REFERENCES mail_accounts(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS mail_sessions (
    session_id TEXT PRIMARY KEY,
    account_id TEXT NOT NULL,
    thread_id TEXT NOT NULL,
    kind TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL,
    FOREIGN KEY (account_id) REFERENCES mail_accounts(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS mail_settings (
    key TEXT PRIMARY KEY,
    value_json TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS mail_blobs (
    account_id TEXT NOT NULL,
    blob_id TEXT NOT NULL,
    file_path TEXT NOT NULL,
    size_bytes INTEGER NOT NULL,
    last_accessed_ms INTEGER NOT NULL,
    PRIMARY KEY (account_id, blob_id),
    FOREIGN KEY (account_id) REFERENCES mail_accounts(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS mail_snoozes (
    account_id TEXT NOT NULL,
    thread_id TEXT NOT NULL,
    until_ms INTEGER NOT NULL,
    since_ms INTEGER NOT NULL,
    no_reply INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (account_id, thread_id),
    FOREIGN KEY (account_id) REFERENCES mail_accounts(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS mail_smart_views (
    id TEXT PRIMARY KEY,
    account_id TEXT,
    name TEXT NOT NULL,
    icon TEXT NOT NULL,
    query TEXT NOT NULL,
    sort_order INTEGER NOT NULL,
    is_builtin INTEGER NOT NULL DEFAULT 0,
    is_hidden INTEGER NOT NULL DEFAULT 0,
    created_at_ms INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS mail_classification_rules (
    id TEXT PRIMARY KEY,
    account_id TEXT,
    match_type TEXT NOT NULL,
    match_value TEXT NOT NULL,
    target_category TEXT NOT NULL,
    source TEXT NOT NULL,
    reason TEXT,
    enabled INTEGER NOT NULL DEFAULT 1,
    created_at_ms INTEGER NOT NULL,
    last_matched_at_ms INTEGER
);

CREATE TABLE IF NOT EXISTS mail_thread_reminders (
    account_id TEXT NOT NULL,
    thread_id TEXT NOT NULL,
    kind TEXT NOT NULL,
    summary TEXT,
    due_at_ms INTEGER,
    last_message_id TEXT NOT NULL,
    dismissed_at_ms INTEGER,
    updated_at_ms INTEGER NOT NULL,
    PRIMARY KEY (account_id, thread_id),
    FOREIGN KEY (account_id) REFERENCES mail_accounts(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_mail_messages_thread
    ON mail_messages(account_id, thread_id, received_at);
CREATE INDEX IF NOT EXISTS idx_mail_messages_account_received
    ON mail_messages(account_id, received_at DESC);
CREATE INDEX IF NOT EXISTS idx_mail_threads_received
    ON mail_threads(account_id, last_received_at DESC);
CREATE INDEX IF NOT EXISTS idx_mail_outbox_status_send_at
    ON mail_outbox(status, send_at_ms);
CREATE INDEX IF NOT EXISTS idx_mail_blobs_lru
    ON mail_blobs(last_accessed_ms ASC);
CREATE INDEX IF NOT EXISTS idx_mail_snoozes_due
    ON mail_snoozes(until_ms);
CREATE INDEX IF NOT EXISTS idx_mail_classification_rules_lookup
    ON mail_classification_rules(enabled, match_type, match_value);
CREATE INDEX IF NOT EXISTS idx_mail_thread_reminders_active
    ON mail_thread_reminders(account_id, kind, dismissed_at_ms, updated_at_ms);
"#;

/// Local-first SQLite store for all Mail mode data (`mail.db`).
pub struct MailDb {
    conn: Mutex<Connection>,
    pub(super) backfilled_reminder_accounts: Mutex<HashSet<String>>,
}

impl MailDb {
    /// Opens (or creates) `mail.db` at `path` with WAL mode, foreign keys, and
    /// idempotent schema initialization.
    pub fn open(path: &Path) -> Result<Self, MailError> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|e| MailError::Io(e.to_string()))?;
            }
        }
        let conn = Connection::open(path).map_err(db_err)?;
        init_schema(&conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
            backfilled_reminder_accounts: Mutex::new(HashSet::new()),
        })
    }

    /// Opens an in-memory `MailDb` initialized with the full production schema.
    #[cfg(test)]
    pub fn open_in_memory() -> Result<Self, MailError> {
        let conn = Connection::open_in_memory().map_err(db_err)?;
        init_schema(&conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
            backfilled_reminder_accounts: Mutex::new(HashSet::new()),
        })
    }

    pub(super) fn lock_conn(&self) -> MutexGuard<'_, Connection> {
        // Single shared SQLite connection; a panic mid-transaction can leave it unusable.
        self.conn.lock().expect("mail db mutex poisoned")
    }
}

fn init_schema(conn: &Connection) -> Result<(), MailError> {
    conn.execute_batch(
        "PRAGMA foreign_keys = ON;\n\
         PRAGMA journal_mode = WAL;\n\
         PRAGMA synchronous = NORMAL;\n\
         PRAGMA busy_timeout = 5000;",
    )
    .map_err(db_err)?;
    conn.execute_batch(SCHEMA_SQL).map_err(db_err)?;
    ensure_session_url_column(conn)?;
    ensure_message_threading_columns(conn)?;
    ensure_new_mail_watermark_column(conn)?;
    ensure_message_is_junk_column(conn)?;
    ensure_thread_override_column(conn)?;
    smart_views::seed_builtin_smart_views(conn)?;
    Ok(())
}

/// Add `mail_sync_state.new_mail_watermark_ms` to a database created before it
/// existed, following the `PRAGMA table_info`-then-`ALTER TABLE` pattern of
/// [`ensure_message_threading_columns`].
///
/// DELIBERATELY NULLABLE, AND THAT IS THE WHOLE SAFETY STORY. `CREATE TABLE IF
/// NOT EXISTS` cannot add a column to a table that already exists, so this is the
/// only way an existing `mail.db` gets one. A `NOT NULL DEFAULT 0` here would mean
/// "everything arrived at epoch zero", and the first delta sync would then count
/// the entire mailbox as new mail — one alert per existing message on the first
/// run after upgrading.
///
/// NULL is instead the sentinel for "never counted": the writer seeds the
/// watermark from the mailbox WITHOUT alerting, so the first sync after the
/// upgrade is silent and the second one is honest. ⚠ That is only true while the
/// reader distinguishes NULL from 0 — a `COALESCE(…, 0)` anywhere on that path
/// reintroduces the alert storm this column exists to avoid.
fn ensure_new_mail_watermark_column(conn: &Connection) -> Result<(), MailError> {
    let cols = {
        let mut stmt = conn
            .prepare("PRAGMA table_info(mail_sync_state)")
            .map_err(db_err)?;
        let names = stmt
            .query_map([], |row| row.get::<_, String>(1))
            .map_err(db_err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_err)?;
        names
    };
    if cols.iter().any(|c| c == "new_mail_watermark_ms") {
        return Ok(());
    }
    conn.execute_batch("ALTER TABLE mail_sync_state ADD COLUMN new_mail_watermark_ms INTEGER;")
        .map_err(db_err)?;
    Ok(())
}

fn ensure_session_url_column(conn: &Connection) -> Result<(), MailError> {
    let has_col = {
        let mut stmt = conn
            .prepare("PRAGMA table_info(mail_accounts)")
            .map_err(db_err)?;
        let cols = stmt
            .query_map([], |row| row.get::<_, String>(1))
            .map_err(db_err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_err)?;
        cols.iter().any(|name| name == "session_url")
    };
    if !has_col {
        conn.execute_batch("ALTER TABLE mail_accounts ADD COLUMN session_url TEXT;")
            .map_err(db_err)?;
    }
    Ok(())
}

/// Adds the three RFC 5322 threading columns to a `mail_messages` table written
/// before they existed, following the `PRAGMA table_info`-then-`ALTER TABLE`
/// pattern of [`ensure_session_url_column`].
///
/// `SCHEMA_SQL`'s `CREATE TABLE IF NOT EXISTS` cannot do this job: it is a no-op
/// against the existing table, so without this every pre-existing mail database
/// would answer `no such column: message_id` on the first read the composer does.
/// The two `NOT NULL` columns carry a constant `DEFAULT`, which is what makes the
/// add legal on a non-empty table and gives rows written by the old writer the
/// empty-list default rather than an error.
fn ensure_message_threading_columns(conn: &Connection) -> Result<(), MailError> {
    let cols = {
        let mut stmt = conn
            .prepare("PRAGMA table_info(mail_messages)")
            .map_err(db_err)?;
        let names = stmt
            .query_map([], |row| row.get::<_, String>(1))
            .map_err(db_err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_err)?;
        names
    };
    let missing = |name: &str| !cols.iter().any(|c| c == name);
    // One batch, so a database that is missing two of the three is upgraded by a
    // single statement run; each guard is what keeps a re-run idempotent.
    let mut ddl = String::new();
    if missing("message_id") {
        ddl.push_str("ALTER TABLE mail_messages ADD COLUMN message_id TEXT;");
    }
    if missing("in_reply_to_json") {
        ddl.push_str(
            "ALTER TABLE mail_messages ADD COLUMN in_reply_to_json TEXT NOT NULL DEFAULT '[]';",
        );
    }
    if missing("references_json") {
        ddl.push_str(
            "ALTER TABLE mail_messages ADD COLUMN references_json TEXT NOT NULL DEFAULT '[]';",
        );
    }
    if !ddl.is_empty() {
        conn.execute_batch(&ddl).map_err(db_err)?;
    }
    Ok(())
}

/// Adds `mail_messages.is_junk` to a database written before it existed,
/// following the `PRAGMA table_info`-then-`ALTER TABLE` pattern of
/// [`ensure_message_threading_columns`]. It is a SEPARATE helper because that
/// function's contract names three RFC 5322 threading columns, and a junk flag
/// is not one of them.
///
/// `CREATE TABLE IF NOT EXISTS` cannot do this job: it is a no-op against the
/// existing table, so the ALTER is the only path a pre-existing `mail.db` has
/// to the column. `NOT NULL DEFAULT 0` is legal here — unlike the watermark
/// column in [`ensure_new_mail_watermark_column`], where the same default was
/// REJECTED — because 0 means "not junk", which is the correct answer for every
/// row the old writer produced; there is no count-from-zero hazard.
fn ensure_message_is_junk_column(conn: &Connection) -> Result<(), MailError> {
    let cols = {
        let mut stmt = conn
            .prepare("PRAGMA table_info(mail_messages)")
            .map_err(db_err)?;
        let names = stmt
            .query_map([], |row| row.get::<_, String>(1))
            .map_err(db_err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_err)?;
        names
    };
    if !cols.iter().any(|c| c == "is_junk") {
        conn.execute_batch(
            "ALTER TABLE mail_messages ADD COLUMN is_junk INTEGER NOT NULL DEFAULT 0;",
        )
        .map_err(db_err)?;
    }
    Ok(())
}

fn ensure_thread_override_column(conn: &Connection) -> Result<(), MailError> {
    let cols = {
        let mut stmt = conn
            .prepare("PRAGMA table_info(mail_threads)")
            .map_err(db_err)?;
        let names = stmt
            .query_map([], |row| row.get::<_, String>(1))
            .map_err(db_err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_err)?;
        names
    };
    if !cols.iter().any(|c| c == "smart_category_override") {
        conn.execute_batch("ALTER TABLE mail_threads ADD COLUMN smart_category_override TEXT;")
            .map_err(db_err)?;
    }
    Ok(())
}

pub(super) fn db_err(err: impl std::fmt::Display) -> MailError {
    MailError::Db(err.to_string())
}

pub(super) fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub(super) fn provider_to_str(provider: ProviderKind) -> &'static str {
    match provider {
        ProviderKind::FastmailJmap => "fastmailJmap",
    }
}

pub(super) fn provider_from_str(s: &str) -> Result<ProviderKind, MailError> {
    match s {
        "fastmailJmap" => Ok(ProviderKind::FastmailJmap),
        other => Err(MailError::Db(format!("unknown mail provider `{other}`"))),
    }
}

pub(super) fn auth_kind_to_str(kind: AuthKind) -> &'static str {
    match kind {
        AuthKind::OAuth => "oauth",
        AuthKind::ApiToken => "apiToken",
    }
}

pub(super) fn auth_kind_from_str(s: &str) -> Result<AuthKind, MailError> {
    match s {
        "oauth" => Ok(AuthKind::OAuth),
        "apiToken" => Ok(AuthKind::ApiToken),
        other => Err(MailError::Db(format!("unknown mail auth kind `{other}`"))),
    }
}

pub(super) fn status_to_str(status: AccountSyncStatus) -> &'static str {
    match status {
        AccountSyncStatus::Idle => "idle",
        AccountSyncStatus::Syncing => "syncing",
        AccountSyncStatus::Error => "error",
        AccountSyncStatus::AuthRequired => "authRequired",
        AccountSyncStatus::TempLocked => "tempLocked",
    }
}

pub(super) fn status_from_str(s: &str) -> Result<AccountSyncStatus, MailError> {
    match s {
        "idle" => Ok(AccountSyncStatus::Idle),
        "syncing" => Ok(AccountSyncStatus::Syncing),
        "error" => Ok(AccountSyncStatus::Error),
        "authRequired" => Ok(AccountSyncStatus::AuthRequired),
        "tempLocked" => Ok(AccountSyncStatus::TempLocked),
        other => Err(MailError::Db(format!("unknown account status `{other}`"))),
    }
}

pub(super) fn smart_category_to_str(category: SmartCategory) -> &'static str {
    match category {
        SmartCategory::People => "people",
        SmartCategory::Notifications => "notifications",
        SmartCategory::Newsletters => "newsletters",
        SmartCategory::Invitations => "invitations",
    }
}

pub(super) fn smart_category_from_str(s: &str) -> Result<SmartCategory, MailError> {
    match s {
        "people" | "direct" => Ok(SmartCategory::People),
        "notifications" => Ok(SmartCategory::Notifications),
        "newsletters" => Ok(SmartCategory::Newsletters),
        "invitations" => Ok(SmartCategory::Invitations),
        other => Err(MailError::Db(format!("unknown smart category `{other}`"))),
    }
}

pub(super) fn outbox_status_to_str(status: OutboxStatus) -> &'static str {
    match status {
        OutboxStatus::Queued => "queued",
        OutboxStatus::Sending => "sending",
        OutboxStatus::Sent => "sent",
        OutboxStatus::Cancelled => "cancelled",
        OutboxStatus::Failed => "failed",
    }
}

pub(super) fn outbox_status_from_str(s: &str) -> Result<OutboxStatus, MailError> {
    match s {
        "queued" => Ok(OutboxStatus::Queued),
        "sending" => Ok(OutboxStatus::Sending),
        "sent" => Ok(OutboxStatus::Sent),
        "cancelled" => Ok(OutboxStatus::Cancelled),
        "failed" => Ok(OutboxStatus::Failed),
        other => Err(MailError::Db(format!("unknown outbox status `{other}`"))),
    }
}
