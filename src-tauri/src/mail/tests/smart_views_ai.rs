use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use futures_util::stream::{self, BoxStream};
use serde_json::Value;
use tempfile::TempDir;

use crate::agent::harness::provider::{
    FinishReason, MessageContent, ModelRequest, Provider, ProviderError, ProviderEvent,
};
use crate::agent::harness::{Model, ModelCatalog};
use crate::agent::{EventSink, SessionManager};
use crate::mail::auth::FileSecretStore;
use crate::mail::db::MailDb;
use crate::mail::smart_views_ai::{
    classify_unknown_sender_once, generate_smart_view_from_prompt, select_learn_once_candidates,
    suggest_classification_rules,
};
use crate::mail::types::{
    EmailAddress, MailAccount, MailMessage, MailSettings, Mailbox, SmartCategory,
};
use crate::mail::MailService;

struct NoopSink;
impl EventSink for NoopSink {
    fn emit(&self, _event: &str, _payload: Value) {}
}

struct CannedProvider {
    next_reply: Arc<Mutex<String>>,
    seen: Arc<Mutex<Vec<ModelRequest>>>,
}

#[async_trait::async_trait]
impl Provider for CannedProvider {
    async fn complete(
        &self,
        req: &ModelRequest,
    ) -> Result<BoxStream<'static, ProviderEvent>, ProviderError> {
        self.seen.lock().unwrap().push(req.clone());
        let reply = self.next_reply.lock().unwrap().clone();
        Ok(Box::pin(stream::iter(vec![
            ProviderEvent::TextDelta(reply),
            ProviderEvent::Done(FinishReason::Stop),
        ])))
    }
}

struct TestHarness {
    _dir: TempDir,
    sm: Arc<SessionManager>,
    mail: Arc<MailService>,
    reply: Arc<Mutex<String>>,
    seen: Arc<Mutex<Vec<ModelRequest>>>,
}

fn setup_harness() -> TestHarness {
    let dir = TempDir::new().unwrap();
    let db = Arc::new(MailDb::open(&dir.path().join("mail.db")).unwrap());
    let store = Arc::new(FileSecretStore::new(dir.path().join("auth.json")));
    let (blobs, ws) = (
        dir.path().join("mail-blobs"),
        dir.path().join("mail-workspace"),
    );
    std::fs::create_dir_all(&blobs).unwrap();
    std::fs::create_dir_all(&ws).unwrap();
    let mail = Arc::new(MailService::with_components(
        db,
        store,
        blobs,
        ws,
        Arc::new(NoopSink),
        reqwest::Client::new(),
    ));
    let account: MailAccount = serde_json::from_str(
        r#"{"id":"acc_1","provider":"fastmailJmap","authKind":"apiToken","email":"alice@fastmail.com","displayName":"Alice","jmapAccountId":"u1","status":"idle","lastError":null,"lastSyncedAt":null,"credentialBackend":"file"}"#,
    )
    .unwrap();
    mail.db().upsert_account(&account).unwrap();
    mail.db()
        .upsert_mailboxes(
            "acc_1",
            &[Mailbox {
                id: "mb_inbox".into(),
                account_id: "acc_1".into(),
                name: "Inbox".into(),
                parent_id: None,
                role: Some("inbox".into()),
                sort_order: 0,
                total_emails: 0,
                unread_emails: 0,
                total_threads: 0,
                unread_threads: 0,
            }],
        )
        .unwrap();

    let mk = |id: &str| Model {
        id: id.into(),
        provider: "fake".into(),
        base_url: "http://fake".into(),
        api_key: "sk-test".into(),
        context_window: 128_000,
        cost_per_mtok_in: 0.0,
        cost_per_mtok_out: 0.0,
        supports_tools: true,
        supports_thinking: false,
        thinking_levels: vec![],
        api: Some("openai-completions".into()),
    };
    let (reply, seen) = (
        Arc::new(Mutex::new(String::new())),
        Arc::new(Mutex::new(Vec::new())),
    );
    let (reply_c, seen_c) = (reply.clone(), seen.clone());
    let mut sm = SessionManager::new(dir.path().to_path_buf());
    sm.set_catalog(ModelCatalog {
        models: vec![mk("primary"), mk("mail-fast")],
        default_model: Some("fake/primary".into()),
        compaction: crate::agent::harness::catalog::CompactionConfig::default(),
    });
    sm.set_provider_factory(move |_m: &Model| {
        Box::new(CannedProvider {
            next_reply: reply_c.clone(),
            seen: seen_c.clone(),
        })
    });
    let sm = Arc::new(sm);
    mail.attach_session_manager(Arc::downgrade(&sm));
    TestHarness {
        _dir: dir,
        sm,
        mail,
        reply,
        seen,
    }
}

