//! Unit tests for `mail.db` (WAL, accounts, messages/FTS5, LRU) — and the
//! `mod` declarations of ADR 0113's mirror children.
//!
//! This file used to be `mail/db/tests.rs`. A `tests.rs` SIBLING is classified as
//! PRODUCTION by the size ratchet (only a `tests/` DIRECTORY is the test class), so
//! the file was ratcheted at 700 against a 1,000 test gate — and the outbox cases
//! pushed it over. The documented shape is `mod tests;` + a `tests/` directory
//! (`find src-tauri/src -name 'tests.rs'` is supposed to report 0 sites; this was one
//! of them), so the move is the fix and the mirror child `tests/outbox.rs` is where
//! the queue-row subject lives.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use tempfile::TempDir;

use crate::mail::db::{MailDb, MailSyncState};
use crate::mail::types::{
    AccountSyncStatus, AuthHeaderResult, AuthKind, EmailAddress, MailAccount, MailAttachment,
    MailIdentity, MailMessage, MailSettings, Mailbox, OutboxEntry, OutboxStatus, ProviderKind,
    SmartCategory,
};

mod outbox;
mod search_sort_and_signatures;
mod smart_views;

fn seed_account(db: &MailDb, id: &str) {
    db.upsert_account(&MailAccount {
        id: id.into(),
        provider: ProviderKind::FastmailJmap,
        auth_kind: AuthKind::OAuth,
        email: format!("{id}@fastmail.com"),
        display_name: Some("Test User".into()),
        jmap_account_id: Some("u100".into()),
        status: AccountSyncStatus::Idle,
        last_error: None,
        last_synced_at: None,
        credential_backend: "keyring".into(),
    })
    .expect("seed account");
}

fn sample_msg(
    id: &str,
    thread_id: &str,
    received_at: i64,
    subject: &str,
    body: &str,
) -> MailMessage {
    MailMessage {
        id: id.into(),
        account_id: "acc_1".into(),
        thread_id: thread_id.into(),
        mailbox_ids: vec!["mb_inbox".into()],
        from: vec![EmailAddress {
            name: Some("Alice".into()),
            email: "alice@example.com".into(),
        }],
        to: vec![EmailAddress {
            name: None,
            email: "bob@fastmail.com".into(),
        }],
        cc: vec![],
        bcc: vec![],
        reply_to: vec![],
        subject: subject.into(),
        received_at,
        sent_at: Some(received_at),
        preview: body.into(),
        text_body: Some(body.into()),
        html_body_sanitized: Some(format!("<p>{body}</p>")),
        has_remote_images: false,
        is_seen: false,
        is_flagged: false,
        is_draft: false,
        is_junk: false,
        smart_category: SmartCategory::People,
        auth_results: Some(AuthHeaderResult {
            spf: Some("pass".into()),
            dkim: Some("pass".into()),
            dmarc: Some("pass".into()),
            raw: Some("spf=pass".into()),
        }),
        list_unsubscribe: None,
        message_id: None,
        in_reply_to: vec![],
        references: vec![],
        attachments: vec![],
    }
}

#[test]
fn file_backed_db_opens_with_wal_and_foreign_keys() {
    let dir = TempDir::new().expect("tempdir");
    let path = dir.path().join("nested").join("mail.db");
    let db = MailDb::open(&path).expect("open mail.db");
    let conn = db.lock_conn();
    let mode: String = conn
        .query_row("PRAGMA journal_mode", [], |r| r.get(0))
        .expect("journal_mode");
    let fk: i64 = conn
        .query_row("PRAGMA foreign_keys", [], |r| r.get(0))
        .expect("foreign_keys");
    assert_eq!(mode.to_lowercase(), "wal");
    assert_eq!(fk, 1);
    drop(conn);

    let _db2 = MailDb::open(&path).expect("reopen mail.db idempotently");
}

