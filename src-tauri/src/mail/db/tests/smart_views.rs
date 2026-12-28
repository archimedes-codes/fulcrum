//! Unit tests for Smart Views, Learned Classification Rules, Thread Reminders,
//! self-reply rollup fix, and offline rule re-evaluation.

use super::*;
use crate::mail::classify::ClassificationSignals;
use crate::mail::error::MailError;
use crate::mail::smart_views::{ClassificationRuleInput, SmartViewInput};

const DAY_MS: i64 = 86_400_000;

fn seed_mailboxes(db: &MailDb, account_id: &str) {
    db.replace_mailboxes(
        account_id,
        &[
            Mailbox {
                id: "mb_inbox".into(),
                account_id: account_id.into(),
                name: "Inbox".into(),
                parent_id: None,
                role: Some("inbox".into()),
                sort_order: 0,
                total_emails: 0,
                unread_emails: 0,
                total_threads: 0,
                unread_threads: 0,
            },
            Mailbox {
                id: "mb_sent".into(),
                account_id: account_id.into(),
                name: "Sent".into(),
                parent_id: None,
                role: Some("sent".into()),
                sort_order: 1,
                total_emails: 0,
                unread_emails: 0,
                total_threads: 0,
                unread_threads: 0,
            },
            Mailbox {
                id: "mb_trash".into(),
                account_id: account_id.into(),
                name: "Trash".into(),
                parent_id: None,
                role: Some("trash".into()),
                sort_order: 2,
                total_emails: 0,
                unread_emails: 0,
                total_threads: 0,
                unread_threads: 0,
            },
        ],
    )
    .expect("seed mailboxes");
}

#[test]
fn builtin_smart_views_are_seeded_and_custom_views_crud_works() {
    let db = MailDb::open_in_memory().expect("db");
    seed_account(&db, "acc_1");

    let views = db.list_smart_views("acc_1").expect("list views");
    let ids: Vec<&str> = views.iter().map(|v| v.id.as_str()).collect();
    assert_eq!(
        ids,
        vec![
            "builtin:reminders",
            "builtin:notifications",
            "builtin:newsletters",
            "builtin:invitations",
        ]
    );
    assert!(views.iter().all(|v| v.is_builtin && !v.is_hidden));

    // Create custom view
    let custom = db
        .save_smart_view(&SmartViewInput {
            id: None,
            account_id: Some("acc_1".into()),
            name: "Direct Inbox".into(),
            icon: "inbox".into(),
            query: "in:inbox category:direct".into(),
            sort_order: None,
            is_hidden: None,
        })
        .expect("save custom view");
    assert!(!custom.is_builtin);
    assert_eq!(db.list_smart_views("acc_1").unwrap().len(), 5);

    // Delete custom view removes row
    assert!(db.delete_smart_view(&custom.id).unwrap());
    assert_eq!(db.list_smart_views("acc_1").unwrap().len(), 4);

    // Deleting a built-in hides it instead of dropping it
    assert!(db.delete_smart_view("builtin:invitations").unwrap());
    let remaining: Vec<String> = db
        .list_smart_views("acc_1")
        .unwrap()
        .into_iter()
        .map(|v| v.id)
        .collect();
    assert!(!remaining.contains(&"builtin:invitations".to_string()));
}

#[test]
fn self_reply_does_not_flip_thread_category_to_people() {
    let db = MailDb::open_in_memory().expect("db");
    seed_account(&db, "acc_1"); // email: acc_1@fastmail.com
    seed_mailboxes(&db, "acc_1");

    let mut notif = sample_msg("m1", "t_notif", 10_000, "Your receipt", "Receipt attached");
    notif.from = vec![EmailAddress {
        name: Some("Billing".into()),
        email: "billing@saas.example".into(),
    }];
    notif.smart_category = SmartCategory::Notifications;

    let mut self_reply = sample_msg(
        "m2",
        "t_notif",
        20_000,
        "Re: Your receipt",
        "Could you resend with VAT?",
    );
    self_reply.mailbox_ids = vec!["mb_sent".into()];
    self_reply.from = vec![EmailAddress {
        name: Some("Me".into()),
        email: "acc_1@fastmail.com".into(),
    }];
    self_reply.smart_category = SmartCategory::People;

    db.upsert_messages_and_rebuild_threads("acc_1", &[notif, self_reply])
        .expect("upsert");

    let detail = db.get_thread("acc_1", "t_notif").unwrap().unwrap();
    assert_eq!(
        detail.summary.smart_category,
        SmartCategory::Notifications,
        "replying to a notification thread must preserve Notifications category"
    );
}

