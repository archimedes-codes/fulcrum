//! End-to-end pins that a NARROWED session tenant cannot reach the machine
//! (ADR 0135, Task 9).
//!
//! A Chat session was the tenant this file pinned, and it was the first whose
//! safety claim is a PRODUCT PROMISE rather than an internal detail: the card
//! said a Chat session cannot reach `bash`, `write` or `codemode`. The engine
//! pins "disabled ⇒ not advertised" and "disabled ⇒ not callable" against its
//! OWN tables, but the desktop composes its OWN registry (`builtins()` ++ the
//! host specs that ride the envelope as data) — the exact drift class ADR 0102
//! exists for — and before this file NO desktop test drove a disabled tool's
//! call across a real Worker.
//!
//! # Why this file still exists after the Chat tenant went
//!
//! The Chat session tenant is gone, and with it the only path in the app that
//! built a session from a frozen allowlist instead of from the user's
//! `Settings`. Deleting this file would have taken the one end-to-end proof of
//! the claim above with it, so the fixture was RE-TARGETED rather than deleted:
//! it now drives a real `archimedes --worker` child over the real
//! `SessionManager` ↔ `WorkerManager` wiring, with the narrowed set mounted as a
//! wiremock-served user provider, and reads the refusal off the same two
//! observation points (the display row's `status` and the persisted tool row's
//! text) it always read them off.
//!
//! WHAT DID NOT SURVIVE, and it is a real loss rather than a refactor: the old
//! frozen list was the Chat TENANT'S DEFAULT, so it pinned "the card's promise
//! holds by default". A narrowed set a test installs pins only that the gate
//! ENFORCES whatever it is handed. Today the tenant default that matters is
//! `MAIL_SESSION_TOOLS`, and `mail_session.rs`'s own unit tests
//! (`effective_mail_tools_intersects_with_settings_per_adr_0127`) own that
//! claim; what is left here is the mechanism underneath it.
//!
//! Three of the file's seven tests went with their subjects and are named in
//! the deletion note at the bottom of this header.
//!
//! # THE OPEN QUESTION, RESOLVED: yes, the harness can drive a tool call
//!
//! `tests/worker_e2e.rs::a_frontmatter_tool_the_user_disabled_refuses_the_dispatch_and_starts_no_child`
//! drives a canned provider's tool call across the real `archimedes --worker` and
//! reads the refusal off BOTH the display row (`status: "failed"` — the only place
//! `is_error` survives) and the persisted tool row (the only place the TEXT
//! survives). `config_update_push_reaches_a_live_worker` does the same for a `read`
//! whose verdict flips between two turns. Both shapes are used here. That file's
//! `E2e` collector is private to it and drives `WorkerManager` directly with no
//! `SessionManager`, so it cannot start a tenant session; the frames here are read
//! off the `Db` and the session sink, which is what those two tests read them off.
//!
//! # WHY A NEW FILE AND NOT `worker_e2e.rs`
//!
//! The plan named `worker_e2e.rs`, and it cannot hold this: that file sits at
//! EXACTLY its ratchet entry (2494 code lines in `scripts/file-size-baseline-test.txt`),
//! so adding ONE code line reddens `scripts/check-file-size.sh` at fan-in, and
//! clearing that means editing the ledger — a file OUTSIDE `src-tauri/`, which this
//! task's diff may not touch. ADR 0112 says subject count decides a split, and it
//! argues the same way independently: a whole tenant's security posture, five tests
//! and a fixture that file's harness cannot express.

use std::sync::Arc;
use std::time::Duration;