#[test]
fn account_identity_sync_state_and_settings_round_trip() {
    let db = MailDb::open_in_memory().expect("in-memory db");
    let acc = MailAccount {
        id: "acc_1".into(),
        provider: ProviderKind::FastmailJmap,
        auth_kind: AuthKind::OAuth,
        email: "alice@fastmail.com".into(),
        display_name: Some("Alice".into()),
        jmap_account_id: Some("u42".into()),
        status: AccountSyncStatus::Idle,
        last_error: None,
        last_synced_at: Some(1_000),
        credential_backend: "keyring".into(),
    };
    db.upsert_account(&acc).expect("upsert account");
    assert_eq!(db.get_account("acc_1").unwrap(), Some(acc));
    assert_eq!(db.list_accounts().unwrap().len(), 1);

    db.update_account_status("acc_1", AccountSyncStatus::Error, Some("timeout"), None)
        .expect("update status");
    let updated = db.get_account("acc_1").unwrap().unwrap();
    assert_eq!(updated.status, AccountSyncStatus::Error);
    assert_eq!(updated.last_error.as_deref(), Some("timeout"));
    assert_eq!(updated.last_synced_at, Some(1_000));

    let identities = vec![MailIdentity {
        id: "id_1".into(),
        account_id: "acc_1".into(),
        name: "Alice".into(),
        email: "alice@fastmail.com".into(),
        reply_to: vec![EmailAddress {
            name: Some("Alice Reply".into()),
            email: "reply@fastmail.com".into(),
        }],
        text_signature: "-- Alice".into(),
        html_signature: "<p>Alice</p>".into(),
        may_delete: false,
    }];
    db.replace_identities("acc_1", &identities).unwrap();
    assert_eq!(db.list_identities("acc_1").unwrap(), identities);

    let sync = MailSyncState {
        account_id: "acc_1".into(),
        mailbox_state: "mb_1".into(),
        thread_state: "th_2".into(),
        email_state: "em_3".into(),
        updated_at_ms: 5_000,
    };
    db.set_sync_state(&sync).unwrap();
    assert_eq!(db.get_sync_state("acc_1").unwrap(), Some(sync));

    assert_eq!(db.get_settings().unwrap(), MailSettings::default());
    let custom = MailSettings {
        undo_send_secs: 15,
        translation_model: Some("claude-sonnet".into()),
        sync_days: 30,
        max_bootstrap_threads: 200,
        blob_cache_mb: 128,
        remote_images_enabled_by_default: true,
        default_identity_ids: [("acc_1".into(), "id_2".into())].into_iter().collect(),
        ..MailSettings::default()
    };
    db.save_settings(&custom).unwrap();
    assert_eq!(db.get_settings().unwrap(), custom);
    assert!(
        db.get_settings().unwrap().remote_images_enabled_by_default,
        "the true-valued field must survive the in-memory save/reload round trip"
    );

    assert!(db.delete_account("acc_1").unwrap());
    assert_eq!(db.get_account("acc_1").unwrap(), None);
    assert_eq!(db.get_sync_state("acc_1").unwrap(), None);
}

/// Settings persistence across a database close/reopen: `save_settings` must
/// durably write to `mail.db`, not just to the live connection, or a restart
/// would silently revert the user's remote-images preference to the default.
#[test]
fn settings_with_remote_images_enabled_by_default_survives_db_reopen() {
    let dir = TempDir::new().expect("tempdir");
    let path = dir.path().join("mail.db");

    let custom = MailSettings {
        remote_images_enabled_by_default: true,
        ..MailSettings::default()
    };
    {
        let db = MailDb::open(&path).expect("open mail.db");
        db.save_settings(&custom).unwrap();
    } // first MailDb dropped — connection closed

    let reopened = MailDb::open(&path).expect("reopen mail.db");
    let reloaded = reopened.get_settings().unwrap();
    assert!(
        reloaded.remote_images_enabled_by_default,
        "remote_images_enabled_by_default must still be true after close/reopen"
    );
    assert_eq!(reloaded, custom);
}

#[test]
fn mail_sessions_and_blob_lru_eviction() {
    let db = MailDb::open_in_memory().expect("in-memory db");
    seed_account(&db, "acc_1");

    db.record_mail_session("sess_sidecar", "acc_1", "t1", "mail_sidecar")
        .unwrap();
    db.record_mail_session("sess_handoff", "acc_1", "t1", "space_handoff")
        .unwrap();
    assert!(db
        .record_mail_session("sess_bad", "acc_1", "t1", "unknown")
        .is_err());

    assert_eq!(
        db.mail_sidecar_session_ids().unwrap(),
        HashSet::from(["sess_sidecar".to_string()])
    );
    assert_eq!(
        db.list_mail_sessions(Some("acc_1"), Some("t1"))
            .unwrap()
            .len(),
        2
    );

    db.touch_blob("acc_1", "b1", Path::new("/cache/b1"), 100, 10)
        .unwrap();
    db.touch_blob("acc_1", "b2", Path::new("/cache/b2"), 100, 20)
        .unwrap();
    db.touch_blob("acc_1", "b3", Path::new("/cache/b3"), 100, 30)
        .unwrap();
    db.touch_blob("acc_1", "b1", Path::new("/cache/b1"), 100, 40)
        .unwrap();

    let evicted = db.evict_blobs_to_cap(150).unwrap();
    assert_eq!(
        evicted,
        vec![PathBuf::from("/cache/b2"), PathBuf::from("/cache/b3")]
    );
    assert!(db.get_blob("acc_1", "b2").unwrap().is_none());
    assert!(db.get_blob("acc_1", "b3").unwrap().is_none());
    assert!(db.get_blob("acc_1", "b1").unwrap().is_some());
}