fn sample_msg(id: &str, thread_id: &str, from_email: &str, subject: &str) -> MailMessage {
    MailMessage {
        id: id.into(),
        account_id: "acc_1".into(),
        thread_id: thread_id.into(),
        mailbox_ids: vec!["mb_inbox".into()],
        from: vec![EmailAddress {
            name: Some("Sender".into()),
            email: from_email.into(),
        }],
        to: vec![EmailAddress {
            name: None,
            email: "alice@fastmail.com".into(),
        }],
        cc: vec![],
        bcc: vec![],
        reply_to: vec![],
        subject: subject.into(),
        received_at: 1_700_000_000_000,
        sent_at: None,
        preview: "Short preview text only".into(),
        text_body: Some("SECRET_FULL_BODY_MUST_NOT_LEAK".into()),
        html_body_sanitized: None,
        has_remote_images: false,
        is_seen: false,
        is_flagged: false,
        is_draft: false,
        is_junk: false,
        smart_category: SmartCategory::People,
        auth_results: None,
        list_unsubscribe: None,
        message_id: None,
        in_reply_to: vec![],
        references: vec![],
        attachments: vec![],
    }
}

fn last_user_text(seen: &Arc<Mutex<Vec<ModelRequest>>>) -> String {
    let guard = seen.lock().unwrap();
    match &guard.last().unwrap().messages[1].content {
        MessageContent::Text(t) => t.clone(),
        _ => panic!("expected text content"),
    }
}

#[tokio::test]
async fn generate_smart_view_uses_nonce_framing_and_sanitizes_icon() {
    let h = setup_harness();
    h.mail
        .save_settings(&MailSettings {
            mail_ai_model: Some("fake/mail-fast".into()),
            ..MailSettings::default()
        })
        .unwrap();
    *h.reply.lock().unwrap() = r#"{"name":"GitHub Alerts","icon":"invalid-icon","query":"in:inbox domain:github.com","explanation":"Matches GitHub mail in Inbox."}"#.into();

    let generated = generate_smart_view_from_prompt(&h.sm, &h.mail, "Show GitHub notifications")
        .await
        .unwrap();
    assert_eq!(generated.name, "GitHub Alerts");
    assert_eq!(generated.icon, "sparkles");
    assert_eq!(generated.query, "in:inbox domain:github.com");
    let prompt = last_user_text(&h.seen);
    assert!(prompt.contains("<<<FULCRUM-"));
    assert!(prompt.contains("USER_DESCRIPTION>>>"));
}