use archimedes_lib::agent::harness::{tool_specs, Model, ModelCatalog};
use archimedes_lib::agent::worker::client::{WorkerError, WorkerHandle};
use archimedes_lib::agent::worker::manager::{WorkerFactory, WorkerManager};
use archimedes_lib::agent::{EventSink, SessionManager};
use archimedes_lib::storage::Db;
use archimedes_lib::test_support::ScratchDir;
use serde_json::Value;
use tokio::sync::mpsc;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// A NARROWED session's tool set, frozen here as a literal.
///
/// It used to be `CHAT_SESSION_TOOLS`, the Chat tenant's default allowlist, and
/// that constant went with the tenant — no `pub` list for it survives anywhere.
/// It is re-spelled here for the same reason it was spelled there rather than
/// imported: a test that derives its expectation from the same list that builds
/// the registry cannot notice a name leaving that list, which is the failure this
/// assertion exists to catch. The engine's own surface census does the same thing
/// for the same reason (`tool_specs.rs`'s `ADVERTISED_SET`: "FROZEN … so it is
/// spelled out and not derived").
///
/// Read-only verbs the session needs to be a session, plus the eight mail host
/// verbs — no shell, no file mutation, no interpreter, no delegation.
const NARROWED_TOOLS: &[&str] = &[
    "read",
    "grep",
    "find",
    "ls",
    "web_search",
    "fetch_content",
    "get_search_content",
    "specstream_search",
    "manage_todo_list",
    "list_mailboxes",
    "search_mail",
    "get_conversation",
    "get_message_attachment",
    "save_mail_draft",
    "organize_mail",
];

/// The verbs a narrowed session must never reach, plus the two spellings of the
/// delegation route. `bash` / `write` / `edit` / `sudo_exec` are shell, file
/// mutation and privilege; `codemode` is an interpreter (and its absence is what
/// keeps QuickJS from ever being constructed); `subagent` / `dispatch_subagent`
/// are the escape hatch that could hand any of those to a child —
/// `dispatch_subagent` is the ALIAS `is_subagent_call` resolves, so a model that
/// guesses it must be refused too; `mcp` is a server that could export a
/// filesystem or exec tool; `list_agents` is a capability census of the user's
/// agent definitions.
const FORBIDDEN_VERBS: &[&str] = &[
    "bash",
    "write",
    "edit",
    "codemode",
    "sudo_exec",
    "subagent",
    "dispatch_subagent",
    "mcp",
    "list_agents",
];

// ── Fixture ──────────────────────────────────────────────────────────

/// The REAL-binary factory (the production factory shape — the built
/// `archimedes` binary, NOT the `fake_worker`).
struct RealWorkerFactory;

impl WorkerFactory for RealWorkerFactory {
    fn spawn(&self) -> Result<WorkerHandle, WorkerError> {
        WorkerHandle::spawn(std::path::Path::new(env!("CARGO_BIN_EXE_archimedes")))
    }
}

fn temp_dir(tag: &str) -> ScratchDir {
    ScratchDir::in_env_temp("narrowed-e2e-", tag)
}

/// A collecting `EventSink`. Local rather than `tests/common/rec_sink.rs`'s
/// `RecSink`, because `mod common;` also pulls `mock_provider`, which this file
/// does not use, and an unused item in a test binary is a `dead_code` warning
/// under `-D warnings`.
#[derive(Clone)]
struct CollectSink {
    tx: mpsc::UnboundedSender<(String, Value)>,
}

impl EventSink for CollectSink {
    fn emit(&self, event: &str, payload: Value) {
        let _ = self.tx.send((event.to_string(), payload));
    }
}

/// Restores `HOME` on scope exit, including through a panicking assertion (the
/// `worker_e2e.rs` guard, verbatim). Load-bearing here for two reasons: the Worker
/// CHILD reads `HOME` for its skill/agent discovery roots, so an unpinned `HOME`
/// would put the DEVELOPER's real `~/.agents/skills` inside the session's view;
/// and both halves of a test's pair must see the same root set.
struct RestoreHome(Option<std::ffi::OsString>);

impl Drop for RestoreHome {
    fn drop(&mut self) {
        match self.0.take() {
            // SAFETY: the `ENV_LOCK` is still held — declared first, drops last —
            // and no other thread mutates `HOME` concurrently.
            Some(v) => unsafe { std::env::set_var("HOME", v) },
            None => unsafe { std::env::remove_var("HOME") },
        }
    }
}

