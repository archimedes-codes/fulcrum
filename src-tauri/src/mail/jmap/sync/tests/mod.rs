//! Tests for the read-side JMAP operations in [`super`]: mailbox and identity
//! listing, bootstrap and delta sync (including the paging caps and the
//! result-reference chain), thread fetch, and search snippets.
//!
//! Extracted verbatim from the inline `#[cfg(test)] mod tests` that used to sit
//! at the bottom of `sync.rs`. The module path is unchanged (`jmap::sync::tests`),
//! so `super` is still `sync` and `super::super` is still `jmap` — every `use`
//! below resolves exactly as it did inline.

use super::super::client::test_support::*;
use super::super::mock_server::{method_args, mount_paging, recorded_method_calls, MockJmap};
use super::*;
use wiremock::matchers::{body_string_contains, method as http_method, path};
use wiremock::{Mock, MockServer};

fn email(id: &str, thread: &str) -> Value {
    json!({"id": id, "threadId": thread, "mailboxIds": {"inbox": true},
           "keywords": {"$seen": true}, "from": [{"name": "A", "email": "a@x.com"}],
           "subject": "Hi", "receivedAt": "2024-01-02T03:04:05Z", "preview": "p",
           "bodyValues": {"1": {"value": "body"}}, "textBody": [{"partId": "1", "type": "text/plain"}],
           "header:List-Id:asText": "<l.x.com>"})
}

#[tokio::test]
async fn bootstrap_chains_result_references_and_respects_since_and_limit() {
    let server = MockServer::start().await;
    // Harness session advertises maxObjectsInGet = 2; the request below asks
    // for 500 threads, so `"limit":500` is the proof the capability no longer
    // caps the query total.
    let c = client(&server, FakeTokens::new()).await;
    // since_ms 1_700_000_000_000 = 2023-11-14T22:13:20Z
    Mock::given(http_method("POST"))
        .and(path("/api"))
        .and(body_string_contains("Mailbox/get"))
        .respond_with(api_ok(json!([
            ["Email/get", {"state": "e-s1", "list": []}, "c4"],
            ["Mailbox/get", {"state": "m1", "list": [{"id": "inbox", "name": "Inbox", "role": "inbox", "sortOrder": 1, "totalEmails": 3}]}, "c0"]
        ])))
        .mount(&server)
        .await;
    Mock::given(http_method("POST"))
        .and(path("/api"))
        .and(body_string_contains("\"inMailbox\":\"inbox\""))
        .and(body_string_contains("\"position\":0"))
        .and(body_string_contains("\"collapseThreads\":true"))
        .and(body_string_contains("\"limit\":500"))
        .respond_with(api_ok(json!([
            ["Email/query", {"queryState": "q-inbox", "ids": ["e1"]}, "c1"]
        ])))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(http_method("POST"))
        .and(path("/api"))
        .and(body_string_contains("\"inMailbox\":\"inbox\""))
        .and(body_string_contains("\"position\":1"))
        .respond_with(api_ok(json!([
            ["Email/query", {"queryState": "q-inbox", "ids": []}, "c1"]
        ])))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(http_method("POST"))
        .and(path("/api"))
        .and(body_string_contains("\"position\":0"))
        .and(body_string_contains("2023-11-14T22:13:20Z"))
        .and(body_string_contains("\"collapseThreads\":true"))
        .and(body_string_contains("\"limit\":500"))
        .respond_with(api_ok(json!([
            ["Email/query", {"queryState": "q1", "ids": ["e1"]}, "c1"]
        ])))
        .expect(1)
        .mount(&server)
        .await;
    // Second page is empty: the query is exhausted at one thread.
    Mock::given(http_method("POST"))
        .and(path("/api"))
        .and(body_string_contains("2023-11-14T22:13:20Z"))
        .and(body_string_contains("\"position\":1"))
        .respond_with(api_ok(json!([
            ["Email/query", {"queryState": "q1", "ids": []}, "c1"]
        ])))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(http_method("POST"))
        .and(path("/api"))
        .and(body_string_contains("Thread/get"))
        .and(body_string_contains("\"resultOf\":\"c2\""))
        .respond_with(api_ok(json!([
            ["Email/get", {"list": [{"id": "e1", "threadId": "t1"}]}, "c2"],
            ["Thread/get", {"state": "t-s1", "list": [{"id": "t1", "emailIds": ["e1", "e2"]}]}, "c3"]
        ])))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(http_method("POST"))
        .and(path("/api"))
        .and(body_string_contains("fetchAllBodyValues"))
        .respond_with(api_ok(json!([
            ["Email/get", {"state": "e-s1", "list": [email("e1", "t1"), email("e2", "t1")]}, "c0"]
        ])))
        .mount(&server)
        .await;
    let d = c.bootstrap_sync(1_700_000_000_000, 500).await.unwrap();
    assert_eq!(
        (d.mailbox_state.as_str(), d.thread_state.as_str()),
        ("m1", "t-s1")
    );
    assert_eq!(d.email_state, "e-s1");
    assert_eq!(d.upserted_mailboxes[0].account_id, "acc");
    assert_eq!(d.upserted_messages.len(), 2);
    assert_eq!(d.upserted_messages[0].list_id.as_deref(), Some("<l.x.com>"));
    assert_eq!(d.upserted_messages[0].text_body.as_deref(), Some("body"));
    assert!(d.upserted_messages[0].is_seen);
    assert_eq!(
        d.thread_email_map,
        vec![("t1".to_string(), vec!["e1".to_string(), "e2".to_string()])]
    );
}