#[test]
fn mailbox_crud_and_thread_aggregation_and_fts5_search() {
    let db = MailDb::open_in_memory().expect("in-memory db");
    seed_account(&db, "acc_1");

    let mb_inbox = Mailbox {
        id: "mb_inbox".into(),
        account_id: "acc_1".into(),
        name: "Inbox".into(),
        parent_id: None,
        role: Some("inbox".into()),
        sort_order: 1,
        total_emails: 2,
        unread_emails: 1,
        total_threads: 1,
        unread_threads: 1,
    };
    let mb_archive = Mailbox {
        id: "mb_archive".into(),
        account_id: "acc_1".into(),
        name: "Archive".into(),
        parent_id: None,
        role: Some("archive".into()),
        sort_order: 2,
        total_emails: 0,
        unread_emails: 0,
        total_threads: 0,
        unread_threads: 0,
    };
    db.replace_mailboxes("acc_1", &[mb_archive.clone(), mb_inbox])
        .unwrap();
    assert_eq!(db.list_mailboxes("acc_1").unwrap()[0].id, "mb_inbox");
    db.delete_mailboxes("acc_1", &["mb_archive".into()])
        .unwrap();
    assert_eq!(db.list_mailboxes("acc_1").unwrap().len(), 1);
    db.upsert_mailboxes("acc_1", &[mb_archive]).unwrap();
    assert_eq!(db.list_mailboxes("acc_1").unwrap().len(), 2);

    let mut m1 = sample_msg(
        "m1",
        "t1",
        1000,
        "Quarterly invoice-42",
        "Please review Q4 numbers",
    );
    m1.is_seen = true;
    m1.attachments = vec![MailAttachment {
        blob_id: "blob_pdf".into(),
        part_id: Some("p1".into()),
        name: Some("invoice.pdf".into()),
        mime_type: "application/pdf".into(),
        size: 1024,
        cid: None,
        is_inline: false,
    }];
    let mut m2 = sample_msg(
        "m2",
        "t1",
        2000,
        "Quarterly invoice-42",
        "Updated total attached",
    );
    m2.is_flagged = true;
    m2.from = vec![EmailAddress {
        name: Some("Carol".into()),
        email: "carol@example.com".into(),
    }];
    let mut m3 = sample_msg("m3", "t2", 1500, "Weekly Rust digest", "New crate releases");
    m3.mailbox_ids = vec!["mb_archive".into()];
    m3.smart_category = SmartCategory::Newsletters;

    db.upsert_messages_and_rebuild_threads("acc_1", &[m1, m2, m3])
        .unwrap();

    let inbox = db
        .list_threads("acc_1", Some("mb_inbox"), None, 50, 0)
        .unwrap();
    assert_eq!(inbox.len(), 1);
    assert_eq!(inbox[0].message_count, 2);
    assert_eq!(inbox[0].unread_count, 1);
    assert!(inbox[0].is_flagged);
    assert!(inbox[0].has_attachments);
    assert_eq!(inbox[0].participants.len(), 2);

    let newsletters = db
        .list_threads("acc_1", None, Some(SmartCategory::Newsletters), 50, 0)
        .unwrap();
    assert_eq!(newsletters.len(), 1);
    assert_eq!(newsletters[0].id, "t2");

    let detail = db.get_thread("acc_1", "t1").unwrap().expect("thread t1");
    assert_eq!(detail.messages.len(), 2);
    assert_eq!(detail.messages[0].attachments.len(), 1);

    let hits = db
        .search_fts("acc_1", "invoice-42 carol@example.com", None, false, 20)
        .unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].id, "t1");
    assert!(db
        .search_fts("acc_1", "   ", None, false, 20)
        .unwrap()
        .is_empty());

    db.destroy_messages("acc_1", &["m2".into()]).unwrap();
    let after_one = db.get_thread("acc_1", "t1").unwrap().unwrap();
    assert_eq!(after_one.summary.message_count, 1);
    assert!(!after_one.summary.is_flagged);
    assert_eq!(after_one.summary.unread_count, 0);

    db.destroy_messages("acc_1", &["m1".into()]).unwrap();
    assert!(db.get_thread("acc_1", "t1").unwrap().is_none());
    assert!(db
        .search_fts("acc_1", "invoice", None, false, 20)
        .unwrap()
        .is_empty());
}

#[test]
fn outbox_lifecycle_undo_send_and_due_selection() {
    let db = MailDb::open_in_memory().expect("in-memory db");
    seed_account(&db, "acc_1");

    let mk = |id: &str, send_at_ms: i64| OutboxEntry {
        id: id.into(),
        account_id: "acc_1".into(),
        draft_email_id: format!("draft_{id}"),
        identity_id: "id_1".into(),
        subject: "Hello".into(),
        to_summary: "bob@example.com".into(),
        send_at_ms,
        status: OutboxStatus::Queued,
        attempts: 0,
        last_error: None,
        created_at_ms: 1000,
    };
    db.enqueue_outbox(&mk("o1", 2000)).unwrap();
    db.enqueue_outbox(&mk("o2", 5000)).unwrap();
    db.enqueue_outbox(&mk("o3", 3000)).unwrap();

    assert!(db.cancel_outbox("o1").unwrap());
    assert!(!db.cancel_outbox("o1").unwrap());
    assert_eq!(
        db.get_outbox_entry("o1").unwrap().unwrap().status,
        OutboxStatus::Cancelled
    );

    let due = db.due_outbox_entries(4000).unwrap();
    assert_eq!(due.len(), 1);
    assert_eq!(due[0].id, "o3");

    assert!(db.mark_outbox_sending("o3").unwrap());
    assert!(!db.cancel_outbox("o3").unwrap());
    assert_eq!(db.get_outbox_entry("o3").unwrap().unwrap().attempts, 1);

    db.mark_outbox_sent("o3").unwrap();
    assert_eq!(
        db.get_outbox_entry("o3").unwrap().unwrap().status,
        OutboxStatus::Sent
    );

    assert!(db.mark_outbox_sending("o2").unwrap());
    db.mark_outbox_failed("o2", "503 unavailable").unwrap();
    let active = db.list_active_outbox(Some("acc_1")).unwrap();
    assert_eq!(active.len(), 1);
    assert_eq!(active[0].status, OutboxStatus::Failed);
}