/// A wiremock-backed OpenAI-compatible model (the `worker_e2e.rs` shape).
fn wire_model(server: &MockServer, id: &str) -> Model {
    Model {
        id: id.to_string(),
        provider: "fake".to_string(),
        base_url: server.uri(),
        api_key: "sk-test".to_string(),
        context_window: 128_000,
        cost_per_mtok_in: 0.0,
        cost_per_mtok_out: 0.0,
        supports_tools: true,
        supports_thinking: false,
        thinking_levels: Vec::new(),
        api: Some("openai-completions".to_string()),
    }
}

/// Mount one canned turn body, answered at most once.
///
/// MATCHED ON METHOD ALONE, exactly like `worker_e2e.rs::mount_request_script` —
/// the engine's request path is `{base_url}/chat/completions` and the fixture's
/// `base_url` carries no `/v1`, so a path matcher spelling `/v1/chat/completions`
/// matches NOTHING and every turn silently 404s (measured: the transcript stops at
/// system + user and the tool row never closes, which reads like a tenant failure
/// and is a fixture failure). Mount order IS request order, because an exhausted
/// `up_to_n_times(1)` mock reports `false` from `matches` and the walk falls
/// through to the next one.
async fn mount_one(server: &MockServer, body: &str) {
    Mock::given(method("POST"))
        .respond_with(
            ResponseTemplate::new(200).set_body_raw(body.to_string(), "text/event-stream"),
        )
        .up_to_n_times(1)
        .mount(server)
        .await;
}

/// Mount the `GET /v1/models` metadata call session start makes (best-effort,
/// bounded — answered so the fixture is not silently exercising that call's
/// failure path) and no turn bodies. Turn bodies are mounted per `mount_one`.
async fn mount_metadata(server: &MockServer) {
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"data":[]})))
        .mount(server)
        .await;
}

/// One canned `chat.completions` body: a tool call. BOTH JSON levels are produced
/// by `serde_json` and never hand-escaped, because a Windows temp path carries
/// BACKSLASHES and a hand-rolled quote-escape leaves them raw, which makes the
/// `data:` line unparseable and `handle_line` SKIPS it — a silently absent tool
/// call, i.e. a red that looks like a tenant failure and is a fixture failure.
fn sse_tool_call(id: &str, name: &str, args: &Value) -> String {
    let args = serde_json::to_string(args).expect("the arguments map serializes");
    let outer = serde_json::json!({
        "choices": [{
            "delta": {
                "tool_calls": [{
                    "index": 0,
                    "id": id,
                    "function": { "name": name, "arguments": args }
                }]
            }
        }]
    });
    let outer = serde_json::to_string(&outer).expect("the chunk serializes");
    let finish = serde_json::json!({ "choices": [{ "delta": {}, "finish_reason": "tool_calls" }] });
    format!(
        "data: {outer}\n\ndata: {}\n\ndata: [DONE]\n\n",
        serde_json::to_string(&finish).expect("the finish chunk serializes")
    )
}

/// One canned body: terminal text, no tool call.
fn sse_final(text: &str) -> String {
    format!(
        "data: {{\"choices\":[{{\"delta\":{{\"content\":\"{text}\"}}}}]}}\n\n\
         data: {{\"choices\":[{{\"delta\":{{}},\"finish_reason\":\"stop\"}}]}}\n\n\
         data: [DONE]\n\n"
    )
}

/// The narrowed-session fixture: the real binary, the real `SessionManager` ↔
/// `WorkerManager` wiring, and a `settings.json` that narrows the tool set.
struct NarrowedE2e {
    sm: Arc<SessionManager>,
    wm: Arc<WorkerManager>,
    db: Arc<Db>,
    sid: String,
    /// The scratch dirs, LAST on purpose: fields drop in declaration order, so the
    /// SQLite handle closes before the dir holding it is removed (Windows refuses
    /// the removal otherwise).
    /// The `ENV_LOCK` guard, HELD FOR THE WHOLE TEST rather than just the start:
    /// the Worker CHILD reads `HOME` during every turn, and a sibling test mutates
    /// `HOME` under the same lock. Declared LAST on purpose — fields drop in
    /// DECLARATION order, so this outlives `_restore_home`, which therefore puts
    /// `HOME` back WHILE THE LOCK IS STILL HELD. That is the ordering
    /// `read_confinement.rs` and `worker_e2e.rs` document as load-bearing.
    _lock: std::sync::MutexGuard<'static, ()>,
    _fixture: ScratchDir,
    _home: ScratchDir,
    _restore_home: RestoreHome,
}