fn empty_get(name: &str, id: &str) -> Value {
    json!([name, {"list": []}, id])
}

/// The paging shape: `maxObjectsInGet` (which caps one `/get` call) is 100
/// while the user asked for 500 threads. The two numbers are unrelated, and
/// conflating them is what silently truncated bootstrap to one page.
const QUERY_PAGE: usize = 100;
const BOOTSTRAP_TOTAL: usize = 500;

/// A server that clamps every `Email/query` `limit` to [`QUERY_PAGE`] ids, as
/// RFC 8620 §5.5 permits, and windows by the `position` argument.
#[tokio::test]
async fn bootstrap_requests_configured_total_and_pages_until_exhausted() {
    let server = MockServer::start().await;
    // maxObjectsInGet caps the ids in ONE /get call; it is not a ceiling on
    // how many threads the user asked to bootstrap.
    let c = mount_paging(
        &server,
        QUERY_PAGE,
        MockJmap::new(BOOTSTRAP_TOTAL, QUERY_PAGE),
    )
    .await;

    let d = c.bootstrap_sync(1_700_000_000_000, 500).await.unwrap();

    // The whole configured total arrives, not one clamped page of it.
    assert_eq!(d.thread_email_map.len(), BOOTSTRAP_TOTAL);
    assert_eq!(d.upserted_messages.len(), BOOTSTRAP_TOTAL);
    assert_eq!(
        (d.email_state.as_str(), d.thread_state.as_str()),
        ("e-s1", "t-s1")
    );

    let calls = recorded_method_calls(&server).await;
    let queries: Vec<(u64, u64)> = method_args(&calls, "Email/query")
        .iter()
        .map(|a| {
            (
                a["position"].as_u64().unwrap_or(u64::MAX),
                a["limit"].as_u64().unwrap_or(0),
            )
        })
        .collect();
    // The FIRST page already asks for the configured 500, not the capability's
    // 100, and every later page resumes where the previous one stopped.
    assert_eq!(queries[0], (0, 500));
    assert_eq!(queries.len(), BOOTSTRAP_TOTAL / QUERY_PAGE);
    assert!(
        queries
            .windows(2)
            .all(|w| w[1].0 == w[0].0 + QUERY_PAGE as u64),
        "every page must resume at the previous page's end: {queries:?}"
    );
    // Thread/get IS governed by maxObjectsInGet, so it runs once per chunk and
    // each chunk's literal id list stays inside the capability. (Thread/get
    // itself carries a `#ids` reference, so the chunk size is read from the
    // Email/get whose /list/*/threadId it consumes; the leading zero-id probe
    // that captures email_state is not a chunk.)
    let thread_gets = method_args(&calls, "Thread/get").len();
    // The chunked lookup is the Email/get that asks for threadId WITHOUT
    // fetching bodies; the state probe (empty ids) and the final full fetch
    // (fetchAllBodyValues) are both something else.
    let is_thread_id_chunk = |a: &Value| {
        !a["fetchAllBodyValues"].is_boolean()
            && a["properties"]
                .as_array()
                .is_some_and(|p| p.iter().any(|v| v == "threadId"))
    };
    let chunks: Vec<usize> = method_args(&calls, "Email/get")
        .iter()
        .filter(|a| is_thread_id_chunk(a))
        .map(|a| a["ids"].as_array().map_or(0, Vec::len))
        .collect();
    assert_eq!(chunks.iter().sum::<usize>(), BOOTSTRAP_TOTAL);
    assert!(
        chunks.iter().all(|n| *n <= QUERY_PAGE),
        "the threadId lookup must stay under maxObjectsInGet: {chunks:?}"
    );
    assert_eq!(
        thread_gets,
        chunks.len(),
        "one Thread/get per chunk, each within the capability"
    );
}