#[test]
fn html_only_fts_duplicate_attachments_fts_filters_and_session_url_migration() {
    // 1. Legacy DB without session_url column migrates cleanly on MailDb::open.
    let dir = TempDir::new().unwrap();
    let legacy_path = dir.path().join("legacy.db");
    {
        let conn = rusqlite::Connection::open(&legacy_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE mail_accounts (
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
                created_at_ms INTEGER NOT NULL
            );",
        )
        .unwrap();
    }
    let db = MailDb::open(&legacy_path).expect("migrates legacy mail_accounts");
    seed_account(&db, "acc_1");
    db.set_account_session_url("acc_1", "https://custom.jmap.example/.well-known/jmap")
        .unwrap();
    assert_eq!(
        db.get_account_session_url("acc_1").unwrap().as_deref(),
        Some("https://custom.jmap.example/.well-known/jmap")
    );

    // 2. HTML-only message (text_body = None) + duplicate attachment key upserts & indexes FTS5.
    let mut html_only = sample_msg("m_html", "t_html", 3000, "Receipts", "preview");
    html_only.text_body = None;
    html_only.html_body_sanitized =
        Some("<div><p>Unique <b>quasar-token</b> inside HTML</p></div>".into());
    html_only.mailbox_ids = vec!["mb_archive".into()];
    html_only.is_seen = false;
    let dup_att = MailAttachment {
        blob_id: "b_dup".into(),
        part_id: Some("p1".into()),
        name: Some("a.pdf".into()),
        mime_type: "application/pdf".into(),
        size: 10,
        cid: None,
        is_inline: false,
    };
    html_only.attachments = vec![dup_att.clone(), dup_att];

    let mut seen_inbox = sample_msg("m_seen", "t_seen", 4000, "Receipts", "quasar-token seen");
    seen_inbox.mailbox_ids = vec!["mb_inbox".into()];
    seen_inbox.is_seen = true;

    db.upsert_messages_and_rebuild_threads("acc_1", &[html_only, seen_inbox])
        .unwrap();

    // Control chars (\0) are stripped safely; unseen_only + mailbox_id filter BEFORE LIMIT=1.
    let hits = db
        .search_fts("acc_1", "quasar\0-token", Some("mb_archive"), true, 1)
        .unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].id, "t_html");
}

#[test]
fn outbox_recovers_stuck_sending_rows_as_failed() {
    let db = MailDb::open_in_memory().unwrap();
    seed_account(&db, "acc_1");
    let entry = OutboxEntry {
        id: "o_stuck".into(),
        account_id: "acc_1".into(),
        draft_email_id: "d1".into(),
        identity_id: "id1".into(),
        subject: "Crash".into(),
        to_summary: "bob@example.com".into(),
        send_at_ms: 100,
        status: OutboxStatus::Queued,
        attempts: 0,
        last_error: None,
        created_at_ms: 50,
    };
    db.enqueue_outbox(&entry).unwrap();
    assert!(db.mark_outbox_sending("o_stuck").unwrap());

    let recovered = db.recover_stuck_sending_outbox().unwrap();
    assert_eq!(recovered.len(), 1);
    assert_eq!(recovered[0].status, OutboxStatus::Failed);
    assert!(recovered[0]
        .last_error
        .as_deref()
        .unwrap()
        .contains("interrupted while sending"));
}

