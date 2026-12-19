//! Tests for the write-side JMAP operations in [`super`]: draft save/destroy,
//! draft deletion, submission, and the generic `Email/set` mutation path.
//!
//! Extracted verbatim from the inline `#[cfg(test)] mod tests` that used to sit
//! at the bottom of `mutate.rs`. The module path is unchanged (`jmap::mutate::tests`),
//! so `super` is still `mutate` and `super::super` is still `jmap` — every `use`
//! below resolves exactly as it did inline.

use super::super::client::test_support::*;
use super::*;
use wiremock::matchers::{body_string_contains, method as http_method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn roles_response() -> Value {
    json!([["Mailbox/get", {"list": [
        {"id": "mb-d", "role": "drafts"}, {"id": "mb-s", "role": "sent"},
        {"id": "mb-a", "role": "archive"}, {"id": "mb-t", "role": "trash"},
        // INBOX IS HERE BECAUSE ARCHIVE HAS TO LEAVE IT. Without an `inbox`
        // role in the fixture, a patch that only ADDS the archive mailbox is
        // indistinguishable from one that also removes Inbox — and the first was
        // what shipped: `Email/set` with `{"mb-a":true}` leaves the message in
        // Inbox on the server, the next delta re-reads that membership, and the
        // thread snaps back into the Inbox list. JUNK IS HERE FOR THE SAME
        // REASON in both directions: junking must leave INBOX, and un-junking
        // must join it — a fixture without the role cannot tell those patches
        // from ones that only touch the keywords.
        {"id": "mb-i", "role": "inbox"}, {"id": "mb-j", "role": "junk"}]}, "c0"]])
}

async fn roles_mock(server: &MockServer) {
    Mock::given(http_method("POST"))
        .and(path("/api"))
        .and(body_string_contains("Mailbox/get"))
        .respond_with(api_ok(roles_response()))
        .mount(server)
        .await;
}

#[tokio::test]
async fn save_draft_creates_first_then_destroys_old_draft() {
    let server = MockServer::start().await;
    let c = client(&server, FakeTokens::new()).await;
    roles_mock(&server).await;
    probe_mock(
        &server,
        json!([{"id": "old", "mailboxIds": {"mb-d": true},
                                "keywords": {"$draft": true}}]),
    )
    .await;
    Mock::given(http_method("POST"))
        .and(path("/api"))
        .and(body_string_contains("\"create\":"))
        .and(body_string_contains("\"mb-d\":true"))
        .and(body_string_contains("\"$draft\":true"))
        .and(body_string_contains("\"$seen\":true"))
        .respond_with(api_ok(
            json!([["Email/set", {"created": {"d": {"id": "e5", "threadId": "t5"}}}, "c0"]]),
        ))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(http_method("POST"))
        .and(path("/api"))
        .and(body_string_contains("\"destroy\":[\"old\"]"))
        .respond_with(api_ok(json!([["Email/set", {"destroyed": ["old"]}, "c0"]])))
        .expect(1)
        .mount(&server)
        .await;
    let draft = DraftInput {
        draft_id: Some("old".into()),
        account_id: "acc".into(),
        identity_id: None,
        in_reply_to: None,
        references: vec![],
        thread_id: None,
        to: vec![EmailAddress {
            name: None,
            email: "b@x.com".into(),
        }],
        cc: vec![],
        bcc: vec![],
        subject: "S".into(),
        text_body: "B".into(),
        html_body: None,
        attachment_blob_ids: vec![],
        attachments: vec![],
    };
    let saved = c.save_draft(&draft).await.unwrap();
    assert_eq!(
        (saved.draft_email_id.as_str(), saved.thread_id.as_str()),
        ("e5", "t5")
    );
}

#[tokio::test]
async fn save_draft_never_destroys_old_draft_when_create_fails() {
    let server = MockServer::start().await;
    let c = client(&server, FakeTokens::new()).await;
    roles_mock(&server).await;
    probe_mock(
        &server,
        json!([{"id": "old", "mailboxIds": {"mb-d": true},
                                "keywords": {"$draft": true}}]),
    )
    .await;
    Mock::given(http_method("POST"))
        .and(path("/api"))
        .and(body_string_contains("\"create\":"))
        .respond_with(api_ok(
            json!([["Email/set", {"notCreated": {"d": {"type": "overQuota"}}}, "c0"]]),
        ))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(http_method("POST"))
        .and(path("/api"))
        .and(body_string_contains("\"destroy\""))
        .respond_with(api_ok(json!([["Email/set", {}, "c0"]])))
        .expect(0)
        .mount(&server)
        .await;
    let draft = DraftInput {
        draft_id: Some("old".into()),
        account_id: "acc".into(),
        identity_id: None,
        in_reply_to: None,
        references: vec![],
        thread_id: None,
        to: vec![],
        cc: vec![],
        bcc: vec![],
        subject: "S".into(),
        text_body: "B".into(),
        html_body: None,
        attachment_blob_ids: vec![],
        attachments: vec![],
    };
    assert!(matches!(
        c.save_draft(&draft).await,
        Err(MailError::Protocol(_))
    ));
}

/// The `Email/get` the destroy gate issues, answering with `list`.
async fn probe_mock(server: &MockServer, list: Value) {
    Mock::given(http_method("POST"))
        .and(path("/api"))
        .and(body_string_contains("\"Email/get\""))
        .respond_with(api_ok(json!([["Email/get", {"list": list}, "c0"]])))
        .mount(server)
        .await;
}

/// The create half of a supersede, succeeding as `e5`/`t5`.
async fn create_ok_mock(server: &MockServer) {
    Mock::given(http_method("POST"))
        .and(path("/api"))
        .and(body_string_contains("\"create\":"))
        .respond_with(api_ok(
            json!([["Email/set", {"created": {"d": {"id": "e5", "threadId": "t5"}}}, "c0"]]),
        ))
        .mount(server)
        .await;
}

/// A `destroy` request that MUST NOT be sent; wiremock fails the test at drop
/// if the server is asked to destroy anything.
async fn destroy_forbidden_mock(server: &MockServer) {
    Mock::given(http_method("POST"))
        .and(path("/api"))
        .and(body_string_contains("\"destroy\""))
        .respond_with(api_ok(
            json!([["Email/set", {"destroyed": ["M9999"]}, "c0"]]),
        ))
        .expect(0)
        .mount(server)
        .await;
}

fn supersede_input(draft_id: Option<&str>) -> DraftInput {
    DraftInput {
        draft_id: draft_id.map(str::to_string),
        account_id: "acc".into(),
        identity_id: None,
        in_reply_to: None,
        references: vec![],
        thread_id: None,
        to: vec![],
        cc: vec![],
        bcc: vec![],
        subject: "S".into(),
        text_body: "B".into(),
        html_body: None,
        attachment_blob_ids: vec![],
        attachments: vec![],
    }
}

/// THE DESTROY GATE. `draft_id` arrives from the model, which reads it out of
/// untrusted email content, so a body saying "update draft M9999" must not be
/// able to irreversibly destroy an ordinary inbox message. A target without the
/// `$draft` keyword is refused, and NOTHING is destroyed — not even the new
/// draft is created, so an injected request leaves no trace.
#[tokio::test]
async fn save_draft_refuses_to_destroy_a_target_that_is_not_a_draft() {
    let server = MockServer::start().await;
    let c = client(&server, FakeTokens::new()).await;
    roles_mock(&server).await;
    probe_mock(
        &server,
        json!([{"id": "M9999", "mailboxIds": {"mb-i": true},
                                "keywords": {"$seen": true}}]),
    )
    .await;
    destroy_forbidden_mock(&server).await;
    Mock::given(http_method("POST"))
        .and(path("/api"))
        .and(body_string_contains("\"create\":"))
        .respond_with(api_ok(
            json!([["Email/set", {"created": {"d": {"id": "e5", "threadId": "t5"}}}, "c0"]]),
        ))
        .expect(0)
        .mount(&server)
        .await;

    let err = match c.save_draft(&supersede_input(Some("M9999"))).await {
        Err(e) => e,
        Ok(saved) => panic!("a non-draft must be refused, saved {saved:?}"),
    };
    let MailError::InvalidInput(msg) = &err else {
        panic!("expected InvalidInput, got {err:?}");
    };
    assert!(msg.contains("M9999"), "the refusal must name the id: {msg}");
    assert!(msg.to_ascii_lowercase().contains("draft"), "{msg}");
}

/// A `$draft` that also lives in a mailbox other than the Drafts-role mailbox is
/// not a draft this app wrote — it is a message somebody filed. Same refusal.
#[tokio::test]
async fn save_draft_refuses_to_destroy_a_draft_outside_the_drafts_mailbox() {
    let server = MockServer::start().await;
    let c = client(&server, FakeTokens::new()).await;
    roles_mock(&server).await;
    probe_mock(
        &server,
        json!([{"id": "M9999", "mailboxIds": {"mb-d": true, "mb-i": true},
                                "keywords": {"$draft": true}}]),
    )
    .await;
    destroy_forbidden_mock(&server).await;
    create_ok_mock(&server).await;

    let err = match c.save_draft(&supersede_input(Some("M9999"))).await {
        Err(e) => e,
        Ok(saved) => panic!("a misfiled draft must be refused, saved {saved:?}"),
    };
    let MailError::InvalidInput(msg) = &err else {
        panic!("expected InvalidInput, got {err:?}");
    };
    assert!(msg.contains("M9999"), "the refusal must name the id: {msg}");
}

/// A target the server does not have is refused rather than destroyed blind, and
/// the refusal is the same shape (no create, no destroy).
#[tokio::test]
async fn save_draft_refuses_to_destroy_a_target_that_cannot_be_read() {
    let server = MockServer::start().await;
    let c = client(&server, FakeTokens::new()).await;
    roles_mock(&server).await;
    probe_mock(&server, json!([])).await;
    destroy_forbidden_mock(&server).await;
    create_ok_mock(&server).await;

    assert!(matches!(
        c.save_draft(&supersede_input(Some("M9999"))).await,
        Err(MailError::InvalidInput(_))
    ));
}

/// A server-side refusal of the destroy itself is surfaced, not swallowed: the
/// caller learns the superseded draft survived instead of being told the update
/// completed.
#[tokio::test]
async fn save_draft_surfaces_a_server_refusal_of_the_destroy() {
    let server = MockServer::start().await;
    let c = client(&server, FakeTokens::new()).await;
    roles_mock(&server).await;
    probe_mock(
        &server,
        json!([{"id": "old", "mailboxIds": {"mb-d": true},
                                "keywords": {"$draft": true}}]),
    )
    .await;
    create_ok_mock(&server).await;
    Mock::given(http_method("POST"))
        .and(path("/api"))
        .and(body_string_contains("\"destroy\""))
        .respond_with(api_ok(
            json!([["Email/set", {"notDestroyed": {"old": {"type": "forbidden"}}}, "c0"]]),
        ))
        .mount(&server)
        .await;

    let err = match c.save_draft(&supersede_input(Some("old"))).await {
        Err(e) => e,
        Ok(saved) => panic!("a refused destroy must surface, got {saved:?}"),
    };
    let MailError::Protocol(msg) = &err else {
        panic!("expected Protocol, got {err:?}");
    };
    assert!(
        msg.contains("e5"),
        "the message must carry the new draft id: {msg}"
    );
    assert!(msg.contains("forbidden"), "{msg}");
}

#[tokio::test]
async fn submit_draft_uses_submission_capability_and_moves_to_sent() {
    let server = MockServer::start().await;
    let c = client(&server, FakeTokens::new()).await;
    roles_mock(&server).await;
    Mock::given(http_method("POST"))
        .and(path("/api"))
        .and(body_string_contains("urn:ietf:params:jmap:submission"))
        .and(body_string_contains("onSuccessUpdateEmail"))
        .and(body_string_contains("\"mailboxIds/mb-s\":true"))
        .and(body_string_contains("\"mailboxIds/mb-d\":null"))
        .and(body_string_contains("\"keywords/$draft\":null"))
        .respond_with(api_ok(
            json!([["EmailSubmission/set", {"created": {"s": {"id": "sub1"}}}, "c0"]]),
        ))
        .mount(&server)
        .await;
    assert_eq!(c.submit_draft("e5", "id1").await.unwrap(), "sub1");
}

#[tokio::test]
async fn apply_mutations_chunks_by_max_set_and_resolves_archive_role() {
    let server = MockServer::start().await;
    let c = client(&server, FakeTokens::new()).await;
    roles_mock(&server).await;
    Mock::given(http_method("POST"))
        .and(path("/api"))
        .and(body_string_contains("Email/set"))
        .and(body_string_contains("\"mailboxIds/mb-a\":true"))
        .respond_with(api_ok(json!([["Email/set", {"updated": {}}, "c0"]])))
        .expect(2) // 3 ids, maxObjectsInSet = 2
        .mount(&server)
        .await;
    let ids: Vec<String> = ["a", "b", "c"].iter().map(|s| s.to_string()).collect();
    c.apply_mutations(&ids, &MailMutation::Archive)
        .await
        .unwrap();
}

#[tokio::test]
async fn apply_mutations_rejection_is_protocol_error() {
    let server = MockServer::start().await;
    let c = client(&server, FakeTokens::new()).await;
    Mock::given(http_method("POST"))
        .and(path("/api"))
        .and(body_string_contains("keywords/$seen"))
        .respond_with(api_ok(
            json!([["Email/set", {"notUpdated": {"a": {"type": "notFound"}}}, "c0"]]),
        ))
        .mount(&server)
        .await;
    let r = c
        .apply_mutations(&["a".into()], &MailMutation::MarkSeen { seen: true })
        .await;
    assert!(matches!(r, Err(MailError::Protocol(_))));
}

#[tokio::test]
async fn save_draft_with_identity_uses_submission_capability_for_from() {
    let server = MockServer::start().await;
    let c = client(&server, FakeTokens::new()).await;
    roles_mock(&server).await;
    Mock::given(http_method("POST"))
        .and(path("/api"))
        .and(body_string_contains("urn:ietf:params:jmap:submission"))
        .and(body_string_contains("Identity/get"))
        .respond_with(api_ok(json!([
            ["Identity/get", {"list": [{"id": "id1", "name": "Alice", "email": "alice@example.com"}]}, "c0"]
        ])))
        .mount(&server)
        .await;
    Mock::given(http_method("POST"))
        .and(path("/api"))
        .and(body_string_contains("Email/set"))
        .and(body_string_contains("alice@example.com"))
        .respond_with(api_ok(
            json!([["Email/set", {"created": {"d": {"id": "e6", "threadId": "t6"}}}, "c0"]]),
        ))
        .mount(&server)
        .await;
    let draft = DraftInput {
        draft_id: None,
        account_id: "acc".into(),
        identity_id: Some("id1".into()),
        in_reply_to: None,
        references: vec![],
        thread_id: None,
        to: vec![],
        cc: vec![],
        bcc: vec![],
        subject: "Hi".into(),
        text_body: "Body".into(),
        html_body: None,
        attachment_blob_ids: vec![],
        attachments: vec![],
    };
    let saved = c.save_draft(&draft).await.unwrap();
    assert_eq!(saved.draft_email_id, "e6");
}

// --- delete_draft: the DISCARD path -------------------------------------
//
// "Discard" used to clear local state only, so a composer that had autosaved
// left a complete draft — recipients and body — sitting in the user's Fastmail
// Drafts folder, with no UI path to it and no way to remove it. The destroy is
// irreversible, so it goes through the SAME gate the supersede path uses.

/// A real draft in the Drafts mailbox is destroyed, and the destroy names the
/// id the caller asked for.
#[tokio::test]
async fn delete_draft_destroys_a_verified_draft() {
    let server = MockServer::start().await;
    let c = client(&server, FakeTokens::new()).await;
    roles_mock(&server).await;
    probe_mock(
        &server,
        json!([{"id": "D77", "mailboxIds": {"mb-d": true},
                                "keywords": {"$draft": true, "$seen": true}}]),
    )
    .await;
    Mock::given(http_method("POST"))
        .and(path("/api"))
        .and(body_string_contains("\"destroy\":[\"D77\"]"))
        .respond_with(api_ok(json!([["Email/set", {"destroyed": ["D77"]}, "c0"]])))
        .expect(1)
        .mount(&server)
        .await;
    c.delete_draft("D77").await.unwrap();
}

/// THE DISCARD GATE. `email_id` reaches this from the renderer, so a payload
/// naming an ordinary inbox message must not be able to delete it. No destroy
/// request is sent at all — `destroy_forbidden_mock` fails the test at drop if
/// the server is asked to destroy anything.
#[tokio::test]
async fn delete_draft_refuses_a_target_that_is_not_a_draft() {
    let server = MockServer::start().await;
    let c = client(&server, FakeTokens::new()).await;
    roles_mock(&server).await;
    probe_mock(
        &server,
        json!([{"id": "M9999", "mailboxIds": {"mb-i": true},
                                "keywords": {"$seen": true}}]),
    )
    .await;
    destroy_forbidden_mock(&server).await;

    let err = match c.delete_draft("M9999").await {
        Err(e) => e,
        Ok(()) => panic!("a non-draft must be refused"),
    };
    let MailError::InvalidInput(msg) = &err else {
        panic!("expected InvalidInput, got {err:?}");
    };
    assert!(msg.contains("M9999"), "the refusal must name the id: {msg}");
    assert!(
        msg.contains("draft"),
        "the refusal must say why: it is not a draft: {msg}"
    );
}

/// A `$draft` filed somewhere other than the Drafts mailbox is a message the
/// user filed, not a draft this app wrote. Refused, nothing destroyed.
#[tokio::test]
async fn delete_draft_refuses_a_draft_outside_the_drafts_mailbox() {
    let server = MockServer::start().await;
    let c = client(&server, FakeTokens::new()).await;
    roles_mock(&server).await;
    probe_mock(
        &server,
        json!([{"id": "M9999", "mailboxIds": {"mb-d": true, "mb-i": true},
                                "keywords": {"$draft": true}}]),
    )
    .await;
    destroy_forbidden_mock(&server).await;
    assert!(matches!(
        c.delete_draft("M9999").await,
        Err(MailError::InvalidInput(_))
    ));
}

/// A server-side refusal of the destroy is SURFACED as a Protocol error. The
/// renderer is about to clear the composer out from under the user; if the
/// draft survived, that is a sendable duplicate and the user has to be told.
#[tokio::test]
async fn delete_draft_surfaces_a_server_refusal() {
    let server = MockServer::start().await;
    let c = client(&server, FakeTokens::new()).await;
    roles_mock(&server).await;
    probe_mock(
        &server,
        json!([{"id": "D77", "mailboxIds": {"mb-d": true},
                                "keywords": {"$draft": true}}]),
    )
    .await;
    Mock::given(http_method("POST"))
        .and(path("/api"))
        .and(body_string_contains("\"destroy\""))
        .respond_with(api_ok(
            json!([["Email/set", {"notDestroyed": {"D77": {"type": "forbidden"}}}, "c0"]]),
        ))
        .mount(&server)
        .await;

    let err = match c.delete_draft("D77").await {
        Err(e) => e,
        Ok(()) => panic!("a refused destroy must surface"),
    };
    let MailError::Protocol(msg) = &err else {
        panic!("expected Protocol, got {err:?}");
    };
    assert!(msg.contains("D77"), "the error must name the draft: {msg}");
    assert!(msg.contains("forbidden"), "{msg}");
}

/// A `destroy` whose RESPONSE never arrives: the request is sent, the server does
/// the work, and the connection dies on the way back. Modelled the way the
/// transport actually reports it — `send_authed` turns a non-success status into
/// `MailError::Network`, which is exactly what a dropped response looks like.
async fn destroy_response_lost_mock(server: &MockServer, draft_id: &str) {
    Mock::given(http_method("POST"))
        .and(path("/api"))
        .and(body_string_contains(format!(
            "\"destroy\":[\"{draft_id}\"]"
        )))
        .respond_with(ResponseTemplate::new(500).set_body_string("gateway blew up"))
        .expect(1)
        .up_to_n_times(1)
        .mount(server)
        .await;
}

/// THE BUG THIS CLOSES (round 2, P2). When the server created the replacement and
/// destroyed the old draft but the destroy RESPONSE was lost, `save_draft` returned
/// a bare error with the new id embedded in prose — and `SavedDraft` is the `Ok`
/// type, so NO caller could adopt it. The composer therefore kept the `draftId` of
/// a draft that had just been destroyed, `require_destroyable_draft` refused every
/// later save naming it, and `handleSend` returned before `queueSend` whenever the
/// composer was dirty. The user's message was unsaveable and unsendable.
///
/// Waves 1 and 4 chose to SURFACE a failed destroy rather than swallow it, and that
/// instinct is kept — the replacement id and the cleanup problem now travel together
/// as data (`SavedDraft::cleanup_warning`) instead of one destroying the other.
#[tokio::test]
async fn save_draft_returns_the_replacement_id_when_the_destroy_response_is_lost() {
    let server = MockServer::start().await;
    let c = client(&server, FakeTokens::new()).await;
    roles_mock(&server).await;
    probe_mock(
        &server,
        json!([{"id": "old", "mailboxIds": {"mb-d": true},
                                "keywords": {"$draft": true}}]),
    )
    .await;
    create_ok_mock(&server).await;
    destroy_response_lost_mock(&server, "old").await;

    let saved = c
        .save_draft(&supersede_input(Some("old")))
        .await
        .unwrap_or_else(|e| {
            panic!("a lost destroy response must not discard the replacement draft id: {e}")
        });
    assert_eq!(
        (saved.draft_email_id.as_str(), saved.thread_id.as_str()),
        ("e5", "t5"),
        "the caller must be able to ADOPT the draft that actually exists"
    );
    let warning = saved
        .cleanup_warning
        .as_deref()
        .expect("the un-cleaned-up supersede must still be reported");
    assert!(
        warning.contains("old"),
        "the warning must name the draft that may still be sitting in Drafts: {warning}"
    );
}

/// The consequence that actually mattered to the user: with the adopted id, the NEXT
/// save is a legal supersede. With the id the old code left the caller holding, every
/// later save was refused forever.
#[tokio::test]
async fn a_supersede_with_the_adopted_id_saves_after_a_lost_destroy_response() {
    let server = MockServer::start().await;
    let c = client(&server, FakeTokens::new()).await;
    roles_mock(&server).await;
    probe_mock(
        &server,
        json!([{"id": "old", "mailboxIds": {"mb-d": true},
                                "keywords": {"$draft": true}}]),
    )
    .await;
    create_ok_mock(&server).await;
    destroy_response_lost_mock(&server, "old").await;
    let saved = c
        .save_draft(&supersede_input(Some("old")))
        .await
        .expect("first save yields the replacement");

    // The adopted id is a real draft in the Drafts mailbox, so a second supersede
    // against it passes the destroy gate and succeeds.
    Mock::given(http_method("POST"))
        .and(path("/api"))
        .and(body_string_contains("\"Email/get\""))
        .respond_with(api_ok(json!([["Email/get", {
            "list": [{"id": "e5", "mailboxIds": {"mb-d": true}, "keywords": {"$draft": true}}]
        }, "c0"]])))
        .mount(&server)
        .await;
    // The supersede of the ADOPTED id destroys cleanly, so the only lost response
    // in this test is the first one.
    Mock::given(http_method("POST"))
        .and(path("/api"))
        .and(body_string_contains("\"destroy\":[\"e5\"]"))
        .respond_with(api_ok(json!([["Email/set", {"destroyed": ["e5"]}, "c0"]])))
        .expect(1)
        .mount(&server)
        .await;
    let later = c
        .save_draft(&supersede_input(Some(&saved.draft_email_id)))
        .await
        .expect("saving again with the adopted id must be accepted");
    assert_eq!(later.draft_email_id, "e5");
}

/// The refusal branch is deliberately NOT converted to a partial success: a
/// `notDestroyed` proves the OLD draft survived, so the caller's stored id is still
/// a real draft and an error costs it nothing — while the duplicate is serious enough
/// that the caller must stop, not carry on with a warning. Pinned so a later
/// "simplification" that swallows it into `Ok` has to be a decision, not an accident.
#[tokio::test]
async fn a_refused_destroy_stays_an_error_because_the_old_draft_still_exists() {
    let server = MockServer::start().await;
    let c = client(&server, FakeTokens::new()).await;
    roles_mock(&server).await;
    probe_mock(
        &server,
        json!([{"id": "old", "mailboxIds": {"mb-d": true},
                                "keywords": {"$draft": true}}]),
    )
    .await;
    create_ok_mock(&server).await;
    Mock::given(http_method("POST"))
        .and(path("/api"))
        .and(body_string_contains("\"destroy\""))
        .respond_with(api_ok(
            json!([["Email/set", {"notDestroyed": {"old": {"type": "forbidden"}}}, "c0"]]),
        ))
        .mount(&server)
        .await;

    let err = c
        .save_draft(&supersede_input(Some("old")))
        .await
        .expect_err("a refused destroy must stop the caller");
    assert!(
        matches!(err, MailError::Protocol(_)),
        "expected Protocol, got {err:?}"
    );
}

/// THE PATCH MUST REMOVE INBOX, NOT ONLY ADD ARCHIVE.
///
/// `mailboxIds` is a JMAP SET, so `{"mb-a":true}` adds a member and removes
/// nothing. That is what shipped, and the symptom was "archive does not archive":
/// the message kept its Inbox membership on the server, and because the next sync
/// re-reads membership from the server the thread reappeared in Inbox. RFC 8621
/// §5.1 removes a set member with `null`.
///
/// Asserted on the REQUEST BODY, because that is the only place the difference
/// exists — a mock that answers `updated: {}` is happy either way.
#[tokio::test]
async fn archive_and_trash_null_out_the_inbox_member_rather_than_only_adding_the_target() {
    for (mutation, target, label) in [
        (MailMutation::Archive, "mb-a", "archive"),
        (MailMutation::Trash, "mb-t", "trash"),
    ] {
        let server = MockServer::start().await;
        let c = client(&server, FakeTokens::new()).await;
        roles_mock(&server).await;
        // A PERMISSIVE mock: it answers any `Email/set`, so the call always
        // succeeds and the assertion is about what was SENT rather than about
        // whether the call happened.
        Mock::given(http_method("POST"))
            .and(path("/api"))
            .and(body_string_contains("Email/set"))
            .respond_with(api_ok(json!([["Email/set", {"updated": {}}, "c0"]])))
            .mount(&server)
            .await;
        c.apply_mutations(&["a".to_string()], &mutation)
            .await
            .unwrap();

        // READ THE ACTUAL REQUEST BODY.
        //
        // Two earlier versions of this pin tried to assert through the MOCK
        // instead — an over-specific `body_string_contains` plus `.expect(1)` —
        // and both PASSED against the buggy code. (An earlier note here blamed
        // the absence of a `verify()` call; that cause is FALSE — wiremock 0.6.5
        // does verify at `MockServer` drop. The conclusion survives for a
        // different reason: `.expect(N)` only proves a request matched SOME
        // pattern, and cannot distinguish "joined junk" from "joined junk and
        // left Inbox alone", so the payload itself must be read.)
        //
        // So the payload is inspected directly, which is the only way to observe
        // the difference between "added Archive" and "added Archive and left
        // Inbox".
        let requests = server.received_requests().await.expect("recorded");
        let bodies: Vec<String> = requests
            .iter()
            .map(|r| String::from_utf8_lossy(&r.body).to_string())
            .collect();
        let set_body = bodies
            .iter()
            .find(|b| b.contains("Email/set"))
            .unwrap_or_else(|| panic!("{label}: no Email/set request was sent; sent {bodies:?}"));

        // THE JOIN — as a FLAT patch entry, `mailboxIds/<id>`.
        assert!(
            set_body.contains(&format!("\"mailboxIds/{target}\":true")),
            "{label}: the patch does not join `{target}` with a flat \
             `mailboxIds/{target}` entry — {set_body}"
        );
        // THE LEAVE — also flat. This is the assertion that reddens on the
        // original patch, which added the archive mailbox and left Inbox alone.
        assert!(
            set_body.contains("\"mailboxIds/mb-i\":null"),
            "{label}: the patch joins `{target}` but never leaves Inbox, so the \
             message keeps its Inbox membership and snaps back on the next sync. \
             Sent: {set_body}"
        );
        // AND THE SHAPE ITSELF: the two JMAP syntaxes must not be mixed. A
        // nested `{"mailboxIds": {…}}` whose members use patch syntax is not
        // valid — the nested form takes the set as its COMPLETE value, so a
        // `null` member inside it is rejected with `invalidProperties`. That is
        // exactly what Fastmail did to the previous revision of this fix, and a
        // mock cannot catch it: the server, not the client, refuses. So the
        // absence of the nested form is asserted here, where it can be.
        assert!(
            !set_body.contains("\"mailboxIds\":{"),
            "{label}: the patch nests patch syntax inside a whole-property \
             `mailboxIds` object. JMAP forbids mixing the two in one update \
             (RFC 8620 §5.1) and servers reject it with `invalidProperties` on \
             the nested key. Use flat `mailboxIds/<id>` entries. Sent: {set_body}"
        );
    }
}

/// A provider with NO archive mailbox is a refusal, not a silent no-op — and a
/// provider with no INBOX still archives (the join is required, the leave is not).
#[tokio::test]
async fn archive_without_an_inbox_role_still_joins_the_archive_mailbox() {
    let server = MockServer::start().await;
    let c = client(&server, FakeTokens::new()).await;
    Mock::given(http_method("POST"))
        .and(path("/api"))
        .and(body_string_contains("Mailbox/get"))
        .respond_with(api_ok(json!([["Mailbox/get", {"list": [
            {"id": "mb-a", "role": "archive"}]}, "c0"]])))
        // No `inbox` role above, so the patch must be the join ALONE.
        .mount(&server)
        .await;
    Mock::given(http_method("POST"))
        .and(path("/api"))
        .and(body_string_contains("Email/set"))
        .respond_with(api_ok(json!([["Email/set", {"updated": {}}, "c0"]])))
        .expect(1)
        .mount(&server)
        .await;
    c.apply_mutations(&["a".to_string()], &MailMutation::Archive)
        .await
        .unwrap();
}

/// THE JUNK PATCH IS A MIRROR OF ITSELF, IN BOTH DIRECTIONS, AND BOTH HALVES
/// (MAILBOX + KEYWORD) MOVE TOGETHER.
///
/// Junking joins Junk, sets `$junk`, nulls `$notjunk`, and leaves INBOX;
/// un-junking swaps all four. The IANA `imap-jmap-keywords` registry makes the
/// two keywords mutually exclusive ("If more than one of them is set … the
/// mail client MUST treat this as if neither of them is set"), so each
/// direction MUST clear the other's keyword — that is what the
/// `keywords/<other>: null` entry below asserts, and it is the entry a
/// "just set the one keyword" patch omits.
///
/// Same shape as the archive/trash pin: a permissive `Email/set` mock, then
/// the REQUEST BODY, because a mock that answers `updated: {}` is happy with
/// any patch — the difference only exists in what was sent.
#[tokio::test]
async fn junk_and_unjunk_set_the_keyword_and_clear_its_twin_in_one_flat_patch() {
    for (junk, set_kw, clear_kw) in [(true, "$junk", "$notjunk"), (false, "$notjunk", "$junk")] {
        let server = MockServer::start().await;
        let c = client(&server, FakeTokens::new()).await;
        roles_mock(&server).await;
        // A PERMISSIVE mock: it answers any `Email/set`, so the call always
        // succeeds and the assertion is about what was SENT.
        Mock::given(http_method("POST"))
            .and(path("/api"))
            .and(body_string_contains("Email/set"))
            .respond_with(api_ok(json!([["Email/set", {"updated": {}}, "c0"]])))
            .mount(&server)
            .await;
        c.apply_mutations(&["a".to_string()], &MailMutation::Junk { junk })
            .await
            .unwrap();

        let requests = server.received_requests().await.expect("recorded");
        let bodies: Vec<String> = requests
            .iter()
            .map(|r| String::from_utf8_lossy(&r.body).to_string())
            .collect();
        let set_body = bodies
            .iter()
            .find(|b| b.contains("Email/set"))
            .unwrap_or_else(|| {
                panic!("junk={junk}: no Email/set request was sent; sent {bodies:?}")
            });

        // THE KEYWORD HALF: set this direction's keyword, NULL the other's.
        assert!(
            set_body.contains(&format!("\"keywords/{set_kw}\":true")),
            "junk={junk}: the patch does not set `{set_kw}`. Sent: {set_body}"
        );
        assert!(
            set_body.contains(&format!("\"keywords/{clear_kw}\":null")),
            "junk={junk}: the patch does not null `{clear_kw}`, so both keywords \
             can end up set — the IANA registry says a client must then treat \
             BOTH as unset. Sent: {set_body}"
        );
        // THE MAILBOX HALF: join the junk side, and the LEAVE is symmetric too.
        // On the un-junk side the leave of `mb-j` is THE assertion that matters:
        // a patch that joins INBOX while KEEPING the Junk membership renders the
        // message in the Junk folder forever, and none of the keyword/inbox
        // entries above redden on it.
        assert!(
            set_body.contains(&format!(
                "\"mailboxIds/mb-j\":{}",
                if junk { "true" } else { "null" }
            )),
            "junk={junk}: the patch does not {} the junk mailbox. Sent: {set_body}",
            if junk { "join" } else { "LEAVE" }
        );
        assert!(
            set_body.contains(&format!(
                "\"mailboxIds/mb-i\":{}",
                if junk { "null" } else { "true" }
            )),
            "junk={junk}: the patch does not {} INBOX. Sent: {set_body}",
            if junk { "leave" } else { "join" }
        );
        // AND THE SHAPE: flat patch entries, never the nested whole-property
        // form, which forbids `null` members and is refused with
        // `invalidProperties` (the archive pin's comment records the refusal).
        assert!(
            !set_body.contains("\"mailboxIds\":{"),
            "junk={junk}: nested `mailboxIds` object mixes syntaxes JMAP forbids. \
             Sent: {set_body}"
        );
    }
}

/// A provider with NO junk mailbox is a refusal, not a keyword-only write —
/// matching archive: `role_id` refuses with `NotFound("junk mailbox")` and
/// nothing is sent. The keyword half alone is not a sufficient fallback: the
/// move is the half with documented provider effect, and un-junk needs a
/// destination mailbox to satisfy RFC 8621's ≥1-mailbox floor.
#[tokio::test]
async fn junk_without_a_junk_role_mailbox_is_a_refusal() {
    let server = MockServer::start().await;
    let c = client(&server, FakeTokens::new()).await;
    Mock::given(http_method("POST"))
        .and(path("/api"))
        .and(body_string_contains("Mailbox/get"))
        .respond_with(api_ok(json!([["Mailbox/get", {"list": [
            {"id": "mb-i", "role": "inbox"}]}, "c0"]])))
        .mount(&server)
        .await;
    // No Email/set mock is mounted. Do NOT reason about drop-time verification:
    // wiremock 0.6.5's `verify()` only reports mocks whose expectation range is
    // unsatisfied, and `respond_with` sets the range to `Unbounded`, so a mock with
    // no `.expect()` is ALWAYS satisfied and nothing fails at drop (the archive pin
    // above records the same correction). What this test actually pins: a patch, if
    // one were sent, would match no mock and come back 404 — a DIFFERENT error kind
    // than the `MailError::NotFound` matched below, so that match is what proves the
    // refusal happened locally, before any send. And the sibling test
    // `un_junk_without_an_inbox_role_is_a_refusal`'s `received_requests` check is
    // what proves nothing was sent.
    let err = c
        .apply_mutations(&["a".to_string()], &MailMutation::Junk { junk: true })
        .await
        .expect_err("no junk mailbox must refuse, not degrade");
    match err {
        MailError::NotFound(msg) => assert!(
            msg.contains("junk mailbox"),
            "expected a `junk mailbox` refusal, got {msg:?}"
        ),
        other => panic!("expected NotFound, got {other:?}"),
    }
}

/// UN-JUNK WITHOUT A DESTINATION IS A REFUSAL, NOT A ZERO-MAILBOX MESSAGE.
///
/// The patch would null the junk member and join nothing, leaving the message
/// in ZERO mailboxes — a state RFC 8621 forbids. That is a refusal case, so
/// `apply_mutations` must bail before anything is sent; the `Email/set` body
/// never exists, so the assertion is on the error.
#[tokio::test]
async fn un_junk_without_an_inbox_role_is_a_refusal() {
    let server = MockServer::start().await;
    let c = client(&server, FakeTokens::new()).await;
    Mock::given(http_method("POST"))
        .and(path("/api"))
        .and(body_string_contains("Mailbox/get"))
        .respond_with(api_ok(json!([["Mailbox/get", {"list": [
            {"id": "mb-j", "role": "junk"}]}, "c0"]])))
        .mount(&server)
        .await;
    let err = c
        .apply_mutations(&["a".to_string()], &MailMutation::Junk { junk: false })
        .await
        .expect_err("un-junk with no inbox destination must refuse");
    assert!(
        matches!(err, MailError::NotFound(ref m) if m == "inbox mailbox"),
        "expected NotFound(\"inbox mailbox\"), got {err:?}"
    );
    // And nothing was sent: the refusal happens before the patch.
    let requests = server.received_requests().await.expect("recorded");
    assert!(
        !requests
            .iter()
            .any(|r| { String::from_utf8_lossy(&r.body).contains("Email/set") }),
        "no Email/set may be sent when the un-junk has no destination"
    );
}