#[tokio::test]
async fn sync_changes_merges_delta() {
    let server = MockServer::start().await;
    let c = client(&server, FakeTokens::new()).await;
    Mock::given(http_method("POST"))
        .and(path("/api"))
        .and(body_string_contains("Email/changes"))
        .respond_with(api_ok(json!([
            ["Mailbox/changes", {"newState": "m2", "destroyed": ["old"], "hasMoreChanges": false}, "c0"],
            empty_get("Mailbox/get", "c1"), empty_get("Mailbox/get", "c2"),
            ["Thread/changes", {"newState": "t2", "hasMoreChanges": false}, "c3"],
            ["Thread/get", {"list": [{"id": "t9", "emailIds": ["e9"]}]}, "c4"],
            empty_get("Thread/get", "c5"),
            ["Email/changes", {"newState": "e2", "destroyed": ["gone"], "hasMoreChanges": false}, "c6"],
            ["Email/get", {"list": [email("e9", "t9")]}, "c7"],
            empty_get("Email/get", "c8")
        ])))
        .mount(&server)
        .await;
    let SyncChangesOutcome::Delta(d) = c.sync_changes("m1", "t1", "e1").await.unwrap() else {
        panic!("expected delta");
    };
    assert_eq!(
        (
            d.mailbox_state.as_str(),
            d.thread_state.as_str(),
            d.email_state.as_str()
        ),
        ("m2", "t2", "e2")
    );
    assert_eq!(d.destroyed_mailbox_ids, vec!["old"]);
    assert_eq!(d.destroyed_email_ids, vec!["gone"]);
    assert_eq!(d.upserted_messages[0].id, "e9");
    assert_eq!(d.thread_email_map[0].0, "t9");
}

#[tokio::test]
async fn sync_changes_cannot_calculate_changes_needs_full_resync() {
    let server = MockServer::start().await;
    let c = client(&server, FakeTokens::new()).await;
    Mock::given(http_method("POST"))
        .and(path("/api"))
        .respond_with(api_ok(json!([
            ["Mailbox/changes", {"newState": "m2", "hasMoreChanges": false}, "c0"],
            ["error", {"type": "cannotCalculateChanges"}, "c6"]
        ])))
        .mount(&server)
        .await;
    assert_eq!(
        c.sync_changes("m1", "t1", "e1").await.unwrap(),
        SyncChangesOutcome::NeedsFullResync
    );
}

#[tokio::test]
async fn search_pairs_ids_with_snippets_and_threads() {
    let server = MockServer::start().await;
    let c = client(&server, FakeTokens::new()).await;
    Mock::given(http_method("POST"))
        .and(path("/api"))
        .and(body_string_contains("\"inMailbox\":\"inbox\""))
        .and(body_string_contains("SearchSnippet/get"))
        .respond_with(api_ok(json!([
            ["Email/query", {"ids": ["e1"]}, "c0"],
            ["SearchSnippet/get", {"list": [{"emailId": "e1", "subject": "<mark>Hi</mark>", "preview": null}]}, "c1"],
            ["Email/get", {"list": [{"id": "e1", "threadId": "t1"}]}, "c2"]
        ])))
        .mount(&server)
        .await;
    let hits = c
        .search(
            "hi",
            Some("inbox"),
            crate::mail::types::MailSearchSort::Newest,
            10,
        )
        .await
        .unwrap();
    assert_eq!(hits[0].thread_id, "t1");
    assert_eq!(hits[0].subject_snippet.as_deref(), Some("<mark>Hi</mark>"));
    assert_eq!(hits[0].preview_snippet, None);
}