/// RFC 5322/5256 threading needs the ORIGINAL's `Message-ID` in `In-Reply-To`, so
/// `mail.db` has to persist the three header fields a reply is built from. Two
/// halves, and the second is the one that bites real users:
///   * a message ingested with a Message-ID round-trips it back out of `get_thread`
///     and `get_messages_by_ids` (the two readers the composer's reply seed uses);
///   * a database written BEFORE these columns existed upgrades on `MailDb::open`
///     and answers with sane defaults rather than an SQL error on every read.
#[test]
fn message_id_and_threading_headers_round_trip_and_legacy_db_upgrades() {
    let dir = TempDir::new().unwrap();

    // --- 1. A legacy database, shaped the way HEAD~ shaped mail_messages. -----
    let legacy_path = dir.path().join("legacy-headers.db");
    {
        let conn = rusqlite::Connection::open(&legacy_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE mail_messages (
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
                smart_category TEXT NOT NULL,
                auth_results_json TEXT,
                list_unsubscribe TEXT,
                headers_json TEXT NOT NULL,
                PRIMARY KEY (account_id, id)
            );",
        )
        .unwrap();
    }

    let db = MailDb::open(&legacy_path).expect("migrates legacy mail_messages");
    seed_account(&db, "acc_1");

    // The upgrade defaults sanely: a row written by the OLD writer (which had no
    // such fields) reads back as "no Message-ID known", not as an error and not as
    // an empty string that would slip into an In-Reply-To header.
    let mut legacy_row = sample_msg("m_legacy", "t_headers", 5000, "Pre-migration", "old body");
    legacy_row.message_id = None;
    legacy_row.in_reply_to = vec![];
    legacy_row.references = vec![];
    db.upsert_messages_and_rebuild_threads("acc_1", &[legacy_row])
        .unwrap();
    let loaded = db
        .get_messages_by_ids("acc_1", &["m_legacy".to_string()])
        .unwrap();
    assert_eq!(loaded.len(), 1, "the pre-migration row still reads back");
    assert_eq!(loaded[0].message_id, None);
    assert_eq!(loaded[0].in_reply_to, Vec::<String>::new());
    assert_eq!(loaded[0].references, Vec::<String>::new());

    // --- 2. The round trip. ---------------------------------------------------
    let mut msg = sample_msg("m_hdr", "t_headers", 6000, "Threading", "new body");
    msg.message_id = Some("<abc123@fastmail.com>".into());
    msg.in_reply_to = vec!["<parent0@example.com>".into()];
    msg.references = vec!["<root@example.com>".into(), "<parent0@example.com>".into()];
    db.upsert_messages_and_rebuild_threads("acc_1", &[msg])
        .unwrap();

    let by_ids = db
        .get_messages_by_ids("acc_1", &["m_hdr".to_string()])
        .unwrap();
    assert_eq!(by_ids.len(), 1);
    assert_eq!(
        by_ids[0].message_id.as_deref(),
        Some("<abc123@fastmail.com>"),
        "get_messages_by_ids must hand back the stored Message-ID"
    );
    assert_eq!(
        by_ids[0].in_reply_to,
        vec!["<parent0@example.com>".to_string()]
    );
    assert_eq!(
        by_ids[0].references,
        vec![
            "<root@example.com>".to_string(),
            "<parent0@example.com>".to_string()
        ]
    );

    let thread = db
        .get_thread("acc_1", "t_headers")
        .unwrap()
        .expect("the thread is there");
    let reply_target = thread
        .messages
        .iter()
        .find(|m| m.id == "m_hdr")
        .expect("the message is in its thread");
    assert_eq!(
        reply_target.message_id.as_deref(),
        Some("<abc123@fastmail.com>"),
        "get_thread is the reader the composer seeds a reply from"
    );
    assert_eq!(
        reply_target.references,
        vec![
            "<root@example.com>".to_string(),
            "<parent0@example.com>".to_string()
        ]
    );

    // --- 3. The upsert must not freeze the values. ----------------------------
    // A re-sync that learns the headers LATER (the first fetch asked for fewer
    // properties) must be able to fill them in — an `ON CONFLICT DO UPDATE` set
    // that omits them would strand the NULL forever, and every reply to that
    // message would silently fall back to the JMAP id.
    let mut refilled = sample_msg("m_hdr", "t_headers", 6000, "Threading", "new body");
    refilled.message_id = Some("<abc123@fastmail.com>".into());
    refilled.in_reply_to = vec!["<parent0@example.com>".into()];
    refilled.references = vec!["<root@example.com>".into()];
    db.upsert_messages_and_rebuild_threads("acc_1", &[refilled, late_with_no_headers()])
        .unwrap();
    let after = db
        .get_messages_by_ids("acc_1", &["m_late".to_string()])
        .unwrap();
    assert_eq!(after[0].message_id, None, "still unknown, as written");
    let mut late_filled = after[0].clone();
    late_filled.message_id = Some("<late@fastmail.com>".into());
    db.upsert_messages_and_rebuild_threads("acc_1", &[late_filled])
        .unwrap();
    let after2 = db
        .get_messages_by_ids("acc_1", &["m_late".to_string()])
        .unwrap();
    assert_eq!(
        after2[0].message_id.as_deref(),
        Some("<late@fastmail.com>"),
        "ON CONFLICT DO UPDATE must carry the new Message-ID, not keep the stale NULL"
    );
    drop(db);
}

/// A row whose threading headers are all unknown, for the "later write wins" leg.
fn late_with_no_headers() -> MailMessage {
    let mut late = sample_msg("m_late", "t_headers", 7000, "Late headers", "body");
    late.message_id = None;
    late.in_reply_to = vec![];
    late.references = vec![];
    late
}

// ---------------------------------------------------------------------------
// THE NEW-MAIL WATERMARK.
//
// These cases exist because `upsertedMessages` cannot answer "did new mail
// arrive": a delta sync that re-writes 40 known messages reports 40, and
// `ON CONFLICT DO UPDATE` leaves `changes()` unable to separate the two. So the
// watermark counts `received_at` instead, and the behaviour that matters is what
// happens on the calls where the watermark is ABSENT — that is the fresh install
// and the upgraded `mail.db`, and getting it wrong means one alert per existing
// message the first time someone runs the new build.
// ---------------------------------------------------------------------------

/// Seed a sync_state row with an explicit watermark. `None` writes NULL, which is
/// the "never counted" sentinel and NOT the same as 0.
fn seed_watermark(db: &MailDb, account_id: &str, watermark: Option<i64>) {
    let conn = db.lock_conn();
    conn.execute(
        "INSERT INTO mail_sync_state (
            account_id, mailbox_state, thread_state, email_state, updated_at_ms,
            new_mail_watermark_ms
         ) VALUES (?1, 'mb', 'th', 'em', 1000, ?2)
         ON CONFLICT(account_id) DO UPDATE SET new_mail_watermark_ms = excluded.new_mail_watermark_ms",
        rusqlite::params![account_id, watermark],
    )
    .expect("seed watermark");
}