#[tokio::test]
async fn suggest_classification_rules_grounds_counts_and_skips_shared_domains() {
    let h = setup_harness();
    let m1 = sample_msg("m1", "t1", "digest@substack.example", "Weekly issue #1");
    let m2 = sample_msg("m2", "t2", "digest@substack.example", "Weekly issue #2");
    let m3 = sample_msg("m3", "t3", "friend@gmail.com", "Dinner?");
    h.mail
        .db()
        .upsert_messages_and_rebuild_threads("acc_1", &[m1, m2, m3])
        .unwrap();

    *h.reply.lock().unwrap() = r#"{"suggestions":[
        {"matchType":"sender_domain","matchValue":"@substack.example","targetCategory":"newsletters","reason":"Recurring weekly digest"},
        {"matchType":"sender_domain","matchValue":"gmail.com","targetCategory":"notifications","reason":"Should be rejected as shared domain"},
        {"matchType":"sender_email","matchValue":"ghost@unknown.example","targetCategory":"notifications","reason":"Hallucinated sender"}
    ]}"#.into();

    let suggestions = suggest_classification_rules(&h.sm, &h.mail, "acc_1")
        .await
        .unwrap();
    assert_eq!(suggestions.len(), 1);
    assert_eq!(suggestions[0].match_type, "sender_domain");
    assert_eq!(suggestions[0].match_value, "substack.example");
    assert_eq!(suggestions[0].target_category, SmartCategory::Newsletters);
    assert_eq!(suggestions[0].message_count, 2);

    let prompt = last_user_text(&h.seen);
    assert!(!prompt.contains("SECRET_FULL_BODY_MUST_NOT_LEAK"));
}

#[tokio::test]
async fn learn_once_saves_rule_never_calls_llm_twice_and_never_sends_full_body() {
    let h = setup_harness();
    let m1 = sample_msg("m1", "t1", "updates@saas.example", "Your weekly report");
    h.mail
        .db()
        .upsert_messages_and_rebuild_threads("acc_1", std::slice::from_ref(&m1))
        .unwrap();

    *h.reply.lock().unwrap() = r#"{"category":"newsletters","scope":"domain","reason":"Weekly product digest","needsAction":false,"actionSummary":null}"#.into();

    let saved = classify_unknown_sender_once(&h.sm, &h.mail, "acc_1", &m1)
        .await
        .unwrap()
        .expect("rule should be persisted");
    assert_eq!(saved.source, "learned_once");
    assert_eq!(saved.match_type, "sender_domain");
    assert_eq!(saved.match_value, "saas.example");
    assert_eq!(saved.target_category, SmartCategory::Newsletters);
    assert_eq!(h.seen.lock().unwrap().len(), 1);
    let prompt = last_user_text(&h.seen);
    assert!(!prompt.contains("SECRET_FULL_BODY_MUST_NOT_LEAK"));
    assert!(prompt.contains("Short preview text only"));

    // Second message from the same sender must hit the saved Layer 1 rule
    // and NOT invoke the LLM again.
    let m2 = sample_msg("m2", "t2", "updates@saas.example", "Next weekly report");
    let second = classify_unknown_sender_once(&h.sm, &h.mail, "acc_1", &m2)
        .await
        .unwrap();
    assert!(second.is_none());
    assert_eq!(h.seen.lock().unwrap().len(), 1);
}

#[test]
fn select_learn_once_candidates_deduplicates_senders_and_caps_batch() {
    let inbox_ids = HashSet::from(["mb_inbox".to_string()]);
    let existing_ids = HashSet::from(["m_old".to_string()]);
    let own_emails = HashSet::from(["alice@fastmail.com".to_string()]);
    let msgs = vec![
        sample_msg("m_old", "t0", "old@example.com", "Old"),
        sample_msg("m_self", "t1", "alice@fastmail.com", "Self"),
        sample_msg("m1", "t2", "a@one.example", "First"),
        sample_msg("m2", "t3", "a@one.example", "Duplicate sender"),
        sample_msg("m3", "t4", "b@two.example", "Second"),
        sample_msg("m4", "t5", "c@three.example", "Third"),
    ];
    let picked =
        select_learn_once_candidates(&msgs, &existing_ids, &inbox_ids, &own_emails, &[], 2);
    let ids: Vec<&str> = picked.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(ids, vec!["m1", "m3"]);
}