#[tokio::test]
async fn search_oldest_passes_ascending_sort_to_jmap_email_query() {
    let server = MockServer::start().await;
    let c = client(&server, FakeTokens::new()).await;
    Mock::given(http_method("POST"))
        .and(path("/api"))
        .and(body_string_contains("Email/query"))
        .and(body_string_contains("\"isAscending\":true"))
        .respond_with(api_ok(json!([
            ["Email/query", {"ids": ["e_old"]}, "c0"],
            ["SearchSnippet/get", {"list": []}, "c1"],
            ["Email/get", {"list": [{"id": "e_old", "threadId": "t_old"}]}, "c2"]
        ])))
        .expect(1)
        .mount(&server)
        .await;
    let hits = c
        .search("hi", None, crate::mail::types::MailSearchSort::Oldest, 5)
        .await
        .unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].thread_id, "t_old");
}

#[tokio::test]
async fn identities_uses_submission_capability_and_parses_fields() {
    let server = MockServer::start().await;
    let c = client(&server, FakeTokens::new()).await;
    Mock::given(http_method("POST"))
        .and(path("/api"))
        .and(body_string_contains("urn:ietf:params:jmap:submission"))
        .and(body_string_contains("Identity/get"))
        .respond_with(api_ok(json!([
            ["Identity/get", {"list": [{
                "id": "id1",
                "name": "Alice",
                "email": "alice@example.com",
                "replyTo": [{"name": "Reply", "email": "reply@example.com"}],
                "textSignature": "-- Alice",
                "htmlSignature": "<p>Alice</p>",
                "mayDelete": true
            }]}, "c0"]
        ])))
        .mount(&server)
        .await;
    let ids = c.identities().await.unwrap();
    assert_eq!(ids.len(), 1);
    assert_eq!(ids[0].id, "id1");
    assert_eq!(ids[0].account_id, "acc");
    assert_eq!(ids[0].name, "Alice");
    assert_eq!(ids[0].email, "alice@example.com");
    assert_eq!(ids[0].reply_to.len(), 1);
    assert!(ids[0].may_delete);
}

#[tokio::test]
async fn fetch_thread_chunks_emails_by_max_objects_in_get() {
    let server = MockServer::start().await;
    let c = client(&server, FakeTokens::new()).await;
    Mock::given(http_method("POST"))
        .and(path("/api"))
        .and(body_string_contains("Thread/get"))
        .respond_with(api_ok(json!([
            ["Thread/get", {"list": [{"id": "t1", "emailIds": ["e1", "e2", "e3"]}]}, "c0"]
        ])))
        .mount(&server)
        .await;
    Mock::given(http_method("POST"))
        .and(path("/api"))
        .and(body_string_contains("\"ids\":[\"e1\",\"e2\"]"))
        .respond_with(api_ok(json!([
            ["Email/get", {"list": [email("e1", "t1"), email("e2", "t1")]}, "c0"]
        ])))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(http_method("POST"))
        .and(path("/api"))
        .and(body_string_contains("\"ids\":[\"e3\"]"))
        .respond_with(api_ok(json!([
            ["Email/get", {"list": [email("e3", "t1")]}, "c0"]
        ])))
        .expect(1)
        .mount(&server)
        .await;
    let msgs = c.fetch_thread("t1").await.unwrap();
    assert_eq!(msgs.len(), 3);
    assert_eq!(msgs[2].id, "e3");
}