fn read_watermark(db: &MailDb, account_id: &str) -> Option<Option<i64>> {
    let conn = db.lock_conn();
    conn.query_row(
        "SELECT new_mail_watermark_ms FROM mail_sync_state WHERE account_id = ?1",
        rusqlite::params![account_id],
        |row| row.get::<_, Option<i64>>(0),
    )
    .ok()
}

#[test]
fn a_null_watermark_seeds_from_the_mailbox_and_reports_nothing() {
    // THE ALERT-STORM CASE. An existing `mail.db` upgraded by
    // `ensure_new_mail_watermark_column` has rows with a NULL watermark and a full
    // mailbox. If this call reported the mailbox's contents as new, the first sync
    // after upgrading would alert once per message — and `COALESCE(…, 0)` on the
    // read path is exactly how that would happen.
    let db = MailDb::open_in_memory().expect("in-memory db");
    seed_account(&db, "acc_1");
    seed_watermark(&db, "acc_1", None);
    db.upsert_messages_and_rebuild_threads(
        "acc_1",
        &[
            sample_msg("m1", "th1", 1_000, "old one", "body"),
            sample_msg("m2", "th2", 2_000, "older two", "body"),
            sample_msg("m3", "th3", 3_000, "newest", "body"),
        ],
    )
    .expect("seed messages");

    let reported = db
        .count_and_advance_new_mail_watermark("acc_1")
        .expect("watermark call");

    // ⚠ `None`, NOT `Some(3)`. The whole mailbox was already there.
    assert_eq!(
        reported, None,
        "the seeding call must report nothing, or every existing message alerts"
    );
    // And the watermark is now the newest `received_at`, so the NEXT call has a
    // baseline to compare against.
    assert_eq!(read_watermark(&db, "acc_1"), Some(Some(3_000)));
}

#[test]
fn a_set_watermark_counts_only_what_arrived_after_it() {
    let db = MailDb::open_in_memory().expect("in-memory db");
    seed_account(&db, "acc_1");
    seed_watermark(&db, "acc_1", Some(2_000));
    db.upsert_messages_and_rebuild_threads(
        "acc_1",
        &[
            sample_msg("m1", "th1", 1_000, "before", "body"),
            sample_msg("m2", "th2", 2_000, "AT the watermark", "body"),
            sample_msg("m3", "th3", 3_000, "after", "body"),
        ],
    )
    .expect("seed messages");

    let reported = db
        .count_and_advance_new_mail_watermark("acc_1")
        .expect("watermark call");

    // STRICTLY greater: a message dated exactly AT the watermark is not new, or a
    // re-sync of the boundary message would alert on every sync.
    assert_eq!(reported, Some(1));
    // The watermark advanced to the newest seen.
    assert_eq!(read_watermark(&db, "acc_1"), Some(Some(3_000)));
}

#[test]
fn re_syncing_known_mail_reports_zero_and_is_not_an_arrival() {
    // THE OTHER HALF OF THE REASON THE WATERMARK EXISTS. A background re-sync that
    // re-writes every message must be silent; this is what `upsertedMessages`
    // gets wrong.
    let db = MailDb::open_in_memory().expect("in-memory db");
    seed_account(&db, "acc_1");
    seed_watermark(&db, "acc_1", Some(1_000));
    db.upsert_messages_and_rebuild_threads(
        "acc_1",
        &[sample_msg("m1", "th1", 1_000, "known", "body")],
    )
    .expect("seed messages");

    // Upsert the SAME message again — an update, not an arrival.
    db.upsert_messages_and_rebuild_threads(
        "acc_1",
        &[sample_msg("m1", "th1", 1_000, "known, rewritten", "body")],
    )
    .expect("re-upsert");

    let reported = db
        .count_and_advance_new_mail_watermark("acc_1")
        .expect("watermark call");

    assert_eq!(
        reported,
        Some(0),
        "a re-sync of known mail must not read as new mail"
    );
}

#[test]
fn no_sync_state_row_at_all_reports_nothing_rather_than_alerting_on_an_empty_mailbox() {
    // A brand-new account: `set_sync_state` has not run, so there is no row to read
    // a watermark from. Returning `Some(0)` here would be indistinguishable from
    // "synced, nothing new" and would let a later real arrival be swallowed;
    // returning the mailbox count would alert on a mailbox nobody has seen.
    let db = MailDb::open_in_memory().expect("in-memory db");
    seed_account(&db, "acc_1");
    db.upsert_messages_and_rebuild_threads(
        "acc_1",
        &[sample_msg("m1", "th1", 1_000, "arrived", "body")],
    )
    .expect("seed messages");

    let reported = db
        .count_and_advance_new_mail_watermark("acc_1")
        .expect("watermark call on a missing row");

    assert_eq!(reported, None, "no row means nothing counted yet");
}

