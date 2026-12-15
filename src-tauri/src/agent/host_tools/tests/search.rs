//! The `specstream_search` VERB cases — the behaviour half of ADR 0121's
//! desktop-owned Search provider (the mirror child of `exec/search.rs`).
//!
//! WHY ITS OWN FILE RATHER THAN MORE OF [`verbs`]. Two reasons, the first one a rule
//! and the second a measurement. (1) ADR 0113 gives a split production unit a mirror
//! test child, and this commit ADDS a production child — `exec/search.rs` — so the
//! verb cases that are that file's subject land beside its siblings rather than
//! appended to a file whose own header says it is the board-and-Session verb half.
//! (2) Appending them would take `verbs.rs` from 841 to 1,375 CODE lines, past the
//! test class's hard 1,000 gate (`scripts/check-file-size.sh`, ADR 0112), and the
//! ratchet's own refusal prints "split it by subject" before it prints "record it".
//! The split keeps both files inside the gate and grows no existing file at all.
//!
//! # THE ENVIRONMENT GUARD COMES FIRST, and it is not decoration
//!
//! Every case below that asserts anything about the STORED row takes `env_lock()` and
//! clears `SPECSTREAM_API_KEY` before it opens the `Db`, because the verb resolves
//! **env first, then the row** — the crate's own layering, the `Self { … }` build
//! inside `archimedes-codes-harness-web`'s `WebConfig::from_web_settings` (env-first for every
//! credential, unchanged 0.8.0 → the pinned 0.10.0) — so a developer's exported key
//! flips a "no key configured" assertion that is GREEN on CI. That is the failure class
//! ADR 0121 names in as many words, and the crate's defence against it (`clear_web_env`,
//! the test-only sibling of `from_web_settings` in the same crate module) is
//! `#[cfg(test)]` inside the crate and therefore unreachable
//! from `src-tauri`. The two guards in `storage/db/tests/search_providers.rs` and
//! `commands/settings.rs` are the in-tree copies; this is the third, and the verb's own
//! `exec/search.rs` module header states the resolution order this pins.
//!
//! `clear_search_env` clears TWO MORE vars than the key: `HTTPS_PROXY` and
//! `HTTP_PROXY`. The verb resolves those itself (it has no `config_dir` to load
//! `settings.web.proxy` from — see `exec/search.rs`), and a developer with a proxy
//! exported would have a loopback `wiremock` request routed OUT through it, reddening
//! the wire-shape cases on their machine and nowhere else. Same class, same cure.
//!
//! # WHY SOME CASES GO THROUGH [`run`] AND SOME THROUGH `exec::specstream_search_at`
//!
//! `run` is the door a model's call arrives at and it always targets the shipped
//! `const` endpoint, so it is the right door for every case whose subject is the
//! VERDICT (refused? with which sentence?). `specstream_search_at` is the same body
//! with the endpoint as an argument, and it exists for the cases whose subject is the
//! REQUEST BYTES — the clamp, the bearer header, the precedence — which nothing aimed
//! at a public vendor can observe. The `const` stays the only endpoint the shipped
//! binary can reach: `specstream_search` is a two-line wrapper that passes it, and the
//! door is compiled out of it entirely (`#[cfg(test)]`).

use std::sync::Arc;

use serde_json::json;

use super::verbs::text_of;
use crate::agent::host_tools::{exec, run};
use crate::storage::Db;