#[tokio::test]
async fn sync_changes_paginates_has_more_changes_and_search_clamps_limit() {
    let server = MockServer::start().await;
    let c = client(&server, FakeTokens::new()).await;
    // Page 1: hasMoreChanges = true
    Mock::given(http_method("POST"))
        .and(path("/api"))
        .and(body_string_contains("\"sinceState\":\"e1\""))
        .respond_with(api_ok(json!([
            ["Mailbox/changes", {"newState": "m2", "hasMoreChanges": false}, "c0"],
            empty_get("Mailbox/get", "c1"), empty_get("Mailbox/get", "c2"),
            ["Thread/changes", {"newState": "t2", "hasMoreChanges": false}, "c3"],
            empty_get("Thread/get", "c4"), empty_get("Thread/get", "c5"),
            ["Email/changes", {"newState": "e2", "hasMoreChanges": true}, "c6"],
            ["Email/get", {"list": [email("e10", "t10")]}, "c7"],
            empty_get("Email/get", "c8")
        ])))
        .expect(1)
        .mount(&server)
        .await;
    // Page 2: hasMoreChanges = false
    Mock::given(http_method("POST"))
        .and(path("/api"))
        .and(body_string_contains("\"sinceState\":\"e2\""))
        .respond_with(api_ok(json!([
            ["Mailbox/changes", {"newState": "m2", "hasMoreChanges": false}, "c0"],
            empty_get("Mailbox/get", "c1"), empty_get("Mailbox/get", "c2"),
            ["Thread/changes", {"newState": "t3", "hasMoreChanges": false}, "c3"],
            empty_get("Thread/get", "c4"), empty_get("Thread/get", "c5"),
            ["Email/changes", {"newState": "e3", "hasMoreChanges": false}, "c6"],
            ["Email/get", {"list": [email("e11", "t11")]}, "c7"],
            empty_get("Email/get", "c8")
        ])))
        .expect(1)
        .mount(&server)
        .await;
    let SyncChangesOutcome::Delta(d) = c.sync_changes("m1", "t1", "e1").await.unwrap() else {
        panic!("expected paginated delta");
    };
    assert_eq!(d.email_state, "e3");
    assert_eq!(d.upserted_messages.len(), 2);

    // Search clamps limit=999 to maxObjectsInGet=2.
    Mock::given(http_method("POST"))
        .and(path("/api"))
        .and(body_string_contains("\"limit\":2"))
        .and(body_string_contains("SearchSnippet/get"))
        .respond_with(api_ok(json!([
            ["Email/query", {"ids": []}, "c0"],
            ["SearchSnippet/get", {"list": []}, "c1"],
            ["Email/get", {"list": []}, "c2"]
        ])))
        .expect(1)
        .mount(&server)
        .await;
    assert!(c
        .search(
            "clamp",
            None,
            crate::mail::types::MailSearchSort::Newest,
            999
        )
        .await
        .unwrap()
        .is_empty());

    // > 5 pages of hasMoreChanges falls back to NeedsFullResync.
    let overflow_server = MockServer::start().await;
    let c2 = client(&overflow_server, FakeTokens::new()).await;
    for i in 1..=6 {
        Mock::given(http_method("POST"))
            .and(path("/api"))
            .and(body_string_contains(format!("\"sinceState\":\"e{i}\"")))
            .respond_with(api_ok(json!([
                ["Mailbox/changes", {"newState": "m1", "hasMoreChanges": false}, "c0"],
                empty_get("Mailbox/get", "c1"), empty_get("Mailbox/get", "c2"),
                ["Thread/changes", {"newState": "t1", "hasMoreChanges": false}, "c3"],
                empty_get("Thread/get", "c4"), empty_get("Thread/get", "c5"),
                ["Email/changes", {"newState": format!("e{}", i + 1), "hasMoreChanges": true}, "c6"],
                empty_get("Email/get", "c7"), empty_get("Email/get", "c8")
            ])))
            .mount(&overflow_server)
            .await;
    }
    assert_eq!(
        c2.sync_changes("m1", "t1", "e1").await.unwrap(),
        SyncChangesOutcome::NeedsFullResync
    );
}