#[test]
fn reminders_detect_needs_action_and_waiting_for_reply_skip_closers_and_support_dismiss() {
    let db = MailDb::open_in_memory().expect("db");
    seed_account(&db, "acc_1");
    seed_mailboxes(&db, "acc_1");

    let now = 100 * DAY_MS;

    // 1. Direct Inbox thread from Alice -> needs_action
    let mut incoming = sample_msg("m_in", "t_in", now - DAY_MS, "Question", "Can we meet?");
    incoming.smart_category = SmartCategory::People;
    incoming.is_seen = false;

    // 2. Sent thread 4 days ago asking a question -> waiting_for_reply
    let mut waiting = sample_msg(
        "m_wait",
        "t_wait",
        now - 4 * DAY_MS,
        "Proposal",
        "Did you get a chance to review the proposal?",
    );
    waiting.mailbox_ids = vec!["mb_sent".into()];
    waiting.from = vec![EmailAddress {
        name: Some("Me".into()),
        email: "acc_1@fastmail.com".into(),
    }];
    waiting.is_seen = true;

    // 3. Sent thread 5 days ago that is just "Thanks!" -> skipped by closer heuristic
    let mut closer = sample_msg(
        "m_close",
        "t_close",
        now - 5 * DAY_MS,
        "Re: Update",
        "Thanks!",
    );
    closer.mailbox_ids = vec!["mb_sent".into()];
    closer.from = vec![EmailAddress {
        name: Some("Me".into()),
        email: "acc_1@fastmail.com".into(),
    }];
    closer.is_seen = true;

    // 4. Sent thread only 1 day ago -> not yet aged into default 3d window
    let mut fresh_sent = sample_msg(
        "m_fresh",
        "t_fresh",
        now - DAY_MS,
        "Follow-up",
        "Let me know what you think.",
    );
    fresh_sent.mailbox_ids = vec!["mb_sent".into()];
    fresh_sent.from = vec![EmailAddress {
        name: Some("Me".into()),
        email: "acc_1@fastmail.com".into(),
    }];
    fresh_sent.is_seen = true;

    db.upsert_messages_and_rebuild_threads("acc_1", &[incoming, waiting, closer, fresh_sent])
        .expect("upsert");

    let items = db
        .list_smart_view_threads("acc_1", "builtin:reminders", 50, 0, now)
        .expect("reminders list");
    let ids: Vec<&str> = items.iter().map(|i| i.thread.id.as_str()).collect();
    assert_eq!(ids, vec!["t_in", "t_wait"]);

    assert_eq!(
        items[0].reminder.as_ref().map(|r| r.kind.as_str()),
        Some("needs_action")
    );
    assert_eq!(
        items[1].reminder.as_ref().map(|r| r.kind.as_str()),
        Some("waiting_for_reply")
    );
    assert_eq!(
        items[1].reminder.as_ref().and_then(|r| r.waiting_days),
        Some(4)
    );

    // Badge count on Reminders counts total active reminders (including read waiting thread)
    let views = db
        .list_smart_views_with_counts("acc_1", now, false)
        .unwrap();
    let rem_view = views
        .iter()
        .find(|v| v.view.id == "builtin:reminders")
        .unwrap();
    assert_eq!(rem_view.badge_count, 2);

    // Dismissing t_in removes it from Reminders
    assert!(db.dismiss_thread_reminder("acc_1", "t_in", now).unwrap());
    let after_dismiss = db
        .list_smart_view_threads("acc_1", "builtin:reminders", 50, 0, now)
        .unwrap();
    assert_eq!(after_dismiss.len(), 1);
    assert_eq!(after_dismiss[0].thread.id, "t_wait");

    // A NEW incoming message on t_in resets dismissal and brings it back
    let mut followup = sample_msg(
        "m_in_2",
        "t_in",
        now - 1000,
        "Question",
        "Ping — any thoughts?",
    );
    followup.smart_category = SmartCategory::People;
    db.upsert_messages_and_rebuild_threads("acc_1", &[followup])
        .unwrap();

    let after_new_msg = db
        .list_smart_view_threads("acc_1", "builtin:reminders", 50, 0, now)
        .unwrap();
    assert_eq!(after_new_msg.len(), 2);
}