#[test]
fn two_arrivals_after_a_seed_are_counted_once_and_then_never_again() {
    // The sequence a user actually experiences: upgrade, sync (silent seed), mail
    // arrives, sync (one alert), sync again (silent).
    let db = MailDb::open_in_memory().expect("in-memory db");
    seed_account(&db, "acc_1");
    seed_watermark(&db, "acc_1", None);
    db.upsert_messages_and_rebuild_threads(
        "acc_1",
        &[sample_msg("m1", "th1", 1_000, "existing", "body")],
    )
    .expect("seed");

    assert_eq!(
        db.count_and_advance_new_mail_watermark("acc_1").unwrap(),
        None,
        "the seed is silent"
    );

    db.upsert_messages_and_rebuild_threads(
        "acc_1",
        &[
            sample_msg("m2", "th2", 5_000, "new a", "body"),
            sample_msg("m3", "th3", 6_000, "new b", "body"),
        ],
    )
    .expect("two arrivals");

    assert_eq!(
        db.count_and_advance_new_mail_watermark("acc_1").unwrap(),
        Some(2),
        "both arrivals are reported together"
    );

    assert_eq!(
        db.count_and_advance_new_mail_watermark("acc_1").unwrap(),
        Some(0),
        "and the next sync of the same two is silent — the watermark moved"
    );
}

#[test]
fn a_junk_arrival_does_not_count_as_new_mail_but_still_moves_the_watermark() {
    // THE ASYMMETRY CASE. Junk must not chime, but the watermark must still move
    // past it: if the predicate were also applied to the ADVANCE, a junk-only
    // arrival would leave the watermark behind and the next real arrival would be
    // counted against a stale window — double-counting the junk message. So this
    // asserts BOTH halves; (a) alone passes against the over-filtered
    // implementation, which is the failure the accounts.rs comment warns about.
    let db = MailDb::open_in_memory().expect("in-memory db");
    seed_account(&db, "acc_1");
    seed_watermark(&db, "acc_1", Some(2_000));

    // (a) A junk message newer than the watermark is not an arrival.
    let mut spam = sample_msg("m_spam", "th_spam", 3_000, "you have won", "body");
    spam.is_junk = true;
    db.upsert_messages_and_rebuild_threads("acc_1", &[spam])
        .expect("seed junk arrival");

    assert_eq!(
        db.count_and_advance_new_mail_watermark("acc_1")
            .expect("watermark call"),
        Some(0),
        "a junk arrival must not be counted as new mail"
    );

    // (b) …but the watermark STILL advanced past the junk message's received_at.
    // If the ADVANCE were filtered too, this would still be Some(2_000).
    assert_eq!(
        read_watermark(&db, "acc_1"),
        Some(Some(3_000)),
        "the watermark must advance past a junk arrival, or the next real arrival is double-counted"
    );
}

#[test]
fn the_migration_adds_the_column_to_a_database_made_before_it_existed() {
    // THE UPGRADE PATH. A `mail.db` written by the previous build has a
    // `mail_sync_state` with five columns; `CREATE TABLE IF NOT EXISTS` is a no-op
    // against it, so the column only ever arrives through the ALTER.
    let dir = TempDir::new().expect("temp dir");
    let path = dir.path().join("legacy.db");

    {
        let conn = rusqlite::Connection::open(&path).expect("open");
        conn.execute_batch(
            "CREATE TABLE mail_sync_state (
                account_id TEXT PRIMARY KEY,
                mailbox_state TEXT NOT NULL,
                thread_state TEXT NOT NULL,
                email_state TEXT NOT NULL,
                updated_at_ms INTEGER NOT NULL
             );",
        )
        .expect("legacy schema");
    }

    // Opening through MailDb runs the migration.
    let db = MailDb::open(&path).expect("open legacy db");
    // SCOPED: `lock_conn` hands out a guard over the connection the `MailDb` owns,
    // so reading `cols` and then re-opening `path` in the same scope moves out of a
    // borrowed value (E0505). The block ends the borrow first.
    let cols: Vec<String> = {
        let conn = db.lock_conn();
        let mut stmt = conn
            .prepare("PRAGMA table_info(mail_sync_state)")
            .expect("pragma");
        stmt.query_map([], |row| row.get::<_, String>(1))
            .expect("map")
            .collect::<Result<Vec<_>, _>>()
            .expect("collect")
    };
    assert!(
        cols.iter().any(|c| c == "new_mail_watermark_ms"),
        "the ALTER must add the column, found {cols:?}"
    );

    // And it is idempotent: a second open must not fail on the existing column.
    drop(db);
    let _again = MailDb::open(&path).expect("reopen after migration");
}