/// THE BUG THIS CLOSES (round 2, P2). The paging loop advanced `position` by the
/// number of ids it had collected and never read `queryState`, so a message deleted
/// from ANOTHER client between pages shifted every later position by one and an
/// unchanged thread fell through the gap. `Email/changes` cannot restore it — from
/// that sync's point of view it did not change — so the hole only closes when the
/// thread's next message arrives (wave 2's membership backfill) or on a full resync.
///
/// The fixture deletes the oldest email after the FIRST query response, so page 2
/// walks a universe that has shifted left by one: `e1 e2` then, at position 2,
/// `e4` — skipping `e3`, which is still sitting in the mailbox.
#[tokio::test]
async fn bootstrap_re_queries_when_query_state_changes_mid_paging() {
    let server = MockServer::start().await;
    let c = mount_paging(&server, 2, MockJmap::new(4, 2).with_deletion_after_query(1)).await;

    let d = c.bootstrap_sync(1_700_000_000_000, 4).await.unwrap();

    let mut threads: Vec<&str> = d.thread_email_map.iter().map(|(t, _)| t.as_str()).collect();
    threads.sort_unstable();
    assert_eq!(
        threads,
        vec!["t2", "t3", "t4"],
        "a shifted result set must not silently drop an unchanged thread (t3), \
         and the thread the other client deleted (t1) must not be invented"
    );

    // And the detection is what did it: the walk restarts against the new state
    // rather than continuing to count positions in a set that no longer matches.
    let calls = recorded_method_calls(&server).await;
    let positions: Vec<u64> = method_args(&calls, "Email/query")
        .iter()
        .map(|a| a["position"].as_u64().unwrap_or(u64::MAX))
        .collect();
    assert!(
        positions.windows(2).any(|w| w[1] < w[0]),
        "a changed queryState must send the walk back to an earlier position: {positions:?}"
    );
}

/// The healthy path must not regress into a restart on every page: a server that
/// keeps one `queryState` across the walk is the normal case, and re-walking from
/// position 0 each time would turn a paged bootstrap into a quadratic one.
#[tokio::test]
async fn bootstrap_never_restarts_paging_when_query_state_is_stable() {
    let server = MockServer::start().await;
    let c = mount_paging(&server, 2, MockJmap::new(4, 2)).await;

    let d = c.bootstrap_sync(1_700_000_000_000, 4).await.unwrap();
    assert_eq!(d.thread_email_map.len(), 4);

    let calls = recorded_method_calls(&server).await;
    let positions: Vec<u64> = method_args(&calls, "Email/query")
        .iter()
        .map(|a| a["position"].as_u64().unwrap_or(u64::MAX))
        .collect();
    assert!(
        positions.windows(2).all(|w| w[1] > w[0]),
        "a stable queryState must page strictly forward: {positions:?}"
    );
}