/// `SPECSTREAM_API_KEY` / proxy restore guard — a copy of the private `RestoreEnv`
/// in `commands/settings.rs` and `storage/db/tests/search_providers.rs` (both are
/// private to their own module, and the restore must happen even when an assertion
/// panics). Caller must hold `crate::test_support::env_lock()`.
struct SearchRestoreEnv(&'static str, Option<std::ffi::OsString>);
impl Drop for SearchRestoreEnv {
    fn drop(&mut self) {
        match self.1.take() {
            // SAFETY: the `ENV_LOCK` is still held at drop time (this guard is
            // declared after the `_lock` guard and outlives it in reverse); no
            // other thread mutates the env concurrently.
            Some(v) => unsafe { std::env::set_var(self.0, v) },
            None => unsafe { std::env::remove_var(self.0) },
        }
    }
}

/// Unset `key` for the rest of the test. Caller must hold `env_lock()`.
fn remove_search_env(key: &'static str) -> SearchRestoreEnv {
    let prev = std::env::var_os(key);
    // SAFETY: `ENV_LOCK` is held by the caller.
    unsafe { std::env::remove_var(key) };
    SearchRestoreEnv(key, prev)
}

/// Set `key` for the rest of the test. Caller must hold `env_lock()`.
fn set_search_env(key: &'static str, value: &str) -> SearchRestoreEnv {
    let prev = std::env::var_os(key);
    // SAFETY: `ENV_LOCK` is held by the caller.
    unsafe { std::env::set_var(key, value) };
    SearchRestoreEnv(key, prev)
}

/// Clear every environment variable `specstream_search` resolves. Held for the
/// whole test by the returned guards (the `clear_web_env` shape, three vars).
fn clear_search_env() -> Vec<SearchRestoreEnv> {
    vec![
        remove_search_env("SPECSTREAM_API_KEY"),
        remove_search_env("HTTPS_PROXY"),
        remove_search_env("HTTP_PROXY"),
    ]
}

/// A `Db` with one Space and no cards — the Search verb touches no board state, so
/// it needs no seeded card and no linked Session (unlike the `mark_done` cases).
async fn search_db(prefix: &str) -> (crate::test_support::ScratchDir, Arc<Db>) {
    let dir = crate::test_support::ScratchDir::in_env_temp(prefix, "db");
    let db = Arc::new(Db::open(&dir.join("db.sqlite")).expect("a temp db opens"));
    (dir, db)
}

/// A `wiremock` server answering `POST /v1/web-search` with `status` + `body`.
///
/// Loopback on purpose: `safe_fetch` EXPLICITLY allows `127.0.0.0/8` and `::1`
/// (ADR 0057 — local dev access is essential for a coding agent) and accepts the
/// `http` scheme, so the hardened fetcher reaches a mock the same way the crate's
/// own provider tests reach theirs (`brave.rs` / `keenable.rs` point a
/// `with_base_url` at `server.uri()`). This is NOT a test that skips the SSRF
/// guard; it is the guard, aimed at an address it is designed to admit.
async fn mock_specstream(status: u16, body: serde_json::Value) -> wiremock::MockServer {
    let server = wiremock::MockServer::start().await;
    wiremock::Mock::given(wiremock::matchers::method("POST"))
        .and(wiremock::matchers::path("/v1/web-search"))
        .respond_with(wiremock::ResponseTemplate::new(status).set_body_json(body))
        .mount(&server)
        .await;
    server
}

/// The same door, answering with RAW BYTES instead of a `serde_json::Value`.
///
/// WHY A SIBLING AND NOT A WIDENING: `set_body_json` serialises the `Value` it is
/// handed, so it CANNOT express the body this case needs. `{}` as a `Value` is
/// indistinguishable from `json!({})` — fine — but a vendor body that is not JSON at
/// all, a truncated payload, or one carrying a key this struct has never seen is only
/// expressible as bytes, and `ResponseTemplate::set_body_raw` is the only call that
/// takes them. Existing call sites keep `mock_specstream` and its `json!` bodies
/// untouched: a helper that took `impl Into<Body>` would push the choice into every
/// caller for the benefit of one case, and the type of the argument IS the information
/// here — "this body was written as JSON" versus "this body is what the wire sent".
///
/// The content type is the vendor's, so nothing downstream can tell the two mocks
/// apart except through the bytes themselves.
async fn mock_specstream_raw(status: u16, body: &'static str) -> wiremock::MockServer {
    let server = wiremock::MockServer::start().await;
    wiremock::Mock::given(wiremock::matchers::method("POST"))
        .and(wiremock::matchers::path("/v1/web-search"))
        .respond_with(
            wiremock::ResponseTemplate::new(status).set_body_raw(body, "application/json"),
        )
        .mount(&server)
        .await;
    server
}

/// The mock's endpoint, at the path the verb posts to.
fn mock_endpoint(server: &wiremock::MockServer) -> String {
    format!("{}/v1/web-search", server.uri())
}

/// A `data.sources` payload with two sources — one carrying `published`, one
/// carrying whitespace-only `published` (the shape the `.filter` guard exists for).
fn two_source_body() -> serde_json::Value {
    json!({
        "data": {
            "request_id": "req_1",
            "query": "rust lifetimes",
            "took_ms": 412,
            "price_usd": 0.005,
            "sources": [
                {
                    "url": "https://example.dev/one",
                    "title": "One",
                    "snippet": "first snippet",
                    "published": "2026-01-02"
                },
                {
                    "url": "https://example.dev/two",
                    "title": "Two",
                    "snippet": "second snippet",
                    "published": "   "
                }
            ]
        }
    })
}

/// (a) No stored row and no env var ⇒ `Invalid`, naming BOTH places a person can
/// put the key.
///
/// `Invalid` and not `Io`: the call was well-formed, the caller is simply not
/// admissible yet, and a model reacts to "go configure this" differently from "the
/// network failed". Both sentences are asserted because a refusal naming only
/// Settings is a dead end for a headless run and one naming only the env var is a
/// dead end for a person in the app.
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn specstream_search_without_a_key_refuses_naming_both_places_one_lives() {
    let _lock = crate::test_support::env_lock();
    let _env = clear_search_env();
    let (_dir, db) = search_db("ht-verb-ss-nokey-").await;

    let err = run(
        &db,
        Some("sess-caller"),
        false,
        "specstream_search",
        json!({ "query": "rust lifetimes" }),
    )
    .await
    .expect_err("an unconfigured provider is a refusal, never an empty answer");

    assert!(
        err.contains("Settings"),
        "the refusal names the Settings screen — got {err}"
    );
    assert!(
        err.contains("SPECSTREAM_API_KEY"),
        "and the env var a headless run would set — got {err}"
    );
    assert!(
        !err.contains("network") && !err.contains("HTTP"),
        "and it is a CONFIG refusal, not a network one wearing a config sentence — \
         the two need different fixes and the model reads this verbatim; got {err}"
    );
    assert_no_banned_substrings(&err, "the no-key refusal");
}

/// The `read` / `subagent` ban, applied to a MODEL-FACING SENTENCE rather than to a
/// spec.
///
/// `surface.rs`'s `no_host_tool_spec_names_read_or_subagent` scans spec TEXT, and
/// `verbs.rs`'s forward-move case established that the same ban binds a refusal's
/// sentence, because a tool result reaches the model exactly as a spec does and
/// `worker_e2e`'s `!tools_section.contains("read")` assertion is only meaningful while
/// nothing the model can see contains it. A Search verb is the WORST-shaped one for
/// this rule — the obvious sentences are all "no pages FOUND to be read" — so every
/// sentence it can answer with goes through here. Nothing else in the tree checks these
/// strings, so a rewording that reaches for `ready` / `already` / `thread` would redden
/// only the Windows leg's grep, far from the edit that caused it.
fn assert_no_banned_substrings(text: &str, what: &str) {
    for banned in ["read", "subagent"] {
        assert!(
            !text.contains(banned),
            "{what} contains `{banned}`, which makes worker_e2e's \
             !tools_section.contains(\"{banned}\") assertion pass while proving nothing \
             — rewrite the SENTENCE, not this test (`ready`, `thread`, `already`, \
             `spread` and `reads` all contain the substring). Got: {text}"
        );
    }
}

/// (e) A missing `query` is `Invalid` naming the key, before any key resolution.
///
/// Order matters and is asserted: the parameter check runs FIRST, so a malformed
/// call gets the sentence the model can fix rather than a lecture about a key it
/// may well have configured.
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn specstream_search_refuses_a_missing_query_before_it_asks_for_a_key() {
    let _lock = crate::test_support::env_lock();
    let _env = clear_search_env();
    let (_dir, db) = search_db("ht-verb-ss-noquery-").await;

    let err = run(
        &db,
        Some("sess-caller"),
        false,
        "specstream_search",
        json!({}),
    )
    .await
    .expect_err("`query` is required by the spec and by the executor");

    assert!(
        err.contains("query"),
        "the refusal names the KEY so the model can fix it (the `missing` helper's \
         rule, same as the board verbs) — got {err}"
    );
    assert!(
        !err.contains("SPECSTREAM_API_KEY"),
        "and it does NOT blame the key — the call never reached the key check, so a \
         model told to configure a credential it has already configured wastes a \
         turn; got {err}"
    );
    assert_no_banned_substrings(&err, "the missing-`query` refusal");
}

/// (b) A stored key ⇒ the call PROCEEDS: it gets past the key gate and fails
/// further out, at the vendor.
///
/// This case runs against the SHIPPED `const` endpoint on purpose — it is the only
/// case that proves `run` reaches the verb at all and that production's endpoint is
/// the constant. No mock, so no assertion about the response; the assertion is
/// about which gate the call stopped at.
///
/// THIS CASE MAKES A LIVE PUBLIC EGRESS CALL: it is the ONE non-ignored test in the
/// lib suite that opens a real TCP connection to port 443 (`api.specstream.ai`, the
/// shipped `const`), and on a host that resolves DNS while blackholing TCP that
/// connect costs `safe_fetch`'s 10 s `CONNECT_TIMEOUT` — so a slow suite with this
/// name at the top of the timing list is the clock, not a flake. It cannot fail on
/// the network, because it accepts `Ok` or `Err` and asserts only the gate.
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn specstream_search_with_a_stored_key_gets_past_the_key_gate() {
    let _lock = crate::test_support::env_lock();
    let _env = clear_search_env();
    let (_dir, db) = search_db("ht-verb-ss-stored-").await;
    db.set_search_provider_api_key("specstream", "ss_test")
        .expect("store a key");

    let outcome = run(
        &db,
        Some("sess-caller"),
        false,
        "specstream_search",
        json!({ "query": "rust lifetimes" }),
    )
    .await;

    // Either a network/vendor failure (the expected answer with no real key) or —
    // if a machine has a genuine `ss_test`-shaped credential and a live vendor — an
    // `Ok`. What may NOT happen is the config refusal.
    let err = match outcome {
        Ok(result) => {
            assert!(
                !result.is_error || !text_of(&result).contains("no SpecStream API key"),
                "a call with a stored key is never told it has no key; got {:?}",
                text_of(&result)
            );
            return;
        }
        Err(err) => err,
    };
    assert!(
        !err.contains("no SpecStream API key"),
        "the stored row satisfied the key gate, so the failure must be further out \
         (vendor or network) — got {err}"
    );
    assert!(
        !err.contains("is not a host tool"),
        "and the dispatch knows the name — a dropped `match` arm would answer this \
         sentence and every case above would still pass; got {err}"
    );
}

/// (c) `SPECSTREAM_API_KEY` wins over the stored row — the crate's precedence,
/// reproduced at the resolution site and not inside storage.
///
/// The trick that makes this observable OFFLINE and in both directions at once: the
/// stored key carries a newline, which no `HeaderValue` accepts. So whichever
/// credential the request was built from is whichever one the error names — the
/// stored key would fail at header construction, BEFORE the network, and the env
/// key gets that much further. A test that merely asserted "some error" would pass
/// with the precedence inverted; this one cannot.
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn specstream_search_prefers_the_environment_key_over_the_stored_row() {
    let _lock = crate::test_support::env_lock();
    let _env = clear_search_env();
    let (_dir, db) = search_db("ht-verb-ss-envwins-").await;
    // Interior control character SURVIVES the store's edge-trim (that is the
    // storage contract: `a b` and `a\nb` are keys, only the edges are trimmed), so
    // the row really does hold a value a header cannot be built from.
    db.set_search_provider_api_key("specstream", "ss\nstored-row")
        .expect("store a header-hostile key");
    let _key = set_search_env("SPECSTREAM_API_KEY", "ss_env_wins");

    let err = run(
        &db,
        Some("sess-caller"),
        false,
        "specstream_search",
        json!({ "query": "rust lifetimes" }),
    )
    .await
    .expect_err("no live vendor is required to prove WHICH key was used");

    assert!(
        !err.contains("authorization header"),
        "the request was built from the ENV key, so it cannot have failed building a \
         header from the STORED one — the precedence inverted itself; got {err}"
    );
    assert!(
        !err.contains("no SpecStream API key"),
        "and a key WAS found; got {err}"
    );
    assert_no_banned_substrings(&err, "the header-construction refusal");
}

/// The mirror of (c): with no env var, the STORED row is what reaches the header.
///
/// Without this case (c) is half-blind — it proves the env key is usable, not that
/// the row is wired to the request at all. Here the row is the only candidate and
/// its newline must surface as the header failure, deterministically and with no
/// network at all.
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn specstream_search_builds_the_header_from_the_stored_row_when_env_is_clear() {
    let _lock = crate::test_support::env_lock();
    let _env = clear_search_env();
    let (_dir, db) = search_db("ht-verb-ss-rowused-").await;
    db.set_search_provider_api_key("specstream", "ss\nstored-row")
        .expect("store a header-hostile key");

    let err = run(
        &db,
        Some("sess-caller"),
        false,
        "specstream_search",
        json!({ "query": "rust lifetimes" }),
    )
    .await
    .expect_err("a key a header cannot be built from is a failure, not a silent skip");

    assert!(
        err.contains("authorization header"),
        "the stored row reached the request — the failure is building a header from \
         it; got {err}"
    );
    assert_no_banned_substrings(&err, "the stored-row header refusal");
}

/// (d) `num_results` is CLAMPED to the advertised 1..=20 and never sent as `0`.
///
/// THE MUTATION THIS EXISTS FOR: forwarding the model's number. `0` is not a search
/// with zero results — on a metered API it is an unspecified request, and the spec
/// advertises 1 to 20, so anything outside that is the model reaching past its own
/// documented interface. Both bounds are asserted on the request BODY, which is the
/// only place the clamp exists.
///
/// WHY `21` IS IN THE TABLE: it is the SMALLEST input above the bound, and it is the
/// only row that catches an off-by-one written as a COMPARISON. An implementation of
/// the shape `if v > MAX_RESULTS + 1 { MAX_RESULTS } else { v }` answers `50` with `20`
/// and `21` with `21` — the `50` row is green under it and says nothing, while the `21`
/// row reddens. Measured, for the record: under the OTHER off-by-one shape, the `clamp`
/// upper argument itself (`MAX_RESULTS = 21`), `50` also reddens, because `clamp` makes
/// its output track the bound (`clamp(50, 1, 21) = 21`). `21` is kept as the boundary
/// row either way — a bound that is only tested from far outside it is a bound nobody
/// stood next to — and `50` is kept because it is the shape a model actually sends.
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn specstream_search_clamps_num_results_to_the_advertised_range() {
    let _lock = crate::test_support::env_lock();
    let _env = clear_search_env();
    let (_dir, db) = search_db("ht-verb-ss-clamp-").await;
    db.set_search_provider_api_key("specstream", "ss_test")
        .expect("store a key");

    for (sent, expected) in [(0u64, 1u64), (21, 20), (50, 20), (7, 7)] {
        let server = mock_specstream(200, two_source_body()).await;
        // The mock answers 200 with two sources whatever it is sent, so the ONLY
        // way to see the clamp is to ask the mock what arrived.
        let result = exec::specstream_search_at(
            &db,
            &json!({ "query": "rust lifetimes", "num_results": sent }),
            &mock_endpoint(&server),
        )
        .await
        .unwrap_or_else(|e| panic!("num_results {sent} should be accepted: {e}"));
        assert!(!result.is_error, "num_results {sent} is a legal call");

        let requests = server.received_requests().await.expect("recorded");
        let body: serde_json::Value =
            serde_json::from_slice(&requests[0].body).expect("a JSON request body");
        assert_eq!(
            body["num"],
            json!(expected),
            "`num_results: {sent}` must go out as `num: {expected}` — the clamp is \
             the difference between an advertised range and a forwarded typo"
        );
        assert_eq!(
            body["q"],
            json!("rust lifetimes"),
            "and OUR `query` maps to the VENDOR's `q` — a provider that renamed the \
             field is a 400, not a search"
        );
        assert_eq!(
            body["compact"],
            json!(true),
            "`compact: true` is what buys the title/url/snippet-only shape this \
             verb's formatting assumes"
        );
    }
}

/// `num_results` ABSENT and `num_results: null` both send the default, and a
/// wrong-typed one is REFUSED naming the key — the `opt_str` rule applied to a number.
///
/// THREE things this case owns, and each is the only place it is owned:
///
/// 1. **The default is `5`, exactly.** The assertion used to be
///    `(1..=20).contains(&num)`, which a mutation of the default from `5` to `1` or
///    to `20` walks straight through — a pin that cannot see the number it claims to
///    pin. An exact `assert_eq!` is the smallest thing that makes the default a
///    decision rather than an accident, and the default is a cost decision: this verb
///    is metered per call and per source, so the number a model gets for free is the
///    number a person pays for by default.
/// 2. **`Value::Null` takes the same arm as an absent key.** The production match is
///    `None | Some(Value::Null) => 5`, and only the `None` half was exercised; the
///    `Null` half is what a model that sends `"num_results": null` (a very common
///    shape from a serializer that emits every field it knows about) lands on. Delete
///    that pattern and the `null` call answers the `missing_count` refusal instead of
///    searching, which is a refusal the model was never given a way to fix.
/// 3. **A value `serde_json` cannot read as a `u64` is REFUSED, not clamped.** `-5`
///    and `1.5` are the two shapes that matter and they are pinned as what they
///    actually are: `Value::as_u64()` is `None` for a negative and for any float, so
///    they take the refusal arm, NOT the clamp. Pinning them as refusals is the point
///    — a future "simplify" to `as_f64().unwrap_or(5.0) as u64` would silently accept
///    both, inventing a count nobody sent on a metered API, and this is the case that
///    reddens when that happens. The two rows catch DIFFERENT future regressions: a
///    clamp re-written against `as_i64()` accepts `-5` (so the negative row reddens
///    while the float row, still not an `i64`, stays green), and one re-written
///    against `as_f64()` accepts `1.5` and rounds it.
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn specstream_search_defaults_num_results_and_refuses_a_wrong_typed_one() {
    let _lock = crate::test_support::env_lock();
    let _env = clear_search_env();
    let (_dir, db) = search_db("ht-verb-ss-default-").await;
    db.set_search_provider_api_key("specstream", "ss_test")
        .expect("store a key");

    // (1) + (2) The DEFAULT, from both halves of the `None | Some(Value::Null)` arm.
    // `json!({...})` cannot spell an explicit `Null` without `Value::Null` — a
    // literal `null` in the macro DOES produce `Value::Null`, but spelling it as the
    // variant keeps the intent visible next to the production pattern it exercises.
    for (spelling, params) in [
        ("absent", json!({ "query": "rust lifetimes" })),
        (
            "explicit `null`",
            json!({ "query": "rust lifetimes", "num_results": serde_json::Value::Null }),
        ),
    ] {
        let server = mock_specstream(200, two_source_body()).await;
        exec::specstream_search_at(&db, &params, &mock_endpoint(&server))
            .await
            .unwrap_or_else(|e| panic!("a {spelling} `num_results` is legal: {e}"));
        let body: serde_json::Value =
            serde_json::from_slice(&server.received_requests().await.expect("recorded")[0].body)
                .expect("a JSON request body");
        assert_eq!(
            body["num"],
            json!(5),
            "a {spelling} `num_results` sends the DEFAULT — exactly 5, not merely \
             something inside the advertised range: the old range assertion stayed \
             green with the default at 1 and with it at 20, and on a metered API the \
             default is the count a person pays for without asking; got {body}"
        );
    }

    // (3) REFUSED, not clamped: a negative and a float. `Value::as_u64()` is `None`
    // for both, so neither reaches `clamp` — and both must refuse WITHOUT spending
    // the metered call, which is what the empty-request assertion below is for.
    for (spelling, sent) in [("a negative", json!(-5)), ("a float", json!(1.5))] {
        let server = mock_specstream(200, two_source_body()).await;
        let err = exec::specstream_search_at(
            &db,
            &json!({ "query": "rust lifetimes", "num_results": sent }),
            &mock_endpoint(&server),
        )
        .await
        .expect_err("`{spelling}` `num_results` is REFUSED, not clamped — see the case doc");

        assert!(
            err.to_string().contains("num_results"),
            "and the refusal names the key (the shared helper's rule); got {err}"
        );
        assert!(
            server
                .received_requests()
                .await
                .expect("recorded")
                .is_empty(),
            "and a refused parameter sends NOTHING — a metered call must not happen \
             on the way to saying the call was malformed; `{spelling}` reached the \
             vendor"
        );
        assert_no_banned_substrings(&err.to_string(), "the wrong-typed-`num_results` refusal");
    }

    // The string, which is the shape the case started with: same arm, same refusal.
    let server = mock_specstream(200, two_source_body()).await;
    let err = exec::specstream_search_at(
        &db,
        &json!({ "query": "rust lifetimes", "num_results": "five" }),
        &mock_endpoint(&server),
    )
    .await
    .expect_err("`num_results: \"five\"` is a value the model meant to send");
    assert!(
        err.to_string().contains("num_results"),
        "and the refusal names the key; got {err}"
    );
    assert!(
        server
            .received_requests()
            .await
            .expect("recorded")
            .is_empty(),
        "and a refused parameter sends NOTHING — a metered call must not happen on \
         the way to saying the call was malformed"
    );
    assert_no_banned_substrings(&err.to_string(), "the wrong-typed-`num_results` refusal");
}

/// The stored key goes out as `Authorization: Bearer <key>`, and nothing else.
///
/// `details` is asserted in the same case because it is the frozen-vocabulary
/// contract: EXACTLY `provider`, `resultCount`, `results`. A fourth key costs four
/// coordinated edits in `src/lib/toolDetailsRegistry.test.ts` plus its
/// `PRODUCER_KEYS.length` pin, and `exec/session.rs`'s "four coordinated edits"
/// comment undercounts that. And NO `responseId`: `web/cache.rs`'s `global_cache()`
/// is a `static OnceLock` in the WORKER, so a minted handle from this process is a
/// `get_search_content` link that can never resolve.
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn specstream_search_sends_a_bearer_key_and_answers_the_three_frozen_detail_keys() {
    let _lock = crate::test_support::env_lock();
    let _env = clear_search_env();
    let (_dir, db) = search_db("ht-verb-ss-wire-").await;
    db.set_search_provider_api_key("specstream", "ss_test")
        .expect("store a key");

    let server = mock_specstream(200, two_source_body()).await;
    let result = exec::specstream_search_at(
        &db,
        &json!({ "query": "rust lifetimes", "num_results": 3 }),
        &mock_endpoint(&server),
    )
    .await
    .expect("a 200 with sources is an answer")
    .clone();

    let request = &server.received_requests().await.expect("recorded")[0];
    assert_eq!(
        request
            .headers
            .get("authorization")
            .and_then(|v| v.to_str().ok()),
        Some("Bearer ss_test"),
        "the vendor's auth scheme is `Authorization: Bearer` — an `x-api-key` copy of \
         `keenable.rs` is a 401 here"
    );
    assert_eq!(
        request
            .headers
            .get("content-type")
            .and_then(|v| v.to_str().ok()),
        Some("application/json"),
        "and the POST body is JSON"
    );

    assert!(!result.is_error, "two sources is a success");
    let details = result.details.clone().expect("`details` rides the answer");
    let keys: Vec<String> = {
        let mut k: Vec<String> = details
            .as_object()
            .expect("an object")
            .keys()
            .cloned()
            .collect();
        k.sort();
        k
    };
    assert_eq!(
        keys,
        vec!["provider", "resultCount", "results"],
        "`details` is EXACTLY the three already-frozen producer keys — a fourth is \
         four edits in toolDetailsRegistry.test.ts plus its length pin, and a \
         `responseId` is a link that can never resolve from this process"
    );
    assert_eq!(
        details["provider"], "specstream",
        "the id the UI badge shows"
    );
    assert_eq!(details["resultCount"], 2);

    let results = details["results"].as_array().expect("an array");
    assert_eq!(results.len(), 2);
    assert_eq!(results[0]["title"], "One");
    assert_eq!(results[0]["url"], "https://example.dev/one");
    assert_eq!(results[0]["snippet"], "first snippet");
    assert_eq!(
        results[0]["publishedDate"], "2026-01-02",
        "`published` is renamed `publishedDate` — the key the crate's own search \
         items already use, so the frontend needs no new reader"
    );
    assert!(
        results[1].get("publishedDate").is_none(),
        "a whitespace-only `published` is OMITTED, not shipped as `\"   \"` — the \
         `tavily.rs` / `keenable.rs` `.filter` guard, and an empty string here would \
         render an empty date chip"
    );

    let text = text_of(&result);
    assert!(
        text.contains("[One](https://example.dev/one)"),
        "the crate's own `[title](url)` shape; got {text}"
    );
    assert!(
        text.contains("first snippet"),
        "and the snippet under it; got {text}"
    );
    assert!(
        !text.contains("responseId"),
        "and the text mints no handle this process cannot back; got {text}"
    );
    assert_no_banned_substrings(&text, "the result text");
}

/// Zero results is an ANSWER, not an error — the repo's own rule (`board.rs`: an
/// absent card is `Ok`, because an `is_error` result invites a retry of the same
/// call), and here it is also the expensive rule: a metered call that legitimately
/// found nothing must not be re-spent by a model chasing an error.
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn specstream_search_answers_zero_results_rather_than_failing() {
    let _lock = crate::test_support::env_lock();
    let _env = clear_search_env();
    let (_dir, db) = search_db("ht-verb-ss-empty-").await;
    db.set_search_provider_api_key("specstream", "ss_test")
        .expect("store a key");

    let server = mock_specstream(
        200,
        json!({ "data": { "request_id": "r", "query": "q", "took_ms": 9, "price_usd": 0.005, "sources": [] } }),
    )
    .await;
    // THE FIXTURE QUERY IS INERT, and the `!text.contains("error")` assertion below
    // only means anything while it stays that way. The zero-results sentence
    // INTERPOLATES the caller's query into a backtick span
    // ("no results from SpecStream for `{query}` — …"), so a query containing the word
    // `error`, a backtick or a newline would make that assertion fail on the QUERY and
    // not on the sentence — and, worse, a future edit that swapped this fixture for a
    // livelier query would silently turn the assertion into one about a model's string.
    // Pinned here so the dependency is stated where it can break, not discovered.
    let query = "a query nothing matches";
    for banned in ["error", "`", "\n"] {
        assert!(
            !query.contains(banned),
            "this fixture query must stay INERT — the sentence wraps it in a backtick \
             span, so `{banned}` in it would be what the assertion below is actually \
             looking at; got {query:?}"
        );
    }
    let result =
        exec::specstream_search_at(&db, &json!({ "query": query }), &mock_endpoint(&server))
            .await
            .expect("an empty result set is an answer");

    assert!(!result.is_error, "zero results is NOT a failed tool result");
    assert_eq!(
        result.details.as_ref().expect("details")["resultCount"],
        0,
        "and it says so in the payload the UI reads"
    );
    let text = text_of(&result);
    assert!(
        text.contains("no results"),
        "the sentence says nothing was found, plainly; got {text}"
    );
    assert!(
        !text.contains("error"),
        "and it does not read as a failure — a model that sees `error` here spends \
         another metered call; got {text}"
    );
    assert_no_banned_substrings(&text, "the zero-results sentence");
}

/// (the envelope, AT THE SEAM) A `200` whose body is `{}` — no `data` object at all —
/// is an `Err` whose sentence NAMES THE ENVELOPE, through the verb.
///
/// WHY THIS CASE LANDS HERE AND NOT ONLY IN THE INLINE UNIT REGION. The defect was
/// never "`parse_specstream` returns the wrong thing"; it was a `200` with no `data`
/// answering `is_error: false` **through the verb**, so the model was told "the search
/// ran and found nothing" about a response this process had not parsed. The unit pin
/// calls `parse_specstream` directly and therefore cannot see the two things that made
/// the bug user-visible: that the error survives the `?` through `specstream_search_inner`
/// and the deadline wrapper, and that it arrives as a FAILED tool result rather than as
/// text. This case drives `specstream_search_at` — the same body the shipped wrapper
/// calls — and asserts both.
///
/// `{}` is spelled as RAW BYTES for the reason [`mock_specstream_raw`] gives: the body
/// is the point, and a helper that re-serialises a `Value` is a body this file wrote
/// rather than a body a vendor sent. `{"data":null}` and a `{"error":{…}}` envelope take
/// the same arm and are covered by the inline unit cases; this is the barest one.
///
/// The sentence is asserted to name BOTH `data` and the envelope, because an error that
/// says only "the response could not be parsed" sends a person to the network and not to
/// the shape — and the whole reason this arm exists is that the shape, not the transport,
/// is what failed.
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn specstream_search_refuses_a_200_whose_envelope_carries_no_data() {
    let _lock = crate::test_support::env_lock();
    let _env = clear_search_env();
    let (_dir, db) = search_db("ht-verb-ss-noenv-").await;
    db.set_search_provider_api_key("specstream", "ss_test")
        .expect("store a key");

    let server = mock_specstream_raw(200, "{}").await;
    let err = exec::specstream_search_at(
        &db,
        &json!({ "query": "rust lifetimes" }),
        &mock_endpoint(&server),
    )
    .await
    .expect_err("an envelope with no `data` is a failure, never an empty answer");

    assert!(
        err.to_string().contains("data"),
        "the refusal names `data` — the field that was missing; got {err}"
    );
    assert!(
        err.to_string().contains("envelope"),
        "and it says the ENVELOPE mismatched, which is the fact the model relays \
         correctly and the fact a bare parse error does not carry; got {err}"
    );
    assert!(
        !err.to_string().contains("no results"),
        "and it is NOT the zero-results sentence — that one is a claim about the web \
         and this response supports no such claim; got {err}"
    );
    assert!(
        !err.to_string().contains("no SpecStream API key"),
        "and it is not mistaken for the config refusal, which needs a different fix; \
         got {err}"
    );
    assert_no_banned_substrings(&err.to_string(), "the no-`data` envelope refusal");
}

/// (the response bound, AT THE SEAM) A vendor that sends 30 sources when 3 were asked
/// for answers with THREE — `details.resultCount` AND `details.results` both at 3.
///
/// WHY BOTH HALVES, and why at this door. `page.results(n)` is called directly by the
/// inline unit case, so the truncation is pinned one layer below the defect: what a
/// person and a model actually meet is `details`, and `resultCount` is the number the UI
/// badge renders. A truncation that cut `results` and left `resultCount` at 30 — the
/// natural mistake, since `details["resultCount"] = json!(results.len())` is a separate
/// statement from the `results()` call — would pass a unit test on the mapper and put a
/// count on screen that does not match the list under it. Asserting the pair through
/// `specstream_search_at` is what makes that combination impossible.
///
/// This is also where the `MIN_RESULTS = 1` / `truncate_results(limit > 0)` interaction
/// becomes load-bearing rather than a unit-test curiosity: `truncate_results` SKIPS the
/// cut when `limit == 0` (its own `if limit > 0`), so a clamp that ever let `0` through
/// would deliver all 30 sources. `num_results: 3` is a plain in-range value, so this
/// case is about the seam and not about the clamp — the clamp's boundaries stay pinned
/// where they are.
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn specstream_search_bounds_a_vendor_that_over_delivers_to_the_count_it_asked_for() {
    let _lock = crate::test_support::env_lock();
    let _env = clear_search_env();
    let (_dir, db) = search_db("ht-verb-ss-bound-").await;
    db.set_search_provider_api_key("specstream", "ss_test")
        .expect("store a key");

    // 30 sources, well past both the requested 3 and `MAX_RESULTS`. The premise is
    // pinned below, because a fixture that quietly built fewer sources than it claims
    // would make the truncation assertion vacuous.
    let sources: Vec<serde_json::Value> = (0..30)
        .map(|i| {
            json!({
                "url": format!("https://example.dev/{i}"),
                "title": format!("Source {i}"),
                "snippet": format!("snippet number {i}"),
            })
        })
        .collect();
    assert_eq!(sources.len(), 30, "the fixture is 30 sources");
    let server = mock_specstream(
        200,
        json!({
            "data": {
                "request_id": "req_over",
                "query": "rust lifetimes",
                "took_ms": 900,
                "price_usd": 0.03,
                "sources": sources,
            }
        }),
    )
    .await;

    let result = exec::specstream_search_at(
        &db,
        &json!({ "query": "rust lifetimes", "num_results": 3 }),
        &mock_endpoint(&server),
    )
    .await
    .expect("an over-delivering vendor is still an answer, just a bounded one")
    .clone();

    assert!(!result.is_error, "over-delivery is not a failure");
    let details = result.details.clone().expect("`details` rides the answer");
    assert_eq!(
        details["resultCount"], 3,
        "`resultCount` is the BOUNDED count — the UI badge reads this number and it \
         must match the list under it"
    );
    let results = details["results"].as_array().expect("an array");
    assert_eq!(
        results.len(),
        3,
        "and the array the model is handed is bounded to what was asked for — an \
         unbounded one is a vendor-sized payload in a persisted transcript row"
    );
    // The FRONT of the list survives, so the bound is a truncation and not a random
    // sample or a reversal: source 0 is the vendor's top hit. (`details`'s own key set
    // is pinned to exactly three keys by the bearer-key case above; the text the model
    // sees is built from this same bounded vector.)
    assert_eq!(
        results[0]["url"], "https://example.dev/0",
        "the first source is the vendor's first"
    );
}

/// A non-2xx is a readable error NAMING THE STATUS. The vendor documents `402`
/// ("No key: the x402 PaymentRequired answer for this one call") and a `default`
/// error envelope, and both must arrive as a sentence rather than a panic or an
/// empty success.
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn specstream_search_names_the_vendor_status_on_a_non_2xx() {
    let _lock = crate::test_support::env_lock();
    let _env = clear_search_env();
    let (_dir, db) = search_db("ht-verb-ss-402-").await;
    db.set_search_provider_api_key("specstream", "ss_test")
        .expect("store a key");

    let server = mock_specstream(
        402,
        json!({ "error": { "code": "payment_required", "message": "no payment method" } }),
    )
    .await;
    let err = exec::specstream_search_at(
        &db,
        &json!({ "query": "rust lifetimes" }),
        &mock_endpoint(&server),
    )
    .await
    .expect_err("402 is a failure, not an empty answer");

    assert!(
        err.to_string().contains("402"),
        "the refusal names the STATUS — a metered provider's 402 and its 401 need \
         different fixes and the model can only relay what it is told; got {err}"
    );
    assert!(
        !err.to_string().contains("no SpecStream API key"),
        "and it is not mistaken for the config refusal; got {err}"
    );
    assert_no_banned_substrings(&err.to_string(), "the vendor-status refusal");
}

/// A `NetError` becomes `Io`, never a mislabelled `Invalid` — the one `impl From`
/// every transport failure funnels through, pinned from both directions of it.
///
/// WHY THIS CASE EXISTS. All ELEVEN `NetError` variants reach `HostToolError` through
/// a single `impl From<NetError> for HostToolError` in `exec/search.rs`, and that impl
/// is reachable ONLY by the `?` on `safe_fetch` — no test in the tree constructed one
/// or observed one arriving. The module argues at length that `Io` is "its only honest
/// arm" (`Invalid` would tell the model its own argument was wrong; `NotFound` would
/// name a missing row), and until this case that argument was a docblock. Re-pointing
/// the impl at `Invalid` — the plausible-looking "simplification", since a refused
/// route does feel like a refusal — kept every existing case green, because the other
/// cases assert the SENTENCE and every variant's sentence starts with the same
/// provider prefix. Matching the VARIANT is the only thing that sees it.
///
/// WHY TWO VARIANTS AND NOT ELEVEN. The impl has ONE arm and does not match on the
/// variant, so the mapping is a constant function: two inputs that both arrive as `Io`
/// pin the whole thing, and the other nine (`Unresolved`, `BlockedAddress`,
/// `TooManyRedirects`, `MissingRedirectLocation`, `TooLarge`, `Timeout`, `Cancelled`,
/// `Http`, `Io`) would each need a live transport or a hostile network to reach — a
/// DNS failure, a redirect chain, a 5 MB body — for no additional coverage of the
/// mapping. The two chosen are the two reachable OFFLINE and deterministically through
/// the test-only endpoint seam, and they are the two that fail BEFORE a socket opens,
/// which is also the half a CI box can always reproduce.
///
/// WHY THE ENDPOINT ARGUMENT IS THE DOOR. `run` discards the type — `Inbound::
/// HostToolResponse` carries a `String` — so the variant is unobservable through it.
/// `specstream_search_at` returns the typed `HostToolError`, and the endpoint is its
/// third parameter precisely so a case can point the fetch somewhere else; here
/// somewhere else is somewhere un-parseable and somewhere refused.
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn specstream_search_maps_a_net_error_to_io_and_not_to_a_refusal() {
    let _lock = crate::test_support::env_lock();
    let _env = clear_search_env();
    let (_dir, db) = search_db("ht-verb-ss-neterr-").await;
    // A well-formed key, so the call gets PAST the key gate and the header build, and
    // the first thing that can fail is the fetch — the only producer of `NetError`.
    db.set_search_provider_api_key("specstream", "ss_test")
        .expect("store a key");

    for (what, endpoint) in [
        // `Url::parse` refuses it ⇒ `NetError::InvalidUrl`.
        ("an un-parseable address", "not a url"),
        // Parses, then the scheme guard refuses it ⇒ `NetError::DeniedScheme`.
        ("a refused scheme", "ftp://x/"),
    ] {
        let err = exec::specstream_search_at(&db, &json!({ "query": "rust lifetimes" }), endpoint)
            .await
            .expect_err(&format!(
                "`{what}` must fail the fetch, never answer with zero results"
            ));

        let message = match err {
            crate::storage::HostToolError::Io { message } => message,
            other => panic!(
                "a `{what}` failed as {other:?}, and that is the WRONG arm: the \
                 transport failed, the caller's argument did not. `Invalid` tells a \
                 model to re-type a parameter it typed correctly; `NotFound` tells it \
                 a row is missing. `exec/search.rs`'s `impl From<NetError>` argues \
                 `Io` is the only honest arm — this is the case that holds it to that"
            ),
        };

        assert!(
            message.starts_with("[specstream] error: "),
            "and the sentence keeps the crate's provider-error shape, so a Search \
             transport failure sounds the same as any of the seven crate providers'; \
             got {message}"
        );
        assert!(
            !message.contains("no SpecStream API key"),
            "and a transport failure is never mistaken for the CONFIG refusal — the \
             two need opposite fixes (wait and retry, versus go configure something); \
             got {message}"
        );
        assert_no_banned_substrings(&message, &format!("the {what} refusal"));
    }
}

/// The metered cost rides the TEXT, because that is the half of the result that
/// reaches a person through the model. It is deliberately NOT a `details` key —
/// a fourth producer key is four coordinated edits in the frozen TS vocabulary, and
/// a cost a user can be told about does not need a renderer.
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn specstream_search_reports_what_the_call_cost_in_the_text() {
    let _lock = crate::test_support::env_lock();
    let _env = clear_search_env();
    let (_dir, db) = search_db("ht-verb-ss-cost-").await;
    db.set_search_provider_api_key("specstream", "ss_test")
        .expect("store a key");

    let server = mock_specstream(200, two_source_body()).await;
    let result = exec::specstream_search_at(
        &db,
        &json!({ "query": "rust lifetimes" }),
        &mock_endpoint(&server),
    )
    .await
    .expect("a 200 is an answer");

    let text = text_of(&result);
    assert!(
        text.contains("$0.005"),
        "the vendor's `data.price_usd` is quoted in the text so the model can tell \
         the user what the call cost — this verb is the first Search path in this app \
         that spends money per call; got {text}"
    );
    assert_eq!(
        result
            .details
            .as_ref()
            .expect("details")
            .as_object()
            .expect("an object")
            .len(),
        3,
        "and the cost is NOT a fourth `details` key"
    );
    assert_no_banned_substrings(&text, "the cost sentence");
}

/// THE THIRD LEG OF THE PROXY LADDER, SEEN THROUGH THE VERB: `HTTPS_PROXY` reaches
/// `FetchOpts.proxy`, and the request really does go out THROUGH the proxy.
///
/// WHY THIS CASE EXISTS AND THE `proxy_from_env` UNIT TESTS DO NOT COVER IT. That
/// case (in `exec/search.rs`) proves the ladder RESOLVES; nothing proved the verb
/// PASSED THE RESOLVED VALUE ON. Deleting `proxy: proxy_from_env()` and writing
/// `proxy: None` kept every test in the tree green, and `None` is not a neutral
/// value here: `safe_fetch`'s `else` arm is `builder.no_proxy()`, which ACTIVELY
/// disables reqwest's own env/system proxy detection. So the missing line does not
/// "fall back to the environment" — it sends a corporate-network user's search (and
/// their bearer key) out DIRECTLY, on a network where direct egress is refused.
/// Green on CI, wrong on the developer's machine: the class ADR 0121 names, in its
/// worst shape, because the failure is invisible from the machine that has the bug.
///
/// THE SEAM, and why it works on loopback. Server A is the endpoint (passed through
/// the test-only `specstream_search_at`); server B is what `HTTPS_PROXY` names. The
/// assertion is that **B** is the server that saw a request, and A is the one that
/// saw none. This is legal rather than an SSRF bypass for the reason the module
/// header states: `safe_fetch` verifies a proxy address against the same blocklist
/// (`resolve_and_verify_addrs` on the proxy host, before the client is even built)
/// and loopback is DELIBERATELY admitted (ADR 0057), so `http://127.0.0.1:PORT`
/// passes the guard exactly as the mock endpoint does. Nothing here weakens the
/// guard; both addresses are ones it is designed to allow.
///
/// WHY THE MOCK ON B MATCHES ANYTHING AND ANSWERS 500. B is a proxy, not the vendor:
/// reqwest sends an `http`-scheme proxy request whose URI is absolute
/// (`POST http://127.0.0.1:PORT_A/v1/web-search`), so no `path` matcher is used —
/// the mock accepts whatever arrives and answers 500. The 500 is deliberate and it
/// is what makes the case robust: the verb's answer is then the vendor-status
/// refusal, which is a SUCCESS PATH for this test (the request reached B, B answered,
/// the verb formatted the answer). The assertion is about WHICH SERVER GOT THE
/// BYTES, never about the verdict. Two counts are asserted — B exactly one, A zero —
/// so neither a dropped proxy (B zero, A one) nor a mutation that breaks the fetch
/// outright (both zero) can pass.
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn specstream_search_routes_through_the_proxy_the_environment_names() {
    let _lock = crate::test_support::env_lock();
    let _env = clear_search_env();
    let (_dir, db) = search_db("ht-verb-ss-proxy-").await;
    db.set_search_provider_api_key("specstream", "ss_test")
        .expect("store a key");

    // A = the endpoint the verb is pointed at. Deliberately NO mounted mock: if the
    // proxy leg is missing, the direct request arrives here with no mock to answer
    // it, and A's recorded request count is still the evidence.
    let endpoint_server = wiremock::MockServer::start().await;
    // B = the proxy, from `HTTPS_PROXY`. Matches anything, answers 500.
    let proxy_server = wiremock::MockServer::start().await;
    wiremock::Mock::given(wiremock::matchers::any())
        .respond_with(wiremock::ResponseTemplate::new(500).set_body_string("not the vendor"))
        .mount(&proxy_server)
        .await;

    let _proxy = set_search_env("HTTPS_PROXY", &proxy_server.uri());

    let outcome = exec::specstream_search_at(
        &db,
        &json!({ "query": "rust lifetimes" }),
        &mock_endpoint(&endpoint_server),
    )
    .await;
    // Whatever the verb answers, the case is about the wire. A 500 from the mock is
    // the expected answer; a transport error is also admissible if the proxy's
    // answer is unusable. Neither is asserted — see the doc above.
    let _ = outcome;

    let via_proxy = proxy_server
        .received_requests()
        .await
        .expect("the proxy records");
    let direct = endpoint_server
        .received_requests()
        .await
        .expect("the endpoint records");

    assert_eq!(
        via_proxy.len(),
        1,
        "the request went out THROUGH the proxy `HTTPS_PROXY` names — the proxy \
         server saw {} request(s). A `proxy: None` in `FetchOpts` is not a fallback \
         to the environment: `safe_fetch`'s `else` arm is `builder.no_proxy()`, which \
         turns OFF reqwest's own env detection, so a dropped `proxy_from_env()` sends \
         a corporate-network user's search and bearer key out directly",
        via_proxy.len()
    );
    assert!(
        direct.is_empty(),
        "and the endpoint server saw NOTHING directly ({} request(s)) — the one \
         request was the proxy hop, not a direct connect to the target; a direct \
         connect is exactly what `no_proxy()` produces; got {direct:?}",
        direct.len()
    );

    // And the bytes that reached the proxy are the verb's own body: the clamp, the
    // `q` rename and the bearer header all survived the hop. This is what stops the
    // case passing on some unrelated connection to B.
    let body: serde_json::Value = serde_json::from_slice(&via_proxy[0].body)
        .expect("the proxied request carries the verb's JSON body");
    assert_eq!(
        body["q"],
        json!("rust lifetimes"),
        "the proxied body is THIS verb's search body, not incidental traffic; got {body}"
    );
    assert_eq!(
        body["num"],
        json!(5),
        "and it went out with the default count — the same request the direct case \
         sends, one hop away; got {body}"
    );
}

/// The Settings half, on the same door the user sees (the `mark_done` precedent):
/// a verb the model is advertised that Settings cannot see cannot be disabled.
#[tokio::test]
async fn list_tools_advertises_specstream_search_to_settings() {
    let names = crate::commands::settings::list_tools()
        .await
        .expect("the composed tool list builds");
    assert!(
        names.iter().any(|n| n == "specstream_search"),
        "`specstream_search` must be in the Settings list or the user cannot disable \
         a metered verb — got {names:?}"
    );
    // And DISJOINT, which the length check below cannot see on its own: a host spec
    // spelled `web_search` would leave `names.len()` at 19 + 9 and this list carrying
    // one name TWICE, so the checkbox list shows one row whose enabled-state is
    // ambiguous. Dedup length == length is the arm that catches it.
    //
    // THE SORT IS DONE HERE ON PURPOSE, and it is not redundant with the sort
    // `list_tools` performs: `Vec::dedup` collapses ADJACENT equals only, so the
    // length comparison above is a duplicate check solely while the input arrives
    // sorted. Depending on the producer's sort is a pin with an undocumented expiry
    // date — move or drop `names.sort()` in `commands/settings.rs` (a natural edit if
    // the list ever stops being alphabetical, e.g. host tools first) and this assertion
    // quietly becomes a no-op for a duplicate at non-adjacent positions. Sorting the
    // copy first makes the check about DUPLICATES and not about somebody else's order.
    let mut deduped = names.clone();
    deduped.sort();
    deduped.dedup();
    assert_eq!(
        deduped.len(),
        names.len(),
        "no name appears twice in the Settings list — got {names:?}"
    );
    assert_eq!(
        names.len(),
        crate::agent::harness::tool_specs().len()
            + crate::agent::host_tools::host_tool_specs().len(),
        "and the Settings list is still exactly engine ++ host, each name once"
    );
}

/// THE LIVE CHECK: the real verb, the real endpoint, a real key, real money.
///
/// ```text
/// SPECSTREAM_API_KEY=ss_… cargo test --lib -- \
///     agent::host_tools::tests::search -- --ignored --nocapture
/// ```
///
/// # What this proves and why nothing above it does
///
/// Every other case in this file answers a `wiremock` body this file wrote. Those
/// bodies were transcribed from the vendor's OpenAPI and never observed, so they
/// prove the verb agrees with OUR READING of the contract; a vendor whose live
/// envelope differs from its own schema — a renamed field, `data` nested one level
/// deeper, `published` spelled `published_at` — passes all of them and answers a
/// real Session with `no results`. This is the case that reads the real envelope,
/// and it is the plan's last exit condition: the transcript row it prints names
/// `specstream` and its results are real pages.
///
/// # Why it is IN this crate and not under `src-tauri/tests/`
///
/// Its subject is the door a model's call actually arrives at — [`run`], the same
/// `pub(crate)` entry `router.rs`'s `HostToolCall` arm calls, so the dispatch arm,
/// the key resolution inside it and the verb all run. `exec::run` is `pub(crate)`
/// (only `host_tool_specs` is `pub`, and that for the headless IPC test), so an
/// integration test under `tests/` could reach at best `exec::specstream_search`
/// — a private-to-`exec` verb fn, unreachable from there at all — and would have to
/// re-implement the dispatch it is supposed to be checking. An in-crate test is the
/// only place the real door is callable.
///
/// # NO `clear_search_env()` HERE — and that is the check, not an oversight
///
/// Every other case in this file clears `SPECSTREAM_API_KEY` first, because its
/// assertion is about the ABSENCE of a key and a developer's exported key would
/// redden it on CI. This one reads the AMBIENT environment on purpose: the ambient
/// key IS the fixture, the thing the plan asked a person to set and ask for. Adding
/// `clear_search_env()` (or `set_search_env`) here would not make this test more
/// hermetic, it would make it a copy of the no-key case above and silently retire
/// the only measurement of the vendor's real shape. `env_lock()` IS taken, and for
/// the opposite reason: it keeps a sibling case from clearing the var between this
/// test's read of it and the verb's own read inside the call.
///
/// # Why it asserts STRUCTURE and never CONTENT
///
/// The vendor's ranking changes between runs and a page that ranks differently today
/// is not a desktop bug, so nothing here names a title, a domain or a version. What
/// IS pinned is the shape the frozen frontend reads — the three `details` keys, the
/// `resultCount`↔array agreement, a usable `url` and `title` per entry, and
/// `publishedDate` absent-or-non-empty (never `""`, which renders an empty date
/// chip) — because every one of those was inferred from a document rather than
/// observed. The human-facing half (which page actually came back, what it cost) is
/// printed, not asserted, and `--nocapture` is what shows it.
///
/// # Why `assert_no_banned_substrings` is deliberately NOT applied to this text
///
/// That helper binds OUR OWN sentences — the refusal strings and the formatting this
/// file's `[…](…)` assertion covers — because a spec-shaped word like `read` in a
/// tool result quietly voids `worker_e2e`'s `!tools_section.contains("read")` pin.
/// A LIVE result body is third-party prose this app does not author, and "read"
/// occurs in ordinary English ("Determine current stable rust version" pages are
/// full of it); asserting it away would make the check fail on the vendor's word
/// choice, which is not a defect here. The cases that own our wording assert it.
#[allow(clippy::await_holding_lock)]
#[tokio::test]
#[ignore = "SPENDS REAL MONEY (~$0.005 per run at SpecStream's metered rate — do NOT run \
            this in a loop) and needs a real `SPECSTREAM_API_KEY` in the environment: it \
            is the ONE case that reads the vendor's LIVE response shape, which every \
            other case here only assumed from the OpenAPI. It proves the plan's exit \
            condition — the transcript row names `specstream` and the results are real \
            pages. Run with `cargo test --lib -- agent::host_tools::tests::search -- \
            --ignored --nocapture`. With no key anywhere it asserts the config refusal \
            instead of failing, so a CI box without one stays green; CI never runs it \
            unasked because it is `#[ignore]`d."]