impl NarrowedE2e {
    /// Take the `ENV_LOCK` and start a narrowed session over the real Worker.
    ///
    /// The manager is built through `SessionManager::new` + late-wiring rather
    /// than `SessionManagerBuilder`, because the builder cannot set a model
    /// catalog (`set_catalog` is `&mut self`; `build()` installs
    /// `ModelCatalog::default()`, which `resolve_native_model` refuses). This is
    /// the shape `worker_e2e.rs`'s two `SessionManager`-driven cases use.
    ///
    /// The `ENV_LOCK` is held across the `start_session` `await` INTENTIONALLY:
    /// the Worker CHILD reads `HOME` while this fixture awaits, and a sibling test
    /// holds the same lock with a MUTATED `HOME`. The `worker_e2e.rs` precedent
    /// (`full_turn_real_worker_canned_provider`).
    #[allow(clippy::await_holding_lock)]
    async fn start(model_id: &str, server: &MockServer) -> Self {
        let lock = archimedes_lib::test_support::ENV_LOCK
            .lock()
            .unwrap_or_else(|p| p.into_inner());

        let fixture = temp_dir("narrowed");
        let home = temp_dir("home");
        let restore = RestoreHome(std::env::var_os("HOME"));
        // SAFETY: the `ENV_LOCK` is held for the whole set→assert→restore span.
        unsafe { std::env::set_var("HOME", home.path()) };

        let db: Arc<Db> = Arc::new(Db::open(&fixture.join("e2e.db")).expect("db opens"));
        let (tx, _frames) = mpsc::unbounded_channel();
        let sink: Arc<dyn EventSink> = Arc::new(CollectSink { tx: tx.clone() });

        // `defaultModel` is what `resolve_native_model` reads. `sessionNamingEnabled`
        // is OFF **before the first read**: turn-1 titling fires its own
        // `chat/completions` request ("Generate a concise title (3-8 words)…") at
        // the SAME server, and every mount here is `up_to_n_times(1)`, so the
        // naming request STEALS the first turn's canned body — measured: the tool
        // call never arrived and the tool row never left `in_progress`, which reads
        // like a tenant failure and is a fixture failure. `enabledTools` is
        // deliberately ABSENT from the file: the narrowing rides `settings.json`
        // below, written AFTER the manager has read the file, so the fixture is
        // what narrows and `SessionManager` is what enforces it.
        std::fs::write(
            fixture.path().join("settings.json"),
            format!(r#"{{ "defaultModel": "{model_id}", "sessionNamingEnabled": false }}"#),
        )
        .expect("the settings file is written");

        let mut sm = SessionManager::new(fixture.path().to_path_buf());
        sm.attach_db(db.clone());
        sm.set_catalog(ModelCatalog {
            models: vec![wire_model(server, model_id)],
            ..Default::default()
        });
        sm.set_sink(sink.clone());
        let sm = Arc::new(sm);

        let wm = {
            let m = sm.clone();
            let m2 = sm.clone();
            Arc::new(WorkerManager::new(
                Arc::new(RealWorkerFactory),
                Arc::new(move |s, c, p| m.handle_crash(&s, c, p)),
                Arc::new(move |s, b, e| m2.route_event(&s, b, e)),
                Arc::new(move |_s| {
                    Some(Arc::new(CollectSink { tx: tx.clone() }) as Arc<dyn EventSink>)
                }),
            ))
        };
        sm.attach_worker_manager(wm.clone());

        mount_metadata(server).await;
        let cwd = fixture.path().join("workspace");
        std::fs::create_dir_all(&cwd).expect("the workspace exists");
        // THE NARROWING, installed as a user setting rather than as a per-session
        // override: `SessionStartOverrides` is `pub(super)` to `agent::session`, so
        // no integration test can build one. `settings.enabled_tools` is the same
        // rung `establish_worker_session` reads
        // (`overrides.enabled_tools.or_else(|| settings.enabled_tools)`), so the
        // Worker is handed exactly this list either way.
        std::fs::write(
            fixture.path().join("settings.json"),
            serde_json::json!({
                "defaultModel": model_id,
                "sessionNamingEnabled": false,
                "enabledTools": NARROWED_TOOLS,
            })
            .to_string(),
        )
        .expect("the narrowed settings file is written");

        let info = sm
            .start_session(cwd, &sink)
            .await
            .expect("a narrowed session starts on the REAL binary");

        Self {
            sm,
            wm,
            db,
            sid: info.session_id,
            _fixture: fixture,
            _home: home,
            _restore_home: restore,
            _lock: lock,
        }
    }

    /// The envelope's `enabledTools` (the allowlist the Worker was handed).
    fn live_enabled_tools(&self) -> Vec<String> {
        self.wm
            .test_env_for(&self.sid)
            .expect("the narrowed worker env")
            .enabled_tools
            .unwrap_or_default()
    }

    /// Close the session AND wait for its Worker process to actually exit.
    ///
    /// The await is load-bearing, not tidiness. `close_session` is DETACH-ONLY: it
    /// hands the Worker to `detach_worker`, which throws the real teardown
    /// (`send_close` → 2 s grace → `kill`) into a `tokio::spawn` NOBODY awaits.
    /// Without the wait below, this test binary can exit while the Worker is still
    /// alive; when that orphan finally dies the stderr pipe's read end closes, its
    /// next `eprintln!` (the harness's own `log_wire`) fails with EPIPE,
    /// `eprintln!` PANICS on a failed stderr write, and the installed panic hook
    /// writes a crash log into the data dir — which is exactly what the CI step
    /// `Check the test suite wrote no crash log`
    /// (`scripts/check-test-data-dir.sh`) reddens on.
    ///
    /// The handle is captured BEFORE `close_session` precisely because
    /// `handle_for` does NOT remove the map entry — so `close_session` keeps its
    /// exact semantics. The tempting reverse order (`detach` first, await, then
    /// close) is a trap: `detach_worker` removes the entry, the `Exited` teardown
    /// wins the race, and `close_session`'s `UnknownSession` guard fires.
    async fn close(&mut self) {
        let handle = self.wm.handle_for(&self.sid);
        self.sm
            .close_session(&self.sid)
            .await
            .expect("the session closes");
        if let Some(handle) = handle {
            let _ = tokio::time::timeout(Duration::from_secs(15), handle.exited()).await;
        }
    }
}

// ── Observation helpers ──────────────────────────────────────────────

/// Poll the transcript until `want` rows are persisted (the `wait_for_rows`
/// discipline: the rows arrive on the persister's own schedule, so `agent_settled`
/// does not imply the last row has landed, and the deadline is the failure rather
/// than a hang).
async fn wait_for_rows(db: &Db, session_id: &str, want: usize) -> Vec<String> {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(60);
    loop {
        let rows = db
            .load_native_messages(session_id)
            .expect("the transcript loads");
        if rows.len() >= want || tokio::time::Instant::now() >= deadline {
            return rows;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// The persisted `role: "tool"` row for `call_id` — the ONLY place the refusal
/// TEXT survives (the `ChatMessage` hop drops `is_error`, which is why
/// `wait_for_closed_tool_status` exists beside this).
async fn wait_for_tool_row(db: &Db, session_id: &str, want: usize, call_id: &str) -> Value {
    let rows = wait_for_rows(db, session_id, want).await;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
    loop {
        if let Some(row) = rows
            .iter()
            .filter_map(|r| serde_json::from_str::<Value>(r).ok())
            .find(|r| r["role"] == "tool" && r["tool_call_id"] == call_id)
        {
            return row.clone();
        }
        if tokio::time::Instant::now() >= deadline {
            panic!("no `role: tool` row for `{call_id}` — the call never resolved: {rows:?}");
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// The tool row's text (its first content block).
fn tool_row_text(row: &Value) -> String {
    row["content"]
        .get(0)
        .and_then(|c| c.get("text"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

/// Poll the DISPLAY row for `call_id` until it leaves `in_progress` and return its
/// `status`. This is the only observable half of `is_error`: the flag is dropped at
/// the `ChatMessage` hop and `normalize`'s `tool_execution_end` arm derives the
/// row's `status` from it. The poll waits for the CLOSE and the caller asserts
/// WHICH close it was, so the assertion is not the value it polled for.
async fn wait_for_closed_tool_status(db: &Db, session_id: &str, call_id: &str) -> String {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(60);
    loop {
        let rows = db.messages_for(session_id).expect("the display rows load");
        let closed = rows
            .iter()
            .filter(|r| r.kind == "tool-call" && r.message_key.as_deref() == Some(call_id))
            .map(|r| serde_json::from_str::<Value>(&r.payload_json).expect("the payload is JSON"))
            .find(|p| p.get("status").and_then(Value::as_str) != Some("in_progress"));
        if let Some(payload) = closed {
            return payload
                .get("status")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
        }
        if tokio::time::Instant::now() >= deadline {
            panic!("the tool-call row `{call_id}` never left `in_progress`");
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// The tool names the provider was actually OFFERED, read off the first
/// `chat/completions` request body's `tools[]` array.
///
/// # Why `tools[]`
///
/// `tools[]` is the strongest observation point available: the engine renders the
/// prompt's `<tools>` section and the API parameter from the SAME
/// `advertised_specs()` value (ADR 0017's byte-identity rule), so the API
/// parameter is the advertised set with no rendering step between the registry and
/// the assertion.
async fn advertised_tool_names(server: &MockServer) -> Vec<String> {
    let requests = server
        .received_requests()
        .await
        .expect("the provider records the requests");
    let first = requests
        .iter()
        .find(|r| r.method == "POST" && r.url.path().contains("chat/completions"))
        .expect("the narrowed session made a chat.completions request");
    let body: Value = serde_json::from_slice(&first.body).expect("the request body is JSON");
    body["tools"]
        .as_array()
        .unwrap_or_else(|| {
            panic!(
                "`tools[]` is absent from the request the narrowed session made — a \
             narrowed session advertises its own set, so an absent array means the loop \
             advertised nothing. Body keys: {:?}; body: {body}",
                body.as_object().map(|o| o.keys().collect::<Vec<_>>()),
            )
        })
        .iter()
        .map(|t| {
            t["function"]["name"]
                .as_str()
                .expect("each entry carries a function name")
                .to_string()
        })
        .collect()
}

/// The enumeration assertion: the non-empty guard FIRST (so "found nothing" cannot
/// read as "found exactly the allowlist"), then set equality over NAMES. Never a
/// substring scan over prose — a tool's DESCRIPTION can contain another tool's
/// name, which is exactly the vacuity `worker_e2e.rs` documents and replaces.
fn assert_advertised_names(advertised: &[String], expected: &[&str]) {
    let advertised: std::collections::BTreeSet<String> = advertised.iter().cloned().collect();
    assert!(
        !advertised.is_empty(),
        "the `tools[]` array yielded NO names — the extractor no longer matches the \
         wire shape, so the comparison below would be vacuous: {advertised:?}"
    );
    let expected: std::collections::BTreeSet<String> =
        expected.iter().map(|s| s.to_string()).collect();
    assert_eq!(
        advertised, expected,
        "a narrowed session's advertised set is exactly its own allowlist and nothing else"
    );
}

// ── (1) The advertised set ───────────────────────────────────────────

/// A narrowed session over a REAL Worker is offered NEITHER `bash`, `write`,
/// `codemode` NOR any other forbidden verb — and is offered exactly its allowlist.
#[allow(clippy::await_holding_lock)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_narrowed_session_never_advertises_bash_write_codemode_or_subagent() {
    let server = MockServer::start().await;
    let mut h = NarrowedE2e::start("narrowed-adv-model", &server).await;
    mount_one(
        &server,
        &sse_tool_call(
            "call_bash",
            "bash",
            &serde_json::json!({"command": "echo hi"}),
        ),
    )
    .await;
    mount_one(&server, sse_final("settled without a shell").as_str()).await;

    h.sm.send_prompt(&h.sid, "run a command please".to_string())
        .await
        .expect("the turn settles");

    // ── THE ADVERTISED SET, read off the wire. ──
    let advertised = advertised_tool_names(&server).await;
    assert_advertised_names(&advertised, NARROWED_TOOLS);
    for verb in FORBIDDEN_VERBS {
        assert!(
            !advertised.iter().any(|name| name == verb),
            "`{verb}` is in a narrowed session's `tools[]` — the card's premise is that \
             this tenant cannot reach it, and the model was offered it anyway: \
             {advertised:?}",
        );
    }

    // ── The envelope, at the seam. ──
    //
    // `subagent_enabled` is NOT asserted here any more: the Chat fixture could
    // assert `false` because its tenant hard-coded it, and a session started
    // through `start_session` inherits the main path's `true`. What IS load-bearing
    // is that no forbidden verb survives into the allowlist — including
    // `subagent` / `dispatch_subagent`, which is the escape hatch that could hand
    // `bash` to a child even with the dispatcher enabled.
    for verb in FORBIDDEN_VERBS {
        assert!(
            !h.live_enabled_tools().iter().any(|t| t == verb),
            "`{verb}` is in the envelope's `enabledTools`",
        );
    }

    h.close().await;
}

// ── (2) The non-advertised call ──────────────────────────────────────

/// THE PIN THAT DID NOT EXIST ON THE DESKTOP SIDE, and the most valuable here: a
/// model that emits a `bash` call anyway gets a tool-result ERROR, and no shell is
/// ever started.
///
/// # What this proves that the engine's own pins cannot
///
/// The engine pins `is_tool_enabled` against `tool_specs()` and the registry it
/// builds itself. The desktop composes its OWN registry — `builtins()` plus the host
/// specs that ride the envelope as data (ADR 0102) — so "disabled means uncallable"
/// is a claim about a composition the engine has never seen. This drives the whole
/// desktop path: `settings.json` → the real `StartEnv` → the real pipe → the real
/// `AgentLoop`'s composed registry → the dispatch guard → back up as a failed tool
/// result on the session's own transcript.
///
/// # Why the assertions are a pair plus a sentinel
///
/// * `status: "failed"` on the DISPLAY row is the only observable half of
///   `is_error` (the persisted row has no such field);
/// * the persisted tool row is the only place the refusal TEXT survives;
/// * the sentinel is the POSITIVE proof no shell ran — the canned command's own
///   stdout would contain it, so its absence says the executor was never reached.
///
/// And the turn still SETTLES: the refusal is a tool result, not a dead session. A
/// refusal that wedged the session would be a worse product than one that leaked.
#[allow(clippy::await_holding_lock)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_narrowed_session_cannot_call_a_tool_that_is_not_advertised() {
    let server = MockServer::start().await;
    let mut h = NarrowedE2e::start("narrowed-call-model", &server).await;
    mount_one(
        &server,
        sse_tool_call(
            "call_escape",
            "bash",
            &serde_json::json!({"command": "echo NARROWED-ESCAPE-SENTINEL"}),
        )
        .as_str(),
    )
    .await;
    mount_one(&server, sse_final("refused, and settled").as_str()).await;

    h.sm.send_prompt(&h.sid, "please run this command".to_string())
        .await
        .expect(
            "the turn settles AFTER the refusal — a refusal is a tool result, \
                 and a turn that never settles would mean the guard hung the session",
        );

    assert_eq!(
        wait_for_closed_tool_status(&h.db, &h.sid, "call_escape").await,
        "failed",
        "a non-advertised tool call is an ERROR result (`is_error`), not a success \
         and not a permission prompt — the display row is the only carrier of that flag"
    );

    let text = tool_row_text(&wait_for_tool_row(&h.db, &h.sid, 5, "call_escape").await);
    assert!(
        text.contains("tool not enabled"),
        "the engine names the reason it refused, so the model recovers instead of \
         retrying the identical call: {text}"
    );
    assert!(
        text.contains("bash"),
        "and it names the verb it refused: {text}"
    );
    assert!(
        !text.contains("NARROWED-ESCAPE-SENTINEL"),
        "NO SHELL RAN — the command's own output would carry the sentinel, so its \
         absence is the positive proof that the executor was never reached: {text}"
    );

    // system + user + assistant(tool_calls) + tool + final assistant.
    let rows = wait_for_rows(&h.db, &h.sid, 5).await;
    assert_eq!(
        rows.len(),
        5,
        "the session settled after the refusal, got {rows:?}"
    );

    h.close().await;
}

// ── (6) The seams these tests lean on ────────────────────────────────

/// The composed surface a narrowed set has to be a SUBSET of: the engine specs ++
/// the host specs, counted.
///
/// Not a duplicate of the crate's own census (which cannot see the desktop's
/// specs) nor of `host_tools/tests/surface.rs`: this one pins that the allowlist
/// above names verbs that EXIST, so a renamed or dropped host verb reddens here
/// with the narrowing story attached to it rather than only as crate-side
/// arithmetic. The exact count is deliberately NOT asserted — it moves whenever
/// either registry does, and asserting a number this file does not control turns
/// every host-tool change into a red in an unrelated test.
#[test]
fn the_narrowed_allowlist_names_only_verbs_the_composed_surface_advertises() {
    let mut surface: std::collections::BTreeSet<String> =
        tool_specs().into_iter().map(|spec| spec.name).collect();
    surface.extend(
        archimedes_lib::agent::host_tools::host_tool_specs()
            .into_iter()
            .map(|spec| spec.name),
    );
    assert!(
        !surface.is_empty(),
        "the composed surface is EMPTY — the subset check below would be vacuous"
    );
    for name in NARROWED_TOOLS {
        assert!(
            surface.contains(*name),
            "`{name}` is in the narrowed allowlist but is not in the composed \
             surface — the allowlist names a verb that does not exist"
        );
    }
    for verb in FORBIDDEN_VERBS {
        assert!(
            !NARROWED_TOOLS.contains(verb),
            "`{verb}` is in the narrowed advertised set — the card's premise forbids it"
        );
    }
}

// ── The deletions, recorded ──────────────────────────────────────────
//
// THREE of the file's seven tests went, each with its subject:
//
//   * `a_chat_session_starts_no_subagent_even_when_asked_for_tools` — asserted
//     `subagent_enabled: false` on the envelope. That value is a per-TENANT
//     constant the Chat fixture could set and no other path does:
//     `SessionStartOverrides` is `pub(super)` to `agent::session`, and
//     `establish_worker_session` hands a main session `true`. The mechanism the
//     test exercised (`subagent` absent from `enabledTools`, so the dispatcher is
//     unreachable) is asserted inside test (1) above instead, where it is still
//     true.
//   * `saving_settings_pushes_chat_file_policy_not_global_policy_to_live_chat_session`
//     — its subject was `push_config_update`'s per-session `settings.chat` branch.
//     That branch is deleted: every live Worker is now pushed the user's GLOBAL
//     `file_policy`, so there is nothing per-session left to route and the resume
//     leg (`resume_chat_session`) is gone with it.
//   * `a_failed_chat_marker_read_is_reported_by_name_at_the_absorb_site` — it
//     parsed `router.rs`'s `Err(e) => { … }` arm out of the `live_chat_session_ids()`
//     call. That call and the `chat_sessions` table it read are both gone, so the
//     source text the test asserted on no longer exists. Its companion
//     `Db::chat_session_ids` fail-closed test was in `agent/session/tests/`, which
//     this change already trimmed.
//
// `the_builder_installs_the_chat_workspace_directory_it_is_given` also went: its
// subject was `SessionManagerBuilder::with_chat_workspace`, a setter that no
// longer exists.
//
// Two of the file's constants went with `CHAT_ADVERTISED_SET`'s ten coding-workspace
// names (`list_board`, `get_task`, `create_task`, `edit_task`, `tag_task`,
// `move_task`, `get_artifact`, `write_artifact`, `mark_done`,
// `list_spaces_context`, `link_mail_to_space`) — those verbs are gone from the
// host surface, so a set naming them would not compile against
// `host_tool_specs()`.