#[tokio::test]
async fn bootstrap_fetches_all_inbox_threads_older_than_since_and_deduplicates_threads() {
    let server = MockServer::start().await;
    let c = client(&server, FakeTokens::new()).await;

    Mock::given(http_method("POST"))
        .and(path("/api"))
        .and(body_string_contains("Mailbox/get"))
        .respond_with(api_ok(json!([
            ["Email/get", {"state": "e-s1", "list": []}, "c4"],
            ["Mailbox/get", {"state": "m1", "list": [
                {"id": "inbox", "name": "Inbox", "role": "inbox", "sortOrder": 1, "totalEmails": 5, "totalThreads": 2},
                {"id": "archive", "name": "Archive", "role": "archive", "sortOrder": 2, "totalEmails": 5000, "totalThreads": 5000}
            ]}, "c0"]
        ])))
        .mount(&server)
        .await;

    // Inbox query returns an older Inbox thread (`e_old`) AND a thread whose
    // newest message overall is in Sent (`e_shared_inbox` vs `e_shared_sent`).
    Mock::given(http_method("POST"))
        .and(path("/api"))
        .and(body_string_contains("\"inMailbox\":\"inbox\""))
        .and(body_string_contains("\"position\":0"))
        .respond_with(api_ok(json!([
            ["Email/query", {"queryState": "q-in", "ids": ["e_old", "e_shared_inbox"]}, "c1"]
        ])))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(http_method("POST"))
        .and(path("/api"))
        .and(body_string_contains("\"inMailbox\":\"inbox\""))
        .and(body_string_contains("\"position\":2"))
        .respond_with(api_ok(json!([
            ["Email/query", {"queryState": "q-in", "ids": []}, "c1"]
        ])))
        .expect(1)
        .mount(&server)
        .await;

    // Recent window returns Archive traffic + the Sent reply of `t_shared`,
    // completely missing `e_old`.
    Mock::given(http_method("POST"))
        .and(path("/api"))
        .and(body_string_contains("2023-11-14T22:13:20Z"))
        .and(body_string_contains("\"position\":0"))
        .respond_with(api_ok(json!([
            ["Email/query", {"queryState": "q-rec", "ids": ["e_shared_sent", "e_archive"]}, "c1"]
        ])))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(http_method("POST"))
        .and(path("/api"))
        .and(body_string_contains("2023-11-14T22:13:20Z"))
        .and(body_string_contains("\"position\":2"))
        .respond_with(api_ok(json!([
            ["Email/query", {"queryState": "q-rec", "ids": []}, "c1"]
        ])))
        .expect(1)
        .mount(&server)
        .await;

    // Chunk 1: e_old, e_shared_inbox (maxObjectsInGet = 2)
    Mock::given(http_method("POST"))
        .and(path("/api"))
        .and(body_string_contains("Thread/get"))
        .and(body_string_contains("\"e_old\""))
        .respond_with(api_ok(json!([
            ["Email/get", {"list": [
                {"id": "e_old", "threadId": "t_old"},
                {"id": "e_shared_inbox", "threadId": "t_shared"}
            ]}, "c2"],
            ["Thread/get", {"state": "t-s1", "list": [
                {"id": "t_old", "emailIds": ["e_old"]},
                {"id": "t_shared", "emailIds": ["e_shared_inbox", "e_shared_sent"]}
            ]}, "c3"]
        ])))
        .expect(1)
        .mount(&server)
        .await;
    // Chunk 2: e_shared_sent (same t_shared!), e_archive
    Mock::given(http_method("POST"))
        .and(path("/api"))
        .and(body_string_contains("Thread/get"))
        .and(body_string_contains("\"e_archive\""))
        .respond_with(api_ok(json!([
            ["Email/get", {"list": [
                {"id": "e_shared_sent", "threadId": "t_shared"},
                {"id": "e_archive", "threadId": "t_archive"}
            ]}, "c2"],
            ["Thread/get", {"state": "t-s1", "list": [
                {"id": "t_shared", "emailIds": ["e_shared_inbox", "e_shared_sent"]},
                {"id": "t_archive", "emailIds": ["e_archive"]}
            ]}, "c3"]
        ])))
        .expect(1)
        .mount(&server)
        .await;

    // Full email fetch chunks (2 per call): ["e_old", "e_shared_inbox"] and ["e_shared_sent", "e_archive"]
    Mock::given(http_method("POST"))
        .and(path("/api"))
        .and(body_string_contains("fetchAllBodyValues"))
        .and(body_string_contains("\"e_old\""))
        .respond_with(api_ok(json!([
            ["Email/get", {"state": "e-s1", "list": [
                email("e_old", "t_old"),
                email("e_shared_inbox", "t_shared")
            ]}, "c0"]
        ])))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(http_method("POST"))
        .and(path("/api"))
        .and(body_string_contains("fetchAllBodyValues"))
        .and(body_string_contains("\"e_archive\""))
        .respond_with(api_ok(json!([
            ["Email/get", {"state": "e-s1", "list": [
                email("e_shared_sent", "t_shared"),
                email("e_archive", "t_archive")
            ]}, "c0"]
        ])))
        .expect(1)
        .mount(&server)
        .await;

    let d = c.bootstrap_sync(1_700_000_000_000, 10).await.unwrap();
    let thread_ids: Vec<&str> = d.thread_email_map.iter().map(|(t, _)| t.as_str()).collect();
    assert_eq!(thread_ids, vec!["t_old", "t_shared", "t_archive"]);
    let msg_ids: Vec<&str> = d.upserted_messages.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(
        msg_ids,
        vec!["e_old", "e_shared_inbox", "e_shared_sent", "e_archive"]
    );
    // Verify the Inbox query had no `after` cutoff.
    let calls = recorded_method_calls(&server).await;
    let inbox_query = method_args(&calls, "Email/query")
        .into_iter()
        .find(|a| a["filter"]["inMailbox"] == "inbox")
        .expect("inbox Email/query must be issued");
    assert!(
        inbox_query["filter"].get("after").is_none(),
        "inbox bootstrap query must not apply the sync_days `after` cutoff"
    );
}