/// `is_junk` must survive BOTH readers, not one. `get_messages_by_ids` and
/// `get_thread` take different SELECT lists and `read_message_row` reads
/// columns BY POSITION, so a single-reader pass says nothing about the other.
#[test]
fn is_junk_round_trips_through_both_message_readers() {
    let db = MailDb::open_in_memory().unwrap();
    seed_account(&db, "acc_1");

    let mut junked = sample_msg(
        "m_junk",
        "t_junk",
        1_700_000_000_000,
        "Win a prize",
        "buy now",
    );
    junked.is_junk = true;
    let plain = sample_msg(
        "m_plain",
        "t_junk",
        1_700_000_001_000,
        "lunch?",
        "tomorrow?",
    );

    db.upsert_messages_and_rebuild_threads("acc_1", &[junked.clone(), plain])
        .unwrap();

    // Reader 1: the id-list SELECT (appended `is_junk` last, index 25).
    let by_ids = db
        .get_messages_by_ids("acc_1", &["m_junk".into(), "m_plain".into()])
        .unwrap();
    assert_eq!(by_ids.len(), 2);
    let junk_row = by_ids.iter().find(|m| m.id == "m_junk").unwrap();
    assert!(junk_row.is_junk, "is_junk must survive get_messages_by_ids");
    let plain_row = by_ids.iter().find(|m| m.id == "m_plain").unwrap();
    assert!(!plain_row.is_junk, "the plain row must read back false");

    // Reader 2: the thread SELECT (its own copy of the column list).
    let detail = db
        .get_thread("acc_1", "t_junk")
        .unwrap()
        .expect("thread t_junk");
    let junk_msg = detail.messages.iter().find(|m| m.id == "m_junk").unwrap();
    assert!(junk_msg.is_junk, "is_junk must survive get_thread");
    let plain_msg = detail.messages.iter().find(|m| m.id == "m_plain").unwrap();
    assert!(
        !plain_msg.is_junk,
        "the plain row must read back false here too"
    );

    // And an upsert of the SAME id with the flag flipped must overwrite it —
    // the `ON CONFLICT … DO UPDATE SET is_junk = excluded.is_junk` half.
    let mut unjunked = junked.clone();
    unjunked.is_junk = false;
    db.upsert_messages_and_rebuild_threads("acc_1", &[unjunked])
        .unwrap();
    let after = db.get_messages_by_ids("acc_1", &["m_junk".into()]).unwrap();
    assert!(!after[0].is_junk, "the upsert must overwrite is_junk");
}

/// The UPGRADE PATH for `mail_messages.is_junk`: a `mail.db` written by the
/// previous build has no such column, `CREATE TABLE IF NOT EXISTS` is a no-op
/// against the existing table, so the column only ever arrives through the
/// `ALTER` in `ensure_message_is_junk_column`.
#[test]
fn the_is_junk_migration_adds_the_column_to_a_database_made_before_it_existed() {
    let dir = TempDir::new().expect("temp dir");
    let path = dir.path().join("legacy-junk.db");

    {
        // The LEGACY shape: `mail_messages` as written before `is_junk` existed
        // (the pre-threading, pre-junk DDL — the same hand-written legacy table
        // the header-threading migration test uses, which `MailDb::open` must
        // then bring up to the CURRENT schema, threading columns included).
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(
            "CREATE TABLE mail_messages (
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
                smart_category TEXT NOT NULL,
                auth_results_json TEXT,
                list_unsubscribe TEXT,
                headers_json TEXT NOT NULL,
                PRIMARY KEY (account_id, id)
            );",
        )
        .unwrap();

        // WRITE A ROW THE OLD WRITER PRODUCED — columns exactly as the legacy
        // DDL lists them, no `is_junk` — so the ALTER below has existing data
        // to default. The hand-written legacy table OMITS the FOREIGN KEY
        // clause the real DDL carried, so no account row is needed for the
        // insert to land (and the raw `Connection` this test opens never
        // enables `PRAGMA foreign_keys` — SQLite's default is OFF — so even a
        // declared FK would not be enforced on this connection).
        conn.execute(
            "INSERT INTO mail_messages
                (id, account_id, thread_id, mailbox_ids_json,
                 from_json, to_json, cc_json, bcc_json, reply_to_json,
                 subject, received_at, sent_at, preview, text_body,
                 html_body_sanitized, has_remote_images, is_seen, is_flagged,
                 is_draft, smart_category, auth_results_json, list_unsubscribe,
                 headers_json)
             VALUES ('m_legacy', 'acc_1', 't_legacy', '[\"mb-inbox\"]',
                     '[]', '[]', '[]', '[]', '[]',
                     'Pre-migration', 4000, 4000, 'old body', 'old body',
                     '<p>old body</p>', 0, 0, 0, 0, 'people', NULL, NULL, '{}')",
            [],
        )
        .unwrap();
    }

    // Opening through MailDb runs the migrations.
    let db = MailDb::open(&path).expect("open legacy db");
    seed_account(&db, "acc_1");
    let cols: Vec<String> = {
        let conn = db.lock_conn();
        let mut stmt = conn
            .prepare("PRAGMA table_info(mail_messages)")
            .expect("pragma");
        stmt.query_map([], |row| row.get::<_, String>(1))
            .expect("map")
            .collect::<Result<Vec<_>, _>>()
            .expect("collect")
    };
    assert!(
        cols.iter().any(|c| c == "is_junk"),
        "the ALTER must add is_junk, found {cols:?}"
    );

    // THE DEFAULT'S WHOLE POINT: the row written ABOVE the migration reads back
    // through `get_messages_by_ids` — the positional reader — as `is_junk ==
    // false`. An ALTER producing `DEFAULT 1`, or a nullable column, reddens
    // here rather than at the column-existence check.
    let migrated = db
        .get_messages_by_ids("acc_1", &["m_legacy".into()])
        .unwrap();
    assert_eq!(
        migrated.len(),
        1,
        "the pre-migration row must survive the upgrade"
    );
    assert!(
        !migrated[0].is_junk,
        "a row written before `is_junk` existed must default to false, not true"
    );

    // And it is idempotent: a second open must not fail on the existing column.
    drop(db);
    let _again = MailDb::open(&path).expect("reopen after migration");
}