async fn specstream_search_answers_the_live_vendor_with_a_real_key() {
    // Serializes the env read (see the module doc above) — NOT a clear.
    let _lock = crate::test_support::env_lock();
    let (_dir, db) = search_db("ht-verb-ss-live-").await;

    // WHICH world this run is in, read with the SAME precedence the verb uses (env
    // first, then the stored row) so the branch below matches what the call will do
    // rather than guessing from one of the two places a key can live.
    let env_key = std::env::var("SPECSTREAM_API_KEY")
        .ok()
        .filter(|v| !v.trim().is_empty());
    let stored_key = db
        .search_provider_api_key("specstream")
        .expect("a fresh db answers the key lookup with `None`, not an error")
        .filter(|v| !v.trim().is_empty());

    // THE REAL DOOR: `run`, the `pub(crate)` entry `router.rs`'s `HostToolCall` arm
    // calls, with the frame arguments it passes. Not the verb fn, not a re-built
    // dispatch — a check that re-implemented the arm it is checking could pass with
    // the arm missing.
    let outcome = run(
        &db,
        Some("sess-live"),
        false,
        "specstream_search",
        json!({ "query": "What is the latest stable Rust release version?", "num_results": 3 }),
    )
    .await;

    if env_key.is_none() && stored_key.is_none() {
        // THE NO-KEY WORLD (CI, or a laptop with nothing configured). This is still
        // a check and not a skip: the door must answer the CONFIG refusal, naming
        // both places a key lives, rather than panicking on a `None` or spending a
        // request with no credential.
        let err = outcome.expect_err(
            "with no key in the environment and no stored row the verb refuses — it \
             never answers an unconfigured search with an empty success",
        );
        assert!(
            err.contains("no SpecStream API key"),
            "and the refusal is the CONFIG sentence, so a person with no key knows \
             this run proved the door and not the vendor — got {err}"
        );
        assert!(
            err.contains("Settings") && err.contains("SPECSTREAM_API_KEY"),
            "and it names BOTH places a key can live; got {err}"
        );
        println!(
            "NO KEY IN THIS WORLD — asserted the config refusal instead of a live call:\n  {err}"
        );
        return;
    }

    println!(
        "key source: {} — calling the live vendor (this spends ~$0.005)",
        if env_key.is_some() {
            "SPECSTREAM_API_KEY"
        } else {
            "the stored Settings row"
        }
    );

    // THE LIVE CALL. A transport or vendor failure is a REPORTED failure: the whole
    // point of the case is to find out whether the real envelope parses, so an
    // egress block, a 401 or a 402 must land as a red with the vendor's own words
    // in it and not as a pass.
    let result = outcome.unwrap_or_else(|err| {
        panic!(
            "the live call FAILED — read this as the transport/vendor verdict it is, \
             not as a flake: {err}"
        )
    });

    assert!(
        !result.is_error,
        "a live 2xx is an answer, not an error result"
    );
    let text = text_of(&result);
    assert!(!text.trim().is_empty(), "the transcript row is not empty");
    assert!(
        text.contains("]("),
        "and it carries the `[title](url)` markdown link shape the crate's own \
         `web/tools.rs` produces — a live answer with no link means the sources \
         parsed to nothing or the shape moved; got {text}"
    );

    // ── The frozen `details` vocabulary, against bytes nobody chose ──────────
    let details = result.details.clone().expect("`details` rides the answer");
    let details_json = details.to_string();
    let keys: Vec<String> = {
        let mut k: Vec<String> = details
            .as_object()
            .expect("an object")
            .keys()
            .cloned()
            .collect();
        k.sort();
        k
    };
    assert_eq!(
        keys,
        vec!["provider", "resultCount", "results"],
        "EXACTLY the three frozen producer keys, on live bytes — a fourth is four \
         coordinated edits in `toolDetailsRegistry.test.ts` plus its length pin, and \
         a missing one is a badge that never renders; got {keys:?}"
    );
    assert_eq!(
        details["provider"], "specstream",
        "the badge the transcript row shows — this is the half of the plan's exit \
         condition that names the provider"
    );

    let results = details["results"]
        .as_array()
        .expect("`results` is an array");
    let count = details["resultCount"]
        .as_u64()
        .expect("`resultCount` is a number, not a string");
    assert!(
        count >= 1,
        "a live search for a real question returns at least one source; got {count}"
    );
    assert_eq!(
        count as usize,
        results.len(),
        "`resultCount` AGREES with the array the UI renders — a live vendor that \
         reports a count its `sources` array cannot fill is the case a mock body \
         this file wrote could never show"
    );

    for (i, entry) in results.iter().enumerate() {
        let url = entry["url"].as_str().unwrap_or_default();
        assert!(
            url.starts_with("http"),
            "result {i} has a non-empty `http`-schemed `url` — the link the row \
             renders; got {:?}",
            entry["url"]
        );
        assert!(
            entry["title"]
                .as_str()
                .is_some_and(|t| !t.trim().is_empty()),
            "and result {i} has a non-empty `title` — an empty one renders an \
             anchor with no label; got {:?}",
            entry["title"]
        );
        // Absent is fine (the vendor omitted `published` for 2 of 3 sources in the
        // probe, so it really does omit it); `""` is not — that is an empty date chip.
        if let Some(published) = entry.get("publishedDate") {
            assert!(
                !published.as_str().unwrap_or_default().trim().is_empty(),
                "and `publishedDate` is ABSENT or non-empty, never `\"\"` (the \
                 `SearchResultItem` `.filter` guard, now against a live omission); \
                 got {published}"
            );
        }
    }

    assert!(
        !details_json.contains("responseId"),
        "no `responseId` in `details` — `web/cache.rs`'s `global_cache()` is a \
         `static OnceLock` in the WORKER, so a handle minted HERE can never resolve; \
         got {details_json}"
    );
    assert!(
        !text.contains("responseId"),
        "and none in the text either; got {text}"
    );

    // ── The cost sentence: in the TEXT, never in `details` ───────────────────
    // Asserted PRESENT rather than "present if priced", and that is deliberate: the
    // vendor meters this call (`price_usd: 0.005` in the probe, and the mock case
    // above pins the sentence), so a live answer WITHOUT it is a metering change the
    // transcript row would hide from the user — the same class of surprise as a
    // renamed field, and worth a red for the same reason.
    const COST_HEAD: &str = "This call cost $";
    let cost_line = text
        .lines()
        .find(|line| line.contains(COST_HEAD))
        .unwrap_or_else(|| {
            panic!(
                "the price-derived cost sentence is missing from the text — either the \
                 vendor stopped reporting `price_usd` or the sentence moved, and a \
                 metered verb that stops telling the user what it costs is exactly \
                 what this line exists to catch; got {text}"
            )
        });
    assert!(
        !details_json.contains("metered rate"),
        "and the cost rides the TEXT only — it is not a fourth `details` key; \
         got {details_json}"
    );

    // ── The evidence a person reads (printed, because it changes per run) ────
    let first = &results[0];
    println!("resultCount      = {count}");
    println!(
        "first title      = {}",
        first["title"].as_str().unwrap_or_default()
    );
    println!(
        "first url        = {}",
        first["url"].as_str().unwrap_or_default()
    );
    println!("cost line        = {cost_line}");
    println!(
        "publishedDate    = {:?}",
        first.get("publishedDate").and_then(|v| v.as_str())
    );
    println!("other urls       = {:?}", {
        let rest: Vec<&str> = results
            .iter()
            .skip(1)
            .map(|e| e["url"].as_str().unwrap_or_default())
            .collect();
        rest
    });
    println!(
        "provider badge   = {}",
        details["provider"].as_str().unwrap_or_default()
    );
    println!("text bytes       = {}", text.len());
    println!("LIVE CHECK PASSED: the verb parsed the vendor's real envelope into {count} sources.");
}