#[test]
fn reclassify_thread_and_offline_rule_reapply_work_with_persisted_signals() {
    let db = MailDb::open_in_memory().expect("db");
    seed_account(&db, "acc_1");
    seed_mailboxes(&db, "acc_1");

    let mut m1 = sample_msg("m1", "t1", 10_000, "Weekly Digest", "News inside");
    m1.from = vec![EmailAddress {
        name: Some("Founder".into()),
        email: "founder@startup.example".into(),
    }];
    m1.smart_category = SmartCategory::People;
    let sig = ClassificationSignals {
        list_id: Some("<digest.startup.example>".into()),
        precedence: None,
        auto_submitted: None,
        has_calendar_part: false,
    };

    let mut m2 = sample_msg("m2", "t2", 20_000, "Another Digest", "More news");
    m2.from = vec![EmailAddress {
        name: Some("Founder".into()),
        email: "founder@startup.example".into(),
    }];
    m2.smart_category = SmartCategory::People;

    db.upsert_messages_with_signals_and_rebuild_threads(
        "acc_1",
        &[(m1, sig.clone()), (m2, ClassificationSignals::default())],
    )
    .expect("upsert with signals");

    // Manual override on t1
    let updated = db
        .reclassify_thread("acc_1", "t1", SmartCategory::Notifications)
        .expect("reclassify");
    assert_eq!(updated.smart_category, SmartCategory::Notifications);

    // Save a user rule for founder@startup.example -> Newsletters and reapply offline
    db.save_classification_rule(&ClassificationRuleInput {
        id: None,
        account_id: Some("acc_1".into()),
        match_type: "sender_email".into(),
        match_value: "founder@startup.example".into(),
        target_category: SmartCategory::Newsletters,
        source: Some("user".into()),
        reason: None,
        enabled: Some(true),
    })
    .expect("save rule");

    let changed = db.reapply_classification_rules("acc_1").expect("reapply");
    assert_eq!(changed, 2);

    // t2 adopts the rule immediately; t1 retains its explicit thread override
    let t2 = db.get_thread("acc_1", "t2").unwrap().unwrap();
    assert_eq!(t2.summary.smart_category, SmartCategory::Newsletters);
    let t1 = db.get_thread("acc_1", "t1").unwrap().unwrap();
    assert_eq!(t1.summary.smart_category, SmartCategory::Notifications);
}

#[test]
fn include_hidden_returns_hidden_builtin_views_and_rejects_query_match_type() {
    let db = MailDb::open_in_memory().expect("db");
    seed_account(&db, "acc_1");

    assert!(db.delete_smart_view("builtin:invitations").unwrap());
    let visible = db
        .list_smart_views_with_counts("acc_1", 100 * DAY_MS, false)
        .unwrap();
    assert!(!visible.iter().any(|v| v.view.id == "builtin:invitations"));

    let all = db
        .list_smart_views_with_counts("acc_1", 100 * DAY_MS, true)
        .unwrap();
    let inv = all
        .iter()
        .find(|v| v.view.id == "builtin:invitations")
        .expect("hidden built-in view should appear when include_hidden is true");
    assert!(inv.view.is_hidden);

    // Unsupported "query" match_type is rejected
    let err = db
        .save_classification_rule(&ClassificationRuleInput {
            id: None,
            account_id: Some("acc_1".into()),
            match_type: "query".into(),
            match_value: "in:inbox".into(),
            target_category: SmartCategory::Newsletters,
            source: Some("user".into()),
            reason: None,
            enabled: Some(true),
        })
        .expect_err("query match_type must be rejected");
    assert!(matches!(err, MailError::InvalidInput(_)));
}

#[test]
fn reminders_backfill_on_upgrade_and_reapply_and_exclude_snoozed_threads() {
    let db = MailDb::open_in_memory().expect("db");
    seed_account(&db, "acc_1");
    seed_mailboxes(&db, "acc_1");

    let now = 100 * DAY_MS;
    let mut incoming = sample_msg("m1", "t1", now - DAY_MS, "Action needed", "Please confirm");
    incoming.smart_category = SmartCategory::People;
    db.upsert_messages_and_rebuild_threads("acc_1", &[incoming])
        .unwrap();

    // Simulate a pre-upgrade DB where mail_threads exists but mail_thread_reminders is empty.
    {
        let conn = db.lock_conn();
        conn.execute(
            "DELETE FROM mail_thread_reminders WHERE account_id = 'acc_1'",
            [],
        )
        .unwrap();
    }
    db.backfilled_reminder_accounts
        .lock()
        .unwrap()
        .remove("acc_1");

    // First load automatically backfills reminders
    let items = db
        .list_smart_view_threads("acc_1", "builtin:reminders", 50, 0, now)
        .unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].thread.id, "t1");

    // Simulate missing reminders again and verify reapply_classification_rules rebuilds all threads
    // even when 0 message categories change.
    {
        let conn = db.lock_conn();
        conn.execute(
            "DELETE FROM mail_thread_reminders WHERE account_id = 'acc_1'",
            [],
        )
        .unwrap();
    }
    let changed = db.reapply_classification_rules("acc_1").unwrap();
    assert_eq!(changed, 0);
    let after_reapply = db
        .list_smart_view_threads("acc_1", "builtin:reminders", 50, 0, now)
        .unwrap();
    assert_eq!(after_reapply.len(), 1);

    // Snoozing the thread hides it from Reminders while snoozed
    db.upsert_snooze("acc_1", "t1", now + DAY_MS, now, false, now)
        .unwrap();
    let while_snoozed = db
        .list_smart_view_threads("acc_1", "builtin:reminders", 50, 0, now)
        .unwrap();
    assert!(
        while_snoozed.is_empty(),
        "snoozed thread must be excluded from needs:action reminders"
    );
}

#[test]
fn search_fts_filtered_honors_category_domain_to_and_needs_action() {
    let db = MailDb::open_in_memory().expect("db");
    seed_account(&db, "acc_1");
    seed_mailboxes(&db, "acc_1");

    let now = crate::mail::db::now_ms();
    let mut direct = sample_msg(
        "m_dir",
        "t_dir",
        now - DAY_MS,
        "Project check-in",
        "Can you review?",
    );
    direct.from = vec![EmailAddress {
        name: Some("Alice".into()),
        email: "alice@partner.io".into(),
    }];
    direct.to = vec![EmailAddress {
        name: Some("Bob".into()),
        email: "bob@company.example".into(),
    }];
    direct.smart_category = SmartCategory::People;

    let mut news = sample_msg(
        "m_news",
        "t_news",
        now - 2 * DAY_MS,
        "Weekly News",
        "Top stories",
    );
    news.from = vec![EmailAddress {
        name: Some("Digest".into()),
        email: "news@github.com".into(),
    }];
    news.smart_category = SmartCategory::Newsletters;

    db.upsert_messages_and_rebuild_threads("acc_1", &[direct, news])
        .unwrap();

    let newsletters = db
        .search_fts_filtered("acc_1", "category:newsletters", None, false, false, 20)
        .unwrap();
    assert_eq!(
        newsletters
            .iter()
            .map(|t| t.id.as_str())
            .collect::<Vec<_>>(),
        vec!["t_news"]
    );

    let needs_action = db
        .search_fts_filtered("acc_1", "needs:action", None, false, false, 20)
        .unwrap();
    assert_eq!(
        needs_action
            .iter()
            .map(|t| t.id.as_str())
            .collect::<Vec<_>>(),
        vec!["t_dir"]
    );

    let by_domain = db
        .search_fts_filtered("acc_1", "domain:github.com", None, false, false, 20)
        .unwrap();
    assert_eq!(
        by_domain.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(),
        vec!["t_news"]
    );

    let by_to = db
        .search_fts_filtered("acc_1", "to:bob@company.example", None, false, false, 20)
        .unwrap();
    assert_eq!(
        by_to.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(),
        vec!["t_dir"]
    );
}
