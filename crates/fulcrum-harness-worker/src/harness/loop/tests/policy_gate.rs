use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;

use serde_json::{json, Value};
use tokio::sync::{mpsc, watch};
use tokio_util::sync::CancellationToken;

use super::super::*;
use super::support::*;
use crate::harness::provider::{FinishReason, Provider, ProviderEvent, ToolCall};
use crate::harness::retry::RetryPolicy;
use fulcrum_harness_coding::permission::PermissionOutcome;
use fulcrum_harness_coding::policy::Decision;
use fulcrum_harness_coding::trust::StaticTrustSource;
use fulcrum_harness_core::events::{EventSink, RpcEvent};

// ── (ADR 0030 Task 3) the file-access policy gate ───────────────────

/// `handle_prompt` under a hard bound. Every policy test uses it: a
/// gate that regressed into prompting on a turn nobody answers would
/// otherwise hang the suite until the test harness timeout (a FAIL
/// pointing at the gate is the point — not a stall).
async fn bounded_prompt(loop_: &mut AgentLoop, text: &str) {
    tokio::time::timeout(
        Duration::from_secs(30),
        loop_.handle_prompt(&text_prompt(text)),
    )
    .await
    .unwrap_or_else(|_| {
        panic!("the turn never settled — a prompt nobody answered, or a tool that hung")
    });
}

/// The `settings.json` shape the policy tests pin (the wire key is
/// `filePolicy` — the same one the Settings UI writes). No rules (the
/// three-direction shape) — the rule pins use [`policy_settings_with_rules`].
fn policy_settings(reads: &str, writes: &str, shell: &str) -> String {
    format!(
        r#"{{ "filePolicy": {{ "reads": "{reads}", "writes": "{writes}", "shell": "{shell}" }} }}"#
    )
}

/// The same shape PLUS a `"rules"` array (`rules` is raw JSON — a list of
/// `{path, direction, decision}` objects, the wire shape `AccessRule` defines:
/// `direction` camelCase, `decision` lowercase). (T03) This is the seam every
/// rule-row pin drives through, because with `default_rules()` EMPTY a refusal
/// needs a rule the USER wrote.
fn policy_settings_with_rules(reads: &str, writes: &str, shell: &str, rules: &str) -> String {
    format!(
        r#"{{ "filePolicy": {{ "reads": "{reads}", "writes": "{writes}", "shell": "{shell}", "rules": {rules} }} }}"#
    )
}

/// One `deny` rule on `path` (the direction the write pins need).
fn deny_rule(path: &str) -> String {
    format!(r#"[{{ "path": "{path}", "direction": "write", "decision": "deny" }}]"#)
}

/// One `allow` rule on `path`.
fn allow_rule(path: &str) -> String {
    format!(r#"[{{ "path": "{path}", "direction": "write", "decision": "allow" }}]"#)
}

/// A fixture's settings document, parsed into the FIVE fields the loop actually
/// receives — the same five `StartEnv` / `DesktopConfig` carry, and the same five
/// `AgentLoop::set_desktop_config` takes. `camelCase` maps each snake_case field
/// to the wire spelling the former `Settings` used (`filePolicy`, `agentOverrides`,
/// `mcpServers`, …) — the same attribute the deleted type carried.
///
/// This is the shape the former full-`Settings` parse provided for
/// these fixtures. It stays fixture-local and `pub(super)` (so
/// `param_rejection.rs` can reuse it). What it guarantees, stated exactly: a
/// MALFORMED value fails the `.expect(...)` loudly — the improvement over
/// the old disk path, whose unreadable-file case degraded SILENTLY into an
/// all-`Allow` policy rather than erroring. A RENAMED key does NOT redden:
/// `#[serde(default)]` plus the
/// deliberate absence of `deny_unknown_fields` means serde ignores the unknown key
/// and defaults the field, silently — exactly as the former full-`Settings` parse
/// did, so this is parity and not a loss. Where a rename really does get caught
/// it is caught BEHAVIOURALLY: a defaulted all-`Allow` `filePolicy` makes turn 1
/// stop prompting, and the live-reload pin
/// `a_settings_edit_between_prompts_changes_the_next_turns_gating` asserts that turn 1 prompts.
/// `camelCase` + `#[serde(default)]` per field reproduces the former `Settings`'
/// acceptance EXACTLY — no `deny_unknown_fields`, because the former type did not
/// have it and a fixture document's meaning must not shift with the parser.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct PackagedFixture {
    #[serde(default)]
    pub file_policy: fulcrum_harness_coding::policy::FilePolicy,
    #[serde(default)]
    pub web: fulcrum_harness_web::config::WebSettings,
    #[serde(default)]
    pub agent_overrides:
        std::collections::HashMap<String, fulcrum_harness_core::config_types::AgentOverrideFields>,
    #[serde(default)]
    pub providers: Vec<fulcrum_harness_core::config_types::ProviderConfig>,
    #[serde(default)]
    pub mcp_servers: std::collections::HashMap<String, Value>,
}

/// The policy-gate fixture: an `AgentLoop` whose PACKAGED policy comes from
/// the given policy JSON (`None` = no packaged config at all — the
/// no-settings-layer case), on a fresh `space_cwd`, with a RECORDING sink (the
/// `TestSink` cannot see `permission-request`) and `trust: None` (untrusted —
/// fail-closed, so an `Ask` really prompts).
///
/// (Fulcrum T3) The JSON is PARSED IN-PROCESS and handed to the loop through
/// [`AgentLoop::set_desktop_config`]. It used to be written to
/// `config_dir/settings.json` and read back by the loop on every turn — and
/// the loop cannot read it any more, because the Worker process no longer
/// opens desktop config (the prerequisite for the `fulcrum-harness` crate split).
///
/// Parsing rather than hand-building the `FilePolicy` keeps the fixture's
/// vocabulary the REAL WIRE DOCUMENT (the same `filePolicy` block the Settings
/// UI writes), so a renamed wire key reddens here exactly as it reddened under
/// the disk read. This is the SUPERVISOR's job in the fixture's clothing: in
/// production `load_settings` parses that document and the Supervisor packages
/// the result onto the `start` envelope; here the parse is the same serde call
/// and the packaging is the setter.
///
/// The parsed document rides out as the tuple's third element for a test that
/// wants to know what the loop STARTED with (the live-reload pins push a
/// change over it); every other caller binds it to `_`.
///
/// #96: the `space_cwd` scratch guard is the FIRST element (it is a
/// production `PathBuf` field on `AgentLoop` and cannot live in the loop),
/// so the caller owns it. First, because destructured locals drop in
/// REVERSE declaration order: guard-first means the `Db` — a live SQLite
/// file inside that dir — closes before `remove_dir_all` runs.
///
/// The caller pins `$HOME` FIRST (the `RestoreHome` + `env_lock`
/// pattern) so `AgentLoop::new`'s `read_roots` / `protected_dirs` see an
/// empty scratch home: the read boundary is then EXACTLY the `cwd` and
/// the deny-list is whatever the test created, never whatever happens to
/// be in the developer's real `~/.agents`.
pub(super) fn build_policy_loop(
    provider: Box<dyn Provider>,
    events: mpsc::UnboundedSender<RpcEvent>,
    sink: Arc<dyn EventSink>,
    settings: Option<&str>,
) -> (
    fulcrum_harness_core::test_support::ScratchDir,
    AgentLoop,
    Option<PackagedFixture>,
) {
    // The same document `load_settings` would have parsed. A body this fixture
    // writes is always a VALID partial document (every field is
    // `#[serde(default)]`), so a parse failure here is the fixture's bug —
    // loud, rather than the silent all-`Allow` degradation the disk version
    // would have produced from an unreadable file.
    let parsed = settings.map(|json| {
        serde_json::from_str::<PackagedFixture>(json)
            .expect("the fixture's settings document parses")
    });
    // `_cfg_space` is MOVED OUT into the return tuple below: dropping it
    // here would remove the loop's `space_cwd` while the caller still
    // asserts against it.
    let (_cfg_space, mut loop_, _db) = build_loop_with_db(
        provider,
        events,
        Arc::new(StdMutex::new(CancellationToken::new())),
        watch::channel(0u64).0,
        RetryPolicy::new_with(5, Duration::from_millis(1)),
        vec![fake_model("m1")],
        // No settings dir: there is nothing left for the loop to read.
        None,
    );
    // Swap the `TestSink` for the recording one (the field is `pub`).
    loop_.sink = sink;
    // THE packaging hop — the twin of `worker/core.rs`'s
    // `default_build_loop` handing the envelope's five to a fresh loop. Only
    // when there IS a document: `settings: None` must leave the loop on its
    // `None` packaged fields (the layer that cannot speak), not install an
    // all-default one, because those two states are the distinction T3 keeps.
    if let Some(s) = parsed.as_ref() {
        loop_.set_desktop_config(
            Some(s.file_policy.clone()),
            Some(s.web.clone()),
            Some(s.agent_overrides.clone()),
            s.providers.clone(),
            s.mcp_servers.clone(),
        );
    }
    (_cfg_space, loop_, parsed)
}

/// The tool call the policy tests share: a `read` of `path`.
fn read_call(id: &str, path: &str) -> ToolCall {
    ToolCall {
        id: id.to_string(),
        name: "read".to_string(),
        arguments: json!({ "path": path }),
        defect: None,
    }
}

/// Await the loop's pending-permission entry and answer it (the mock
/// handle-free waiter — the `tests/harness_loop.rs` pattern, the
/// `pending` map being a `pub` field). Spawned BEFORE the prompt so a gate
/// that must NOT prompt can never hang the test.
///
/// `value` is the option's payload (`path` for `allow-directory` — the
/// frontend copies the emitted value back verbatim, so the guard pins pass the
/// string they read out of the recorded `permission-request`, NEVER a
/// fabricated one). The boundary clicks (`allow` / `trust-space`) pass `None`.
pub(super) async fn answer_permission(
    pending: PendingPermissions,
    session: &str,
    option: &str,
    value: Option<String>,
) {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    loop {
        let mut map = pending.lock().await;
        if let Some(key) = map
            .keys()
            .find(|k| k.starts_with(&format!("{session}/")))
            .cloned()
        {
            let sender = map.remove(&key).expect("the entry is in the map");
            let _ = sender.send(PermissionOutcome::Selected {
                option_id: option.to_string(),
                value,
            });
            return;
        }
        drop(map);
        if tokio::time::Instant::now() >= deadline {
            return; // the test asserts no prompt arrived
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

/// The `$HOME` pin every guard/rule test needs FIRST (so `AgentLoop::new`'s
/// `protected_dirs()` snapshot describes the scratch home, not the developer's
/// real `~/.agents`). Returns the lock, the restore guard, and the scratch home
/// — bind ALL THREE to non-underscore names so they live to the end of the
/// test (an `_`-prefixed binding drops immediately, releasing the lock and
/// skipping the restore).
///
/// `.pi/agent` is created so a write into `.pi/agent/agents` (which is NOT
/// created — the not-yet-existing shape the guard exists for) resolves to a
/// CANONICAL nearest-existing ancestor rather than a raw peel: the loud pin and
/// the `~` seam pin both assert on the emitted ancestor's spelling.
fn pin_guard_home(tag: &str) -> (std::sync::MutexGuard<'static, ()>, RestoreHome, Tmp) {
    let lock = fulcrum_harness_core::test_support::env_lock();
    let home = Tmp::new(tag);
    std::fs::create_dir_all(home.path().join(".pi/agent")).unwrap();
    let original = std::env::var_os("HOME");
    // SAFETY: the `ENV_LOCK` is held for the whole set→assert→restore span;
    // no other thread mutates HOME concurrently.
    unsafe { std::env::set_var("HOME", home.path()) };
    (lock, RestoreHome(original), home)
}

/// The scripted two-turn script every guard pin uses: turn 1 is the `write`
/// tool call, turn 2 the terminal text (`ScriptedProvider` repeats its LAST
/// entry, so the terminal entry must be last).
fn write_scripts(path: &str, content: &str) -> Vec<Option<Vec<ProviderEvent>>> {
    vec![
        Some(vec![
            ProviderEvent::ToolCall(ToolCall {
                id: "t1".to_string(),
                name: "write".to_string(),
                arguments: json!({ "path": path, "content": content }),
                defect: None,
            }),
            ProviderEvent::Done(FinishReason::ToolCalls),
        ]),
        Some(vec![
            ProviderEvent::TextDelta("done".to_string()),
            ProviderEvent::Done(FinishReason::Stop),
        ]),
    ]
}

/// The script for a `read` of `path` (the read-not-ask pin).
fn read_scripts(path: &str) -> Vec<Option<Vec<ProviderEvent>>> {
    vec![
        Some(vec![
            ProviderEvent::ToolCall(read_call("t1", path)),
            ProviderEvent::Done(FinishReason::ToolCalls),
        ]),
        Some(vec![
            ProviderEvent::TextDelta("done".to_string()),
            ProviderEvent::Done(FinishReason::Stop),
        ]),
    ]
}

/// Mark the loop's own Space trusted (the existing
/// `a_trusted_space_suppresses_the_prompt_the_policy_would_raise` pattern), with
/// the swap done BEFORE the first prompt so the very first verdict sees it.
///
/// (T5/S5b) RE-POINTED, not relocated. This used to mint a `trust.db` under the
/// scratch home, `upsert_space` + `set_space_trusted` into it, and wrap it in
/// `SqliteTrustSource` — three desktop calls whose ONLY purpose was to make a
/// `TrustSource` answer `true`. What every test below asserts is the GATE's
/// consumption of that answer (`Decision::Allow` where the policy says `Ask`,
/// and no `permission-request` emitted), and the gate talks to the crate's
/// `TrustSource` trait — so the fixture now injects the crate's own
/// `StaticTrustSource(true)`, which is the same answer through the same seam and
/// is what the Worker already ships.
///
/// What the swap does NOT cover, and where it lives instead: that
/// `SqliteTrustSource::is_trusted` reads the `spaces.trusted` column, and the
/// fail-closed-on-canonicalise-failure arm. Both are pinned DESKTOP-side, where
/// the `Db` is — `src-tauri/tests/fulcrum_seams.rs::
/// sqlite_trust_source_reads_the_space_flag` (S5a relocated it) and
/// `src-tauri/tests/permission_gate_db.rs` (the `Db`-backed gate half, S5a
/// again). `home` stays a parameter because the CALLER still needs the scratch
/// home for `$HOME`; the fixture itself no longer writes into it.
fn trust_the_space(loop_: &mut AgentLoop, _home: &std::path::Path) {
    loop_.trust = Some(Arc::new(StaticTrustSource::new(true)));
}

/// The `permission-request` frames a sink recorded.
fn permission_requests(events: &[(String, Value)]) -> Vec<Value> {
    events
        .iter()
        .filter(|(name, _)| name == "permission-request")
        .map(|(_, p)| p.clone())
        .collect()
}

/// Drain every event the turn emitted and return the
/// `tool_execution_end` results keyed by tool-call id (a turn may batch
/// several calls, so ONE drain collects them all — draining per id would
/// consume the later calls' events while looking for an earlier one).
fn tool_ends(events: &mut mpsc::UnboundedReceiver<RpcEvent>) -> HashMap<String, (Value, bool)> {
    let mut out = HashMap::new();
    while let Ok(ev) = events.try_recv() {
        if let RpcEvent::tool_execution_end {
            tool_call_id,
            result,
            is_error,
            ..
        } = ev
        {
            out.insert(tool_call_id, (result, is_error));
        }
    }
    out
}

/// (ADR 0030) `reads: Ask` + an out-of-boundary `read` on an UNTRUSTED
/// Space: a `permission-request` naming THE PATH (not a JSON blob), and
/// after the user allows, the read really lands.
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn ask_beyond_the_boundary_prompts_naming_the_path_then_runs() {
    let home = Tmp::new("ask-home");
    let _lock = fulcrum_harness_core::test_support::env_lock();
    let original = std::env::var_os("HOME");
    let _restore = RestoreHome(original.clone());
    // SAFETY: the `ENV_LOCK` is held for the whole set→assert→restore
    // span; no other thread mutates HOME concurrently.
    unsafe { std::env::set_var("HOME", home.path()) };

    let outside = Tmp::new("ask-outside");
    std::fs::write(outside.path().join("secret.txt"), "OUTSIDE-CONTENT").unwrap();
    let path = outside.path().join("secret.txt");
    let (provider, _calls) = ScriptedProvider::new(vec![
        Some(vec![
            ProviderEvent::ToolCall(read_call("t1", &path.display().to_string())),
            ProviderEvent::Done(FinishReason::ToolCalls),
        ]),
        Some(vec![
            ProviderEvent::TextDelta("done".to_string()),
            ProviderEvent::Done(FinishReason::Stop),
        ]),
    ]);
    let (events_tx, mut events_rx) = mpsc::unbounded_channel();
    let sink_events = Arc::new(StdMutex::new(Vec::<(String, Value)>::new()));
    let (_space, mut loop_, _cfg) = build_policy_loop(
        Box::new(provider),
        events_tx,
        Arc::new(RecordingSink {
            events: sink_events.clone(),
        }),
        Some(&policy_settings("ask", "ask", "ask")),
    );
    let pending = loop_.pending_permissions.clone();
    let answer = tokio::spawn(answer_permission(pending, "s1", "allow", None));
    bounded_prompt(&mut loop_, "go").await;
    answer.await.unwrap();

    let prompts = permission_requests(&sink_events.lock().unwrap());
    assert_eq!(prompts.len(), 1, "exactly one prompt, got {prompts:?}");
    assert_eq!(prompts[0]["requestId"], "t1");
    assert_eq!(
        prompts[0]["request"]["toolCall"]["title"],
        format!("read {}", path.display()),
        "the prompt names the path in plain form"
    );
    let ends = tool_ends(&mut events_rx);
    let (result, is_error) = ends.get("t1").expect("the read dispatched").clone();
    assert!(!is_error, "the allowed read succeeded: {result:?}");
    assert_eq!(result["content"][0]["text"], "OUTSIDE-CONTENT");
}

/// (ADR 0030) `reads: Sandboxed` + an out-of-boundary `read`: a
/// tool-result error worded like the executor's own rejection, and NO
/// `permission-request` (a Deny never reaches the UI — Trust included:
/// this loop is untrusted, and the trusted case is the sibling test).
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn sandboxed_beyond_the_boundary_errors_with_no_prompt() {
    let home = Tmp::new("deny-home");
    let _lock = fulcrum_harness_core::test_support::env_lock();
    let original = std::env::var_os("HOME");
    let _restore = RestoreHome(original.clone());
    // SAFETY: as above.
    unsafe { std::env::set_var("HOME", home.path()) };

    let outside = Tmp::new("deny-outside");
    std::fs::write(outside.path().join("secret.txt"), "OUTSIDE-CONTENT").unwrap();
    let path = outside.path().join("secret.txt");
    let (provider, _calls) = ScriptedProvider::new(vec![
        Some(vec![
            ProviderEvent::ToolCall(read_call("t1", &path.display().to_string())),
            ProviderEvent::Done(FinishReason::ToolCalls),
        ]),
        Some(vec![
            ProviderEvent::TextDelta("done".to_string()),
            ProviderEvent::Done(FinishReason::Stop),
        ]),
    ]);
    let (events_tx, mut events_rx) = mpsc::unbounded_channel();
    let sink_events = Arc::new(StdMutex::new(Vec::<(String, Value)>::new()));
    let (_space, mut loop_, _cfg) = build_policy_loop(
        Box::new(provider),
        events_tx,
        Arc::new(RecordingSink {
            events: sink_events.clone(),
        }),
        Some(&policy_settings("sandboxed", "sandboxed", "allow")),
    );
    bounded_prompt(&mut loop_, "go").await;

    assert!(
        permission_requests(&sink_events.lock().unwrap()).is_empty(),
        "a Deny emits no permission-request"
    );
    assert!(
        loop_.pending_permissions.try_lock().unwrap().is_empty(),
        "and registers no oneshot"
    );
    let ends = tool_ends(&mut events_rx);
    let (result, is_error) = ends.get("t1").expect("a tool result").clone();
    assert!(is_error, "the denied read is an error");
    let text = result["content"][0]["text"].as_str().unwrap().to_string();
    assert_eq!(
        text,
        format!(
            "read: path escapes the session sandbox: {}",
            path.canonicalize().unwrap().display()
        ),
        "worded EXACTLY like the executor's rejection, so the model cannot tell which layer said no"
    );
}

/// (ADR 0030, Deviation 2 — the intended widening) the DEFAULT policy
/// (all `Allow`, and the no-`config_dir` case that behaves the same):
/// an out-of-boundary `read` AND an out-of-boundary `write` both
/// dispatch silently — no prompt, no error — and the write LANDS. This
/// is the behavior the feature deliberately widens (pre-feature a write
/// prompted); it is asserted as the widening, so a regression that
/// re-tightens the default reddens it.
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn the_default_policy_reads_and_writes_beyond_the_boundary_in_silence() {
    let home = Tmp::new("allow-home");
    let _lock = fulcrum_harness_core::test_support::env_lock();
    let original = std::env::var_os("HOME");
    let _restore = RestoreHome(original.clone());
    // SAFETY: as above.
    unsafe { std::env::set_var("HOME", home.path()) };

    let outside = Tmp::new("allow-outside");
    std::fs::write(outside.path().join("secret.txt"), "OUTSIDE-CONTENT").unwrap();
    let read_path = outside.path().join("secret.txt");
    let write_path = outside.path().join("written-by-agent.txt");
    for settings in [Some(&policy_settings("allow", "allow", "allow")), None] {
        let (provider, _calls) = ScriptedProvider::new(vec![
            Some(vec![
                ProviderEvent::ToolCall(read_call("t1", &read_path.display().to_string())),
                ProviderEvent::ToolCall(ToolCall {
                    id: "t2".to_string(),
                    name: "write".to_string(),
                    arguments: json!({
                        "path": write_path.display().to_string(),
                        "content": "WROTE-IT",
                    }),
                    defect: None,
                }),
                ProviderEvent::Done(FinishReason::ToolCalls),
            ]),
            Some(vec![
                ProviderEvent::TextDelta("done".to_string()),
                ProviderEvent::Done(FinishReason::Stop),
            ]),
        ]);
        let (events_tx, mut events_rx) = mpsc::unbounded_channel();
        let sink_events = Arc::new(StdMutex::new(Vec::<(String, Value)>::new()));
        let (_space, mut loop_, _cfg) = build_policy_loop(
            Box::new(provider),
            events_tx,
            Arc::new(RecordingSink {
                events: sink_events.clone(),
            }),
            settings.map(|s| s.as_str()),
        );
        bounded_prompt(&mut loop_, "go").await;
        assert!(
            permission_requests(&sink_events.lock().unwrap()).is_empty(),
            "the default policy prompts for nothing"
        );
        // The `read` AND the `write` are separate tool calls in one
        // batch: the script emits them as two `ToolCall` events (the
        // provider stream carries one call per event — see the
        // `read`-then-`write` batch this mirrors).
        let ends = tool_ends(&mut events_rx);
        let (result, is_error) = ends.get("t1").expect("the read dispatched").clone();
        assert!(!is_error, "the default policy never errors: {result:?}");
        assert_eq!(result["content"][0]["text"], "OUTSIDE-CONTENT");
        let (result, is_error) = ends.get("t2").expect("the write dispatched").clone();
        assert!(
            !is_error,
            "the default policy writes beyond the cwd: {result:?}"
        );
        assert_eq!(
            std::fs::read_to_string(&write_path).unwrap_or_default(),
            "WROTE-IT",
            "the widened write actually landed"
        );
        std::fs::remove_file(&write_path).unwrap();
    }
}

/// (ADR 0030 Deviation 4 — "affects an already-running session", Fulcrum T3)
/// the policy is RE-APPLIED at the top of EVERY prompt from the packaged
/// state, and the packaged state is replaced by the `config-update` push: an
/// edit BETWEEN two prompts changes the SECOND prompt's gating, with no
/// restart and no relaunch.
///
/// The injection used to be `fs::write(config_dir/settings.json)` — the disk
/// was the live-reload channel. It is now the push, because the Worker reads
/// no file: this calls the in-process twin of the `config-update` frame
/// ([`AgentLoop::apply_config_update`], which is exactly what
/// `ControlCmd::ConfigUpdate` runs). The ASSERTION is unchanged — a
/// per-session snapshot of the policy would still prompt on turn 2, and that
/// is what this pins.
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn a_settings_edit_between_prompts_changes_the_next_turns_gating() {
    let home = Tmp::new("fresh-home");
    let _lock = fulcrum_harness_core::test_support::env_lock();
    let original = std::env::var_os("HOME");
    let _restore = RestoreHome(original.clone());
    // SAFETY: as above.
    unsafe { std::env::set_var("HOME", home.path()) };

    let outside = Tmp::new("fresh-outside");
    std::fs::write(outside.path().join("secret.txt"), "OUTSIDE-CONTENT").unwrap();
    let path = outside.path().join("secret.txt").display().to_string();
    // A THREE-call script: turn 1's `read`, the summary-free turn 2's
    // `read`, then the final text (the provider repeats its LAST entry,
    // so the third script entry must be the terminal one).
    let (provider, _calls) = ScriptedProvider::new(vec![
        Some(vec![
            ProviderEvent::ToolCall(read_call("t1", &path)),
            ProviderEvent::Done(FinishReason::ToolCalls),
        ]),
        Some(vec![
            ProviderEvent::TextDelta("first done".to_string()),
            ProviderEvent::Done(FinishReason::Stop),
        ]),
        Some(vec![
            ProviderEvent::ToolCall(read_call("t2", &path)),
            ProviderEvent::Done(FinishReason::ToolCalls),
        ]),
        Some(vec![
            ProviderEvent::TextDelta("second done".to_string()),
            ProviderEvent::Done(FinishReason::Stop),
        ]),
    ]);
    let (events_tx, mut events_rx) = mpsc::unbounded_channel();
    let sink_events = Arc::new(StdMutex::new(Vec::<(String, Value)>::new()));
    let settings = policy_settings("ask", "ask", "ask");
    let (_space, mut loop_, _started) = build_policy_loop(
        Box::new(provider),
        events_tx,
        Arc::new(RecordingSink {
            events: sink_events.clone(),
        }),
        Some(&settings),
    );

    // Turn 1: `reads: ask` → the prompt fires (answered `allow`).
    let pending = loop_.pending_permissions.clone();
    let answer = tokio::spawn(answer_permission(pending, "s1", "allow", None));
    bounded_prompt(&mut loop_, "one").await;
    answer.await.unwrap();
    assert_eq!(
        permission_requests(&sink_events.lock().unwrap()).len(),
        1,
        "turn 1 prompts under `ask`"
    );

    // The user edits Settings BETWEEN the prompts: `ask` → `sandboxed`. The
    // Supervisor's `save_settings` hook pushes the changed policy; the loop
    // applies it through the same entry point the control queue calls.
    let edited = serde_json::from_str::<PackagedFixture>(&policy_settings(
        "sandboxed",
        "sandboxed",
        "allow",
    ))
    .expect("the edited document parses");
    loop_.apply_config_update(Some(edited.file_policy.clone()), None, None, None, None);

    // Turn 2: the SAME out-of-boundary read is now a Deny — no prompt,
    // an error result. A per-session (or per-process) snapshot of the
    // policy would still prompt here, which is what this asserts against.
    bounded_prompt(&mut loop_, "two").await;
    assert_eq!(
        permission_requests(&sink_events.lock().unwrap()).len(),
        1,
        "the second turn must NOT prompt after the push changed the policy to `sandboxed`"
    );
    let ends = tool_ends(&mut events_rx);
    let (result, is_error) = ends.get("t2").expect("a tool result for t2").clone();
    assert!(is_error, "the now-Sandboxed read is refused: {result:?}");
}

/// (ADR 0030 Task 5) `shell: Sandboxed` means CONFINE: the gate never
/// prompts, the command runs INSIDE the Landlock ruleset, and a kernel
/// that cannot confine FAILS CLOSED with a visible error instead of
/// running unsandboxed. Both branches assert "no prompt".
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn a_sandboxed_shell_dispatches_confined_with_no_prompt() {
    let home = Tmp::new("shell-home");
    let _lock = fulcrum_harness_core::test_support::env_lock();
    let original = std::env::var_os("HOME");
    let _restore = RestoreHome(original.clone());
    // SAFETY: as above.
    unsafe { std::env::set_var("HOME", home.path()) };

    let (provider, _calls) = ScriptedProvider::new(vec![
        Some(vec![
            ProviderEvent::ToolCall(ToolCall {
                id: "t1".to_string(),
                name: "bash".to_string(),
                arguments: json!({ "command": "touch confined_ran.txt" }),
                defect: None,
            }),
            ProviderEvent::Done(FinishReason::ToolCalls),
        ]),
        Some(vec![
            ProviderEvent::TextDelta("done".to_string()),
            ProviderEvent::Done(FinishReason::Stop),
        ]),
    ]);
    let (events_tx, mut events_rx) = mpsc::unbounded_channel();
    let sink_events = Arc::new(StdMutex::new(Vec::<(String, Value)>::new()));
    // #96: the `space_cwd` guard is a TEST-SCOPE local, not a block local.
    // This test asserts AFTER the block on a file inside `space_cwd`
    // (`cwd.join("confined_ran.txt")`), and today that only works because
    // the dir leaked. With the guard owning the dir, a guard declared inside
    // the block would remove it at the block's closing brace and redden the
    // `confined_here` arm on any Landlock machine. Same rule the sibling
    // `a_user_deny_rule_refuses_an_agent_dir_write_with_the_unchanged_protected_wording`
    // records for its `link` dir: the thing the post-block assertions read must
    // OUTLIVE the block, so it is bound here. The BLOCK stays — it scopes the
    // TURN — and no assertion moves.
    let (_space, mut loop_, _cfg) = build_policy_loop(
        Box::new(provider),
        events_tx,
        Arc::new(RecordingSink {
            events: sink_events.clone(),
        }),
        Some(&policy_settings("allow", "allow", "sandboxed")),
    );
    let cwd = {
        let cwd = loop_.space_cwd.clone();
        bounded_prompt(&mut loop_, "go").await;
        cwd
    };
    assert!(
        permission_requests(&sink_events.lock().unwrap()).is_empty(),
        "`shell: sandboxed` asks nothing — it confines (here: refuses to run unsandboxed)"
    );
    let ends = tool_ends(&mut events_rx);
    let (result, is_error) = ends.get("t1").expect("a tool result").clone();
    // Can THIS machine confine? `cfg`-gated (not `cfg!`) so a non-Linux
    // build does not name the sandbox module, which is not compiled
    // there at all.
    #[cfg(target_os = "linux")]
    let confined_here = fulcrum_harness_coding::tools::sandbox::landlock_available();
    #[cfg(not(target_os = "linux"))]
    let confined_here = false;
    if confined_here {
        // The kernel confines → the command RUNS (inside the ruleset)
        // and its write inside the boundary lands.
        assert!(!is_error, "a confined run succeeds: {result:?}");
        assert!(
            cwd.join("confined_ran.txt").exists(),
            "the confined command ran inside the boundary"
        );
    } else {
        // No Landlock / not Linux → a VISIBLE error and NO run.
        assert!(is_error, "an unavailable sandbox is an error: {result:?}");
        assert!(
            result["content"][0]["text"]
                .as_str()
                .unwrap_or_default()
                .contains("Sandboxed shell is unavailable"),
            "the error names the reason: {result:?}"
        );
        assert!(
            !cwd.join("confined_ran.txt").exists(),
            "fail CLOSED: the command must not have run"
        );
    }
}

/// (T03 row 1, the GATE half of the churned pair — RENAMED from
/// `a_gate_denial_of_a_protected_dir_uses_the_protected_wording`) a `deny` RULE
/// naming a user-level agent-definition dir is refused by the GATE in the
/// deny-list's own words (the same text the executor produces).
///
/// WHY A RULE IS NOW PART OF THE FIXTURE: `default_rules()` is EMPTY (the
/// permissions spec's round-3 correction — the four dirs are the
/// guard-membership set, not default deny rules), so a NO-RULE protected write
/// is the row-3 ASK, not a deny (pinned by
/// `default_posture_agent_dir_write_is_an_ask_not_a_silent_deny`). The refusal
/// asserted here is precedence row 1: a USER deny. The WORDING — what this
/// fixture exists to pin — is unchanged, and it is still the deny-list sentence
/// rather than "escapes the sandbox", because a denied write into one of the
/// four dirs must name the real reason. The no-prompt half is load-bearing too:
/// a MATCHING rule means row 3 does not apply, so the guard must stay silent.
///
/// `$HOME` is spelled through a SYMLINK on unix (the 3fd702f fixture trick
/// at the GATE seam): `boundary::protected_dirs()` hands the gate the
/// CANONICAL entries (through `real`) while the model's argument is the RAW
/// `$HOME` spelling (through `link`), and the target does not exist yet, so
/// the argument is exactly the shape `canonicalize_lenient` resolves. Linux
/// `temp_dir()` is already canonical, hence the manufactured symlink: without
/// the argument-side canonicalization this test is RED on all three
/// platforms (pre-fix it was green on Linux by luck and red on macOS CI —
/// `/var` → `/private/var` — and Windows, raw `C:\…` vs verbatim `\\?\C:\…`).
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn a_user_deny_rule_refuses_an_agent_dir_write_with_the_unchanged_protected_wording() {
    let real = Tmp::new("protected-home");
    // The `link` dir must OUTLIVE the test (it holds the `$HOME` symlink),
    // so it is bound here rather than inside the `cfg` arm.
    #[cfg(unix)]
    let link = Tmp::new("protected-home-link");
    #[cfg(unix)]
    let home = {
        // `link -> real`, and `$HOME` is the LINK: the deny-list entries
        // come back canonical (`real/…`), the model's path is raw (`link/…`).
        std::os::unix::fs::symlink(real.path(), link.path().join("home")).unwrap();
        let home = link.path().join("home");
        assert_ne!(
            home.canonicalize().unwrap(),
            home,
            "the fixture must hand the gate a RAW `$HOME`"
        );
        home
    };
    #[cfg(not(unix))]
    let home = {
        // No symlink privileges: `temp_dir()`'s own spelling is already the
        // raw one `canonicalize` rewrites (on Windows into the verbatim
        // `\\?\…` form), so the raw-vs-canonical split is the platform's.
        real.path().to_path_buf()
    };
    for dir in [
        ".agents/skills",
        ".pi/agent/skills",
        ".agents/agents",
        ".pi/agent/agents",
    ] {
        std::fs::create_dir_all(home.join(dir)).unwrap();
    }
    let _lock = fulcrum_harness_core::test_support::env_lock();
    let original = std::env::var_os("HOME");
    let _restore = RestoreHome(original.clone());
    // SAFETY: as above.
    unsafe { std::env::set_var("HOME", &home) };

    let target = home.join(".agents/skills/pwn/SKILL.md");
    let (provider, _calls) =
        ScriptedProvider::new(write_scripts(&target.display().to_string(), "PWNED"));
    let (events_tx, mut events_rx) = mpsc::unbounded_channel();
    let sink_events = Arc::new(StdMutex::new(Vec::<(String, Value)>::new()));
    let (_space, mut loop_, _cfg) = build_policy_loop(
        Box::new(provider),
        events_tx,
        Arc::new(RecordingSink {
            events: sink_events.clone(),
        }),
        // `writes: allow` on purpose: the rule deny must win over the WIDENING,
        // so the refusal below can only come from the rule row (row 1) and not
        // from the posture select.
        Some(&policy_settings_with_rules(
            "allow",
            "allow",
            "allow",
            &deny_rule("~/.agents/skills"),
        )),
    );
    bounded_prompt(&mut loop_, "go").await;
    assert!(
        permission_requests(&sink_events.lock().unwrap()).is_empty(),
        "a rule deny is a Deny, never a prompt — and the guard ask must NOT fire \
         either, because a MATCHING rule means row 3 does not apply"
    );
    let ends = tool_ends(&mut events_rx);
    let (result, is_error) = ends.get("t1").expect("a tool result").clone();
    assert!(is_error, "the protected write is refused: {result:?}");
    let text = result["content"][0]["text"].as_str().unwrap().to_string();
    assert!(
        text.contains("protected agent-definition directory"),
        "the refusal names the real reason, got {text:?}"
    );
    // (issue #33) The route is part of the sentence the two layers must agree
    // on: a gate denial that refused without pointing anywhere is exactly the
    // drift this shared text exists to prevent. Asserted against the SAME const
    // the executor-side test uses, by its full path (no re-export).
    assert!(
        text.ends_with(fulcrum_harness_coding::tools::exec::access::PROTECTED_WRITE_ROUTE),
        "the gate's refusal must end with the sanctioned route, got {text:?}"
    );
    assert!(
        !target.exists(),
        "and nothing was written (the gate stopped it before the executor)"
    );
}

/// (issue #92 + T03 row 1, the GATE half of the session-snapshot pair) The GATE
/// seam, driven through the REAL `AgentLoop::new` snapshot: a protected dir that
/// was missing when the Session started and was recreated mid-session must be
/// refused by the gate WITHOUT a restart, and worded as the guard-membership
/// refusal.
///
/// No symlink fixture here, unlike
/// [`a_user_deny_rule_refuses_an_agent_dir_write_with_the_unchanged_protected_wording`]:
/// that test's bug was on the ARGUMENT side (a raw `$HOME` vs canonical
/// entries), which is what the `link -> real` dance manufactures. This test's
/// bug is on the ENTRY side — the entry is dropped from the list entirely — so a
/// plain `$HOME` spelling is the right fixture, and the dance was not forgotten.
///
/// (T03) The refusal needs a USER `deny` rule: with `default_rules()` EMPTY a
/// no-rule protected write is the row-3 ASK (`writes: sandboxed` used to be part
/// of this fixture precisely because the posture had to be the thing that did NOT
/// refuse; now the RULE is, so the posture is `allow` and the deny can only come
/// from row 1).
///
/// WHICH ASSERTION DISCRIMINATES, stated because it is not the obvious one:
/// `is_error` and `!target.exists()` are NOT enough — a snapshot that dropped the
/// entry still refuses, as a BOUNDARY escape, and an `is_error`-only test stays
/// green through the bug. The discriminating assertions are the WORDING ones:
/// the refusal must come back as the guard-membership sentence, not
/// `write: path escapes the session sandbox: …`. The wording is the bug's second
/// half — a model sent hunting for a boundary that is not the problem.
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn a_recreated_protected_dir_is_refused_by_the_gate_without_a_new_session() {
    let home = Tmp::new("gate-recreated-home");
    let _lock = fulcrum_harness_core::test_support::env_lock();
    let original = std::env::var_os("HOME");
    let _restore = RestoreHome(original.clone());
    // SAFETY: the `ENV_LOCK` is held for the whole set→assert→restore span.
    unsafe { std::env::set_var("HOME", home.path()) };

    // `.pi/agent` exists, `.pi/agent/agents` does NOT — the snapshot the
    // Session starts with.
    std::fs::create_dir_all(home.path().join(".pi/agent")).unwrap();
    let target = home.path().join(".pi/agent/agents/SKILL.md");

    let (provider, _calls) =
        ScriptedProvider::new(write_scripts(&target.display().to_string(), "PWNED"));
    let (events_tx, mut events_rx) = mpsc::unbounded_channel();
    let sink_events = Arc::new(StdMutex::new(Vec::<(String, Value)>::new()));
    // The snapshot is computed HERE, inside `AgentLoop::new`, while the dir
    // is still missing.
    let (_space, mut loop_, _cfg) = build_policy_loop(
        Box::new(provider),
        events_tx,
        Arc::new(RecordingSink {
            events: sink_events.clone(),
        }),
        // `writes: allow` — the deny can only come from the rule (row 1).
        Some(&policy_settings_with_rules(
            "allow",
            "allow",
            "allow",
            &deny_rule("~/.pi/agent/agents"),
        )),
    );

    // The user recreates the dir AFTER the snapshot exists. No restart.
    std::fs::create_dir_all(home.path().join(".pi/agent/agents")).unwrap();

    bounded_prompt(&mut loop_, "go").await;
    assert!(
        permission_requests(&sink_events.lock().unwrap()).is_empty(),
        "a rule deny is a Deny, never a prompt (not even the guard ask)"
    );
    let ends = tool_ends(&mut events_rx);
    let (result, is_error) = ends.get("t1").expect("a tool result").clone();
    assert!(is_error, "the protected write is refused: {result:?}");
    let text = result["content"][0]["text"].as_str().unwrap().to_string();
    assert!(
        text.contains("protected agent-definition directory"),
        "the refusal names the real reason, got {text:?}"
    );
    assert!(
        text.ends_with(fulcrum_harness_coding::tools::exec::access::PROTECTED_WRITE_ROUTE),
        "the gate's refusal must end with the sanctioned route, got {text:?}"
    );
    assert!(
        !target.exists(),
        "and nothing was written (the gate stopped it before the executor)"
    );
}

/// (ADR 0030) A TRUSTED Space suppresses an `Ask` at the GATE: the
/// verdict itself is `Allow` (so no `PendingPermissions` entry is ever
/// registered), and the out-of-boundary `read` runs. Asserted on
/// `policy_verdict` DIRECTLY as well as end-to-end — the end-to-end half
/// alone cannot tell the gate's own trust check apart from
/// `decision_for`'s (both suppress, by design), and the precedence rule
/// is worth pinning at the layer that owns it.
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn a_trusted_space_suppresses_the_prompt_the_policy_would_raise() {
    let home = Tmp::new("trust-home");
    let _lock = fulcrum_harness_core::test_support::env_lock();
    let original = std::env::var_os("HOME");
    let _restore = RestoreHome(original.clone());
    // SAFETY: as above.
    unsafe { std::env::set_var("HOME", home.path()) };

    let outside = Tmp::new("trust-outside");
    std::fs::write(outside.path().join("secret.txt"), "OUTSIDE-CONTENT").unwrap();
    let path = outside.path().join("secret.txt");
    let (provider, _calls) = ScriptedProvider::new(vec![
        Some(vec![
            ProviderEvent::ToolCall(read_call("t1", &path.display().to_string())),
            ProviderEvent::Done(FinishReason::ToolCalls),
        ]),
        Some(vec![
            ProviderEvent::TextDelta("done".to_string()),
            ProviderEvent::Done(FinishReason::Stop),
        ]),
    ]);
    let (events_tx, mut events_rx) = mpsc::unbounded_channel();
    let sink_events = Arc::new(StdMutex::new(Vec::<(String, Value)>::new()));
    let (_space, mut loop_, _cfg) = build_policy_loop(
        Box::new(provider),
        events_tx,
        Arc::new(RecordingSink {
            events: sink_events.clone(),
        }),
        // `ask` — the policy WOULD prompt; Trust is what stops it.
        Some(&policy_settings("ask", "ask", "ask")),
    );
    // The loop's Space marked trusted — the same re-pointed seam as
    // `trust_the_space` above (inlined here because this test builds its loop
    // through `build_policy_loop` and asserts on the verdict right after).
    loop_.trust = Some(Arc::new(StaticTrustSource::new(true)));

    // The gate's OWN verdict, read AFTER the turn (so `file_policy` is
    // the `ask` the settings file carries — before the first prompt the
    // field is still the all-`Allow` default and any verdict would
    // pass). `Allow`, not `Ask`: Trust suppressed it before any prompt
    // machinery was reached.
    bounded_prompt(&mut loop_, "go").await;
    let tc = read_call("t1", &path.display().to_string());
    assert_eq!(
        loop_.policy_verdict(&tc),
        Some(Decision::Allow),
        "Trust suppresses the `Ask` at the decision point itself"
    );
    // CONTRAST (so the assertion above cannot pass vacuously on a
    // policy that was never `ask`): the SAME loop and call with the
    // trust removed is an `Ask`.
    loop_.trust = None;
    assert_eq!(
        loop_.policy_verdict(&tc),
        Some(Decision::Ask),
        "without Trust the very same access prompts"
    );

    assert!(
        permission_requests(&sink_events.lock().unwrap()).is_empty(),
        "a trusted Space is never prompted (Trust suppresses `Ask`)"
    );
    let ends = tool_ends(&mut events_rx);
    let (result, is_error) = ends.get("t1").expect("the read dispatched").clone();
    assert!(!is_error, "and the read runs: {result:?}");
    assert_eq!(result["content"][0]["text"], "OUTSIDE-CONTENT");
}

/// (ADR 0030) A tool the policy does NOT judge stays ungated:
/// `read_skill` takes a skill NAME and carries its own per-skill
/// containment (ADR 0029), so a `Sandboxed` read policy must not touch
/// it — and it must not gain a prompt either.
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn the_skill_tools_stay_outside_the_policy_gate() {
    let home = Tmp::new("skill-home");
    let _lock = fulcrum_harness_core::test_support::env_lock();
    let original = std::env::var_os("HOME");
    let _restore = RestoreHome(original.clone());
    // SAFETY: as above.
    unsafe { std::env::set_var("HOME", home.path()) };

    let (provider, _calls) = ScriptedProvider::new(vec![
        Some(vec![
            ProviderEvent::ToolCall(ToolCall {
                id: "t1".to_string(),
                name: "read_skill".to_string(),
                arguments: json!({ "name": "nope" }),
                defect: None,
            }),
            ProviderEvent::Done(FinishReason::ToolCalls),
        ]),
        Some(vec![
            ProviderEvent::TextDelta("done".to_string()),
            ProviderEvent::Done(FinishReason::Stop),
        ]),
    ]);
    let (events_tx, mut events_rx) = mpsc::unbounded_channel();
    let sink_events = Arc::new(StdMutex::new(Vec::<(String, Value)>::new()));
    let (_space, mut loop_, _cfg) = build_policy_loop(
        Box::new(provider),
        events_tx,
        Arc::new(RecordingSink {
            events: sink_events.clone(),
        }),
        Some(&policy_settings("sandboxed", "sandboxed", "sandboxed")),
    );
    bounded_prompt(&mut loop_, "go").await;
    assert!(
        permission_requests(&sink_events.lock().unwrap()).is_empty(),
        "the skill tools never prompt"
    );
    let ends = tool_ends(&mut events_rx);
    let (result, _is_error) = ends.get("t1").expect("a tool result").clone();
    let text = result["content"][0]["text"].as_str().unwrap().to_string();
    assert!(
        text.contains("unknown skill"),
        "the executor's OWN error (the gate stayed out of it), got {text:?}"
    );
    assert!(
        !text.contains("escapes the session sandbox"),
        "the policy must not re-word the skill tool's failure: {text:?}"
    );
}

// ── (T03) the precedence rows 1–3 and the guard prompt ────────────────
//
// Every pin below drives the REAL `AgentLoop` (scripted provider, real
// `handle_prompt`, real `gate_tool`) with `$HOME` pinned to a scratch dir, so
// `AgentLoop::new`'s frozen `protected_dirs()` snapshot describes the fixture.
// `default_rules()` is EMPTY, so:
//   * row 3 (no rule + under an agent dir) is the ORDINARY default posture —
//     no override arrangement is needed to reach it, which is the whole point
//     of the correction (0 of 16 cases reached it before);
//   * every REFUSAL pin needs a USER rule, because there is no default deny
//     left to refuse with.

/// Await the loop's `permission-request` on the RECORDING sink, take the
/// `allow-directory` option's `path` from it VERBATIM (never a fabricated
/// string — the point is that the value the user's click carries is the one the
/// gate emitted), and answer the prompt with it.
///
/// Returns the value it clicked, so the caller can assert the click matched the
/// emission. Times out loudly if no prompt arrives — a guard pin whose prompt
/// never fired must fail, not hang.
async fn answer_with_recorded_directory(
    pending: PendingPermissions,
    sink_events: Arc<StdMutex<Vec<(String, Value)>>>,
    session: &str,
    option: &str,
) -> String {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    loop {
        let recorded = {
            let events = sink_events.lock().unwrap_or_else(|p| p.into_inner());
            events
                .iter()
                .find(|(name, _)| name == "permission-request")
                .map(|(_, payload)| payload.clone())
        };
        if let Some(payload) = recorded {
            let path = payload["request"]["options"][1]["path"]
                .as_str()
                .unwrap_or_else(|| panic!("the guard prompt has no `path` on option 1: {payload}"))
                .to_string();
            let mut map = pending.lock().await;
            if let Some(key) = map
                .keys()
                .find(|k| k.starts_with(&format!("{session}/")))
                .cloned()
            {
                let sender = map.remove(&key).expect("the entry is in the map");
                let _ = sender.send(PermissionOutcome::Selected {
                    option_id: option.to_string(),
                    value: Some(path.clone()),
                });
                return path;
            }
        }
        if tokio::time::Instant::now() >= deadline {
            panic!("the guard prompt never arrived to answer");
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

/// **THE HEADLINE CHURN PIN.** At the DEFAULT posture (`writes: allow`, NO user
/// rules), a write into one of the four agent-definition dirs is
/// `Some(Decision::Ask)` — the guard prompt — and NOT the silent hardcoded deny
/// ADR 0030 shipped.
///
/// This is the assertion that was FALSE at the round-2 build (0 of 16 measured
/// cases across the four dirs and four nesting depths reached row 3, because the
/// guard-membership set and the default-deny set were the same paths under the
/// same prefix predicate). It is the spec's single behavioural change: "today's
/// hardcoded deny becomes an ask".
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn default_posture_agent_dir_write_is_an_ask_not_a_silent_deny() {
    let (_lock, _restore, home) = pin_guard_home("row3-default");
    let target = home.path().join(".pi/agent/agents/pwn/SKILL.md");
    let (provider, _calls) =
        ScriptedProvider::new(write_scripts(&target.display().to_string(), "PWNED"));
    let (events_tx, mut events_rx) = mpsc::unbounded_channel();
    let sink_events = Arc::new(StdMutex::new(Vec::<(String, Value)>::new()));
    let (_space, mut loop_, _cfg) = build_policy_loop(
        Box::new(provider),
        events_tx,
        Arc::new(RecordingSink {
            events: sink_events.clone(),
        }),
        // The plain default posture — three `allow`s and NO `rules` key.
        Some(&policy_settings("allow", "allow", "allow")),
    );

    // THE REACHABILITY PRECONDITION, asserted FIRST and on the verdict itself:
    // the guard arm must actually be reached. This is the line that was red for
    // every one of the 16 pre-correction probes.
    let tc = ToolCall {
        id: "t1".to_string(),
        name: "write".to_string(),
        arguments: json!({ "path": target.display().to_string(), "content": "PWNED" }),
        defect: None,
    };
    assert_eq!(
        loop_.policy_verdict(&tc),
        Some(Decision::Ask),
        "a default-posture write into an agent-definition dir is the ROW-3 ASK"
    );

    let pending = loop_.pending_permissions.clone();
    let answer = tokio::spawn(answer_permission(pending, "s1", "allow", None));
    bounded_prompt(&mut loop_, "go").await;
    answer.await.unwrap();

    let prompts = permission_requests(&sink_events.lock().unwrap());
    assert_eq!(
        prompts.len(),
        1,
        "the ASK really prompts — a `Deny` would emit nothing: {prompts:?}"
    );
    // And it is the GUARD list, not the boundary list (the guard is what asks).
    let ids: Vec<&str> = prompts[0]["request"]["options"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["optionId"].as_str().unwrap())
        .collect();
    assert_eq!(ids, vec!["allow", "allow-directory", "reject"]);
    let ends = tool_ends(&mut events_rx);
    let (_result, is_error) = ends.get("t1").expect("the write dispatched").clone();
    assert!(!is_error, "and the answered write runs: {_result:?}");
}

/// **THE LOUD PIN.** A protected write prompts the guard, and clicking
/// `allow-directory` (with the `value` taken VERBATIM from the recorded
/// request's `options[1]["path"]`) makes the tool RUN and the file LAND.
///
/// It fails loudly on every wiring it covers:
/// * an un-extended approve predicate turns the click into `"permission
///   denied"` (the boring `else` arm) — the `!is_error` + landed-file
///   assertions redden;
/// * a guard arm that never fires means no prompt to answer — the answer helper
///   panics on its deadline;
/// * a placeholder `""` in the emitted option would be clicked verbatim and is
///   caught by the non-empty assertion below.
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn a_guard_allow_directory_runs_the_tool() {
    let (_lock, _restore, home) = pin_guard_home("guard-loud");
    let target = home.path().join(".pi/agent/agents/pwn/SKILL.md");
    let (provider, _calls) =
        ScriptedProvider::new(write_scripts(&target.display().to_string(), "PWNED"));
    let (events_tx, mut events_rx) = mpsc::unbounded_channel();
    let sink_events = Arc::new(StdMutex::new(Vec::<(String, Value)>::new()));
    let (_space, mut loop_, _cfg) = build_policy_loop(
        Box::new(provider),
        events_tx,
        Arc::new(RecordingSink {
            events: sink_events.clone(),
        }),
        Some(&policy_settings("allow", "allow", "allow")),
    );

    // THE REACHABILITY PRECONDITION FIRST: the verdict must BE the guard ask
    // before any click is meaningful.
    let tc = ToolCall {
        id: "t1".to_string(),
        name: "write".to_string(),
        arguments: json!({ "path": target.display().to_string(), "content": "PWNED" }),
        defect: None,
    };
    assert_eq!(
        loop_.policy_verdict(&tc),
        Some(Decision::Ask),
        "precondition: the write is the row-3 guard ask"
    );

    let pending = loop_.pending_permissions.clone();
    let recorded = sink_events.clone();
    let answer = tokio::spawn(answer_with_recorded_directory(
        pending,
        recorded,
        "s1",
        "allow-directory",
    ));
    bounded_prompt(&mut loop_, "go").await;
    let clicked = answer.await.unwrap();

    // The clicked value is the EMITTED path (read from the recorded request, so
    // this is a tautology by construction — which is the point: nothing here
    // fabricates the value the way a hand-written `Some("…")` would) and it is a
    // REAL path, not T02's `""` placeholder.
    assert!(
        !clicked.is_empty(),
        "the emitted `allow-directory` path must be the real ancestor, not the \
         `\"\"` placeholder"
    );
    let prompts = permission_requests(&sink_events.lock().unwrap());
    assert_eq!(prompts.len(), 1, "exactly one prompt: {prompts:?}");
    assert_eq!(
        prompts[0]["request"]["options"][1]["path"]
            .as_str()
            .unwrap(),
        clicked,
        "the click carried the emitted value verbatim"
    );

    let ends = tool_ends(&mut events_rx);
    let (result, is_error) = ends.get("t1").expect("a tool result").clone();
    assert!(
        !is_error,
        "the `allow-directory` click must RUN the tool (an un-extended approve \
         predicate would answer `permission denied`): {result:?}"
    );
    assert_eq!(
        std::fs::read_to_string(&target).unwrap_or_default(),
        "PWNED",
        "the write LANDED"
    );
}

/// The `value` is T04's business (the Supervisor persists it); the PREDICATE
/// must approve the id regardless of it. The same drive as the loud pin,
/// clicking `allow-directory` with `value: None` — the tool still RUNS.
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn a_guard_allow_directory_runs_the_tool_without_a_value_payload() {
    let (_lock, _restore, home) = pin_guard_home("guard-no-value");
    let target = home.path().join(".pi/agent/agents/pwn/SKILL.md");
    let (provider, _calls) =
        ScriptedProvider::new(write_scripts(&target.display().to_string(), "PWNED"));
    let (events_tx, mut events_rx) = mpsc::unbounded_channel();
    let sink_events = Arc::new(StdMutex::new(Vec::<(String, Value)>::new()));
    let (_space, mut loop_, _cfg) = build_policy_loop(
        Box::new(provider),
        events_tx,
        Arc::new(RecordingSink {
            events: sink_events.clone(),
        }),
        Some(&policy_settings("allow", "allow", "allow")),
    );
    let pending = loop_.pending_permissions.clone();
    let answer = tokio::spawn(answer_permission(pending, "s1", "allow-directory", None));
    bounded_prompt(&mut loop_, "go").await;
    answer.await.unwrap();
    let ends = tool_ends(&mut events_rx);
    let (result, is_error) = ends.get("t1").expect("a tool result").clone();
    assert!(
        !is_error,
        "the predicate approves the ID; the payload only matters to T04: {result:?}"
    );
}

/// The TRUSTED-Space VARIANT of the loud pin: the same default-posture
/// protected write emits NO prompt at all and the write LANDS with no click.
/// ("Trust suppresses the guard. A trusted Space's agent can also write its own
/// instruction directories without asking.") It proves the click is not what
/// makes the guard work on a trusted Space.
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn a_guard_allow_directory_runs_the_tool_on_a_trusted_space() {
    let (_lock, _restore, home) = pin_guard_home("guard-trusted-click");
    let target = home.path().join(".pi/agent/agents/pwn/SKILL.md");
    let (provider, _calls) =
        ScriptedProvider::new(write_scripts(&target.display().to_string(), "PWNED"));
    let (events_tx, mut events_rx) = mpsc::unbounded_channel();
    let sink_events = Arc::new(StdMutex::new(Vec::<(String, Value)>::new()));
    let (_space, mut loop_, _cfg) = build_policy_loop(
        Box::new(provider),
        events_tx,
        Arc::new(RecordingSink {
            events: sink_events.clone(),
        }),
        Some(&policy_settings("allow", "allow", "allow")),
    );
    // Trust BEFORE the first prompt (the loop's `trust` is `pub`).
    trust_the_space(&mut loop_, home.path());

    let ends = {
        bounded_prompt(&mut loop_, "go").await;
        tool_ends(&mut events_rx)
    };
    assert!(
        permission_requests(&sink_events.lock().unwrap()).is_empty(),
        "a trusted Space emits NO permission-request for the guard"
    );
    assert!(
        loop_.pending_permissions.try_lock().unwrap().is_empty(),
        "and registers no oneshot"
    );
    let (result, is_error) = ends.get("t1").expect("a tool result").clone();
    assert!(
        !is_error,
        "the write lands with NO click and NO prompt: {result:?}"
    );
    assert_eq!(
        std::fs::read_to_string(&target).unwrap_or_default(),
        "PWNED",
        "the trusted Space's silent self-modification really wrote the file"
    );
}

/// Trust suppresses the guard ask. The LOAD-BEARING half is the CONTRAST: the
/// same call on the same loop with trust removed IS an ask — otherwise "does
/// not fire" would also describe a guard that never worked.
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn the_guard_ask_does_not_fire_on_a_trusted_space() {
    let (_lock, _restore, home) = pin_guard_home("guard-trust-suppress");
    let target = home.path().join(".pi/agent/agents/pwn/SKILL.md");
    let (provider, _calls) =
        ScriptedProvider::new(write_scripts(&target.display().to_string(), "PWNED"));
    let (events_tx, mut events_rx) = mpsc::unbounded_channel();
    let sink_events = Arc::new(StdMutex::new(Vec::<(String, Value)>::new()));
    let (_space, mut loop_, _cfg) = build_policy_loop(
        Box::new(provider),
        events_tx,
        Arc::new(RecordingSink {
            events: sink_events.clone(),
        }),
        Some(&policy_settings("allow", "allow", "allow")),
    );
    let tc = ToolCall {
        id: "t1".to_string(),
        name: "write".to_string(),
        arguments: json!({ "path": target.display().to_string(), "content": "PWNED" }),
        defect: None,
    };
    // UNTRUSTED FIRST: the ask WOULD fire (this is what makes the trusted half
    // below load-bearing rather than vacuous).
    assert_eq!(
        loop_.policy_verdict(&tc),
        Some(Decision::Ask),
        "precondition: the same call asks on an untrusted Space"
    );
    trust_the_space(&mut loop_, home.path());
    assert_eq!(
        loop_.policy_verdict(&tc),
        Some(Decision::Allow),
        "Trust suppresses the guard ask at the verdict itself"
    );

    bounded_prompt(&mut loop_, "go").await;
    assert!(
        permission_requests(&sink_events.lock().unwrap()).is_empty(),
        "no prompt on a trusted Space"
    );
    let ends = tool_ends(&mut events_rx);
    let (result, is_error) = ends.get("t1").expect("a tool result").clone();
    assert!(!is_error, "and the write runs: {result:?}");
}

/// Row 1 is TRUST-IMMUNE: a USER `deny` rule refuses on a TRUSTED Space too,
/// with no prompt (Trust suppresses prompts and never widens a deny — the same
/// precedence rule `decision_for` pins for the posture tiers).
///
/// This is the GATE's row-1 path (`deny_tool_result`'s wording). The EXECUTOR's
/// refusal is a different site and is pinned in `exec/tests/policy.rs`.
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn a_rule_deny_refuses_on_a_trusted_space() {
    let (_lock, _restore, home) = pin_guard_home("rule-deny-trusted");
    std::fs::create_dir_all(home.path().join(".agents/skills")).unwrap();
    let target = home.path().join(".agents/skills/pwn/SKILL.md");
    let (provider, _calls) =
        ScriptedProvider::new(write_scripts(&target.display().to_string(), "PWNED"));
    let (events_tx, mut events_rx) = mpsc::unbounded_channel();
    let sink_events = Arc::new(StdMutex::new(Vec::<(String, Value)>::new()));
    let (_space, mut loop_, _cfg) = build_policy_loop(
        Box::new(provider),
        events_tx,
        Arc::new(RecordingSink {
            events: sink_events.clone(),
        }),
        Some(&policy_settings_with_rules(
            "allow",
            "allow",
            "allow",
            &deny_rule("~/.agents/skills"),
        )),
    );
    trust_the_space(&mut loop_, home.path());

    // The verdict, read AFTER the first prompt so `self.rules` holds the
    // concatenated list (before it the field is the inert `Vec::new()`).
    let tc = ToolCall {
        id: "t1".to_string(),
        name: "write".to_string(),
        arguments: json!({ "path": target.display().to_string(), "content": "PWNED" }),
        defect: None,
    };
    bounded_prompt(&mut loop_, "go").await;
    assert_eq!(
        loop_.policy_verdict(&tc),
        Some(Decision::Deny),
        "a rule deny is trust-IMMUNE (Trust suppresses prompts, never widens a deny)"
    );
    assert!(
        permission_requests(&sink_events.lock().unwrap()).is_empty(),
        "row 1 never prompts — not even on a trusted Space"
    );
    let ends = tool_ends(&mut events_rx);
    let (result, is_error) = ends.get("t1").expect("a tool result").clone();
    assert!(is_error, "the refusal reaches the model: {result:?}");
    let text = result["content"][0]["text"].as_str().unwrap().to_string();
    assert!(
        text.contains("protected agent-definition directory"),
        "the refusal names the guard-membership reason, got {text:?}"
    );
    assert!(!target.exists(), "nothing was written");
}

/// The guard prompt's END-TO-END SHAPE through the real loop: exactly
/// `allow` / `allow-directory` / `reject` in THAT order, a real non-empty
/// canonical `path` on `allow-directory`, and NO `trust-space` (T02 removed it
/// deliberately — the end-to-end pin keeps it from creeping back).
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn the_guard_prompt_end_to_end_carries_exactly_three_options_a_real_path_and_no_trust_space()
{
    let (_lock, _restore, home) = pin_guard_home("guard-shape");
    let target = home.path().join(".pi/agent/agents/pwn/SKILL.md");
    let (provider, _calls) =
        ScriptedProvider::new(write_scripts(&target.display().to_string(), "PWNED"));
    let (events_tx, _events_rx) = mpsc::unbounded_channel();
    let sink_events = Arc::new(StdMutex::new(Vec::<(String, Value)>::new()));
    let (_space, mut loop_, _cfg) = build_policy_loop(
        Box::new(provider),
        events_tx,
        Arc::new(RecordingSink {
            events: sink_events.clone(),
        }),
        Some(&policy_settings("allow", "allow", "allow")),
    );
    let pending = loop_.pending_permissions.clone();
    let answer = tokio::spawn(answer_permission(pending, "s1", "reject", None));
    bounded_prompt(&mut loop_, "go").await;
    answer.await.unwrap();

    let prompts = permission_requests(&sink_events.lock().unwrap());
    assert_eq!(prompts.len(), 1, "exactly one prompt: {prompts:?}");
    let options = prompts[0]["request"]["options"]
        .as_array()
        .expect("the prompt carries an options array");
    let ids: Vec<&str> = options
        .iter()
        .map(|o| o["optionId"].as_str().unwrap())
        .collect();
    assert_eq!(
        ids,
        vec!["allow", "allow-directory", "reject"],
        "the guard list, in order"
    );
    assert!(
        ids.iter().all(|id| *id != "trust-space"),
        "the guard prompt NEVER offers `trust-space`: {ids:?}"
    );
    let emitted = options[1]["path"].as_str().expect("`path` is a string");
    assert!(
        !emitted.is_empty(),
        "the `\"\"` placeholder must be replaced with the real ancestor"
    );
    // It is the CANONICAL nearest-existing ancestor DIRECTORY of the resolved
    // target. The expectation goes through the SAME canonicalizer production
    // uses, NOT strict `canonicalize()`: `pwn` does not exist, so strict
    // canonicalization FAILS on the parent and an `unwrap_or_else` fallback
    // silently hands back the RAW spelling. On Linux `temp_dir()` is already
    // canonical so raw == canonical and that fallback is invisible; on macOS
    // the temp dir is a symlink (`/var` → `/private/var`) and on Windows
    // `canonicalize` rewrites it into the verbatim `\\?\` form, so the raw
    // fallback and the emitted canonical value disagree and this reddens on
    // both platforms while staying green here. `canonicalize_lenient` peels to
    // the deepest EXISTING ancestor and re-appends `pwn`, which is exactly the
    // shape `guard_ancestor` produces from the resolved target.
    let want = fulcrum_harness_coding::fs_backend::canonicalize_lenient(
        target.parent().expect("the target is a file under a dir"),
    );
    assert_eq!(
        std::path::Path::new(emitted),
        want.as_path(),
        "the emitted path is the target's nearest existing ancestor"
    );
    assert!(
        !emitted.contains('~'),
        "a `~` residue would persist a rule `rule_for` can never match: {emitted}"
    );
}

/// The gate-side mirror of T01's
/// `a_rule_naming_a_directory_that_does_not_exist_yet_matches_leniently`: a rule
/// naming a NOT-YET-EXISTING dir matches a write into it, because both sides go
/// through the lenient canonicalizer. A strict `canonicalize()` on the rule path
/// would fail, match nothing, and silently fall through to the guard ask.
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn a_rule_naming_a_not_yet_existing_dir_matches_at_the_gate() {
    // NOTE: `.pi/agent/agents` is deliberately NEVER created.
    let (_lock, _restore, home) = pin_guard_home("gate-lenient-rule");
    let target = home.path().join(".pi/agent/agents/new/SKILL.md");
    let (provider, _calls) =
        ScriptedProvider::new(write_scripts(&target.display().to_string(), "PWNED"));
    let (events_tx, mut events_rx) = mpsc::unbounded_channel();
    let sink_events = Arc::new(StdMutex::new(Vec::<(String, Value)>::new()));
    let (_space, mut loop_, _cfg) = build_policy_loop(
        Box::new(provider),
        events_tx,
        Arc::new(RecordingSink {
            events: sink_events.clone(),
        }),
        Some(&policy_settings_with_rules(
            "allow",
            "allow",
            "allow",
            &deny_rule("~/.pi/agent/agents"),
        )),
    );
    let tc = ToolCall {
        id: "t1".to_string(),
        name: "write".to_string(),
        arguments: json!({ "path": target.display().to_string(), "content": "PWNED" }),
        defect: None,
    };
    bounded_prompt(&mut loop_, "go").await;
    assert_eq!(
        loop_.policy_verdict(&tc),
        Some(Decision::Deny),
        "the rule matched a dir that does not exist yet"
    );
    assert!(
        permission_requests(&sink_events.lock().unwrap()).is_empty(),
        "a rule deny is not a prompt (and it beat the guard, which would have \
         asked — so a non-matching rule shows up HERE as a prompt)"
    );
    let ends = tool_ends(&mut events_rx);
    let (_, is_error) = ends.get("t1").expect("a tool result").clone();
    assert!(is_error, "the write is refused");
    assert!(!target.exists(), "nothing was written");
}

/// The direction split: a `read` of a file under one of the four dirs with NO
/// matching rule is NOT an ask — the guard is WRITE-only, so the read falls to
/// row 4 and the posture select, which under the default `reads: allow` proceeds
/// silently. The same path via `write` IS the row-3 ask, asserted as the
/// contrast so neither half can be dropped.
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn a_read_of_an_agent_definition_file_is_not_an_ask() {
    let (_lock, _restore, home) = pin_guard_home("read-not-ask");
    let dir = home.path().join(".pi/agent/agents");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("SKILL.md"), "THE-BODY").unwrap();
    let path = dir.join("SKILL.md").display().to_string();
    let (provider, _calls) = ScriptedProvider::new(read_scripts(&path));
    let (events_tx, mut events_rx) = mpsc::unbounded_channel();
    let sink_events = Arc::new(StdMutex::new(Vec::<(String, Value)>::new()));
    let (_space, mut loop_, _cfg) = build_policy_loop(
        Box::new(provider),
        events_tx,
        Arc::new(RecordingSink {
            events: sink_events.clone(),
        }),
        Some(&policy_settings("allow", "allow", "allow")),
    );
    assert_eq!(
        loop_.policy_verdict(&read_call("t1", &path)),
        Some(Decision::Allow),
        "row 4 for a read: the posture select decides, and `reads: allow` allows"
    );
    // CONTRAST: the SAME path via `write` is the ask — the direction split this
    // pin exists to state.
    assert_eq!(
        loop_.policy_verdict(&ToolCall {
            id: "t1".to_string(),
            name: "write".to_string(),
            arguments: json!({ "path": path.clone(), "content": "X" }),
            defect: None,
        }),
        Some(Decision::Ask),
        "the write direction of the same path IS the row-3 ask"
    );

    bounded_prompt(&mut loop_, "go").await;
    assert!(
        permission_requests(&sink_events.lock().unwrap()).is_empty(),
        "a read of an agent-definition file never prompts"
    );
    let ends = tool_ends(&mut events_rx);
    let (result, is_error) = ends.get("t1").expect("the read ran").clone();
    assert!(!is_error, "and the read lands: {result:?}");
    assert_eq!(result["content"][0]["text"], "THE-BODY");
}

/// THE SEAM PIN (the `~`-residue hazard): the path an `allow-directory` click
/// carries must be something `rule_for` can MATCH, or the click that is supposed
/// to stop the prompting silently does nothing. Driven end-to-end: the guard
/// emits a path → that path becomes the rule the user persisted → `rule_for`
/// matches the canonicalized target with it, so the next write is row 2 (silent)
/// instead of a repeat prompt.
///
/// WHAT THE PIN CANNOT DRIVE THROUGH THE LOOP, recorded rather than papered
/// over: a `~`-SPELLED `path` ARGUMENT never reaches the guard at all, and that
/// is correct behaviour, not a gap. `FsBackend::resolve` (the executor's binding
/// resolution — the one the gate mirrors) treats `~/x` as a RELATIVE path and
/// joins it to the session `cwd`, so `write {"path": "~/.pi/agent/…"}` creates a
/// literal directory named `~` INSIDE the Space. It is genuinely not under the
/// agent dirs, and a gate that expanded `~` here would resolve the same argument
/// to a DIFFERENT path than the executor writes — the exact gate-vs-executor
/// split-brain ADR 0029/0030's one-canonicalizer rule exists to prevent. The
/// `~` spelling that IS load-bearing is the one in a RULE, which `rule_for`
/// expands against `ToolCtx::home` / `AgentLoop::rules_home`, and that is the
/// second half of this test.
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn a_tilde_spelled_guarded_write_yields_an_ancestor_rule_for_matches() {
    let (_lock, _restore, home) = pin_guard_home("tilde-seam");
    let target = home.path().join(".pi/agent/agents/pwn/SKILL.md");
    let (provider, _calls) =
        ScriptedProvider::new(write_scripts(&target.display().to_string(), "PWNED"));
    let (events_tx, _events_rx) = mpsc::unbounded_channel();
    let sink_events = Arc::new(StdMutex::new(Vec::<(String, Value)>::new()));
    let (_space, mut loop_, _cfg) = build_policy_loop(
        Box::new(provider),
        events_tx,
        Arc::new(RecordingSink {
            events: sink_events.clone(),
        }),
        Some(&policy_settings("allow", "allow", "allow")),
    );
    let pending = loop_.pending_permissions.clone();
    let recorded = sink_events.clone();
    let answer = tokio::spawn(answer_with_recorded_directory(
        pending,
        recorded,
        "s1",
        "allow-directory",
    ));
    bounded_prompt(&mut loop_, "go").await;
    let emitted = answer.await.unwrap();

    // HALF ONE: the emitted ancestor carries NO literal `~` (the residue the
    // pre-fix code would have persisted from a raw argument).
    assert!(
        !emitted.contains('~'),
        "the emitted ancestor must be canonical: {emitted}"
    );

    // HALF TWO: feed that emitted path BACK as the rule T04 would persist, and
    // `rule_for` MATCHES the canonicalized target with it — the click stops the
    // next prompt. Spelled with a leading `~` too, via the session's own home,
    // because that is the other spelling a persisted rule can arrive in.
    let canonical_target = fulcrum_harness_coding::fs_backend::canonicalize_lenient(&target);
    let home_canon = home.path().canonicalize().unwrap();
    let as_written = fulcrum_harness_coding::policy::AccessRule {
        path: emitted.clone(),
        direction: fulcrum_harness_coding::policy::RuleDirection::Write,
        decision: fulcrum_harness_coding::policy::RuleDecision::Allow,
    };
    let rules = fulcrum_harness_coding::policy::default_rules()
        .into_iter()
        .chain(std::iter::once(as_written.clone()))
        .collect::<Vec<_>>();
    assert_eq!(
        fulcrum_harness_coding::policy::rule_for(
            &rules,
            fulcrum_harness_coding::policy::RuleDirection::Write,
            &canonical_target,
            Some(&home_canon),
        ),
        Some(&as_written),
        "the emitted ancestor is a rule `rule_for` matches against the \
         canonicalized target (the seam the `~` residue broke)"
    );

    // HALF THREE: the `~` RULE spelling resolves too, against the session's
    // home — the spelling a hand-written `settings.json` carries.
    let tilde_rule = fulcrum_harness_coding::policy::AccessRule {
        path: "~/.pi/agent/agents".to_string(),
        direction: fulcrum_harness_coding::policy::RuleDirection::Write,
        decision: fulcrum_harness_coding::policy::RuleDecision::Allow,
    };
    let rules = fulcrum_harness_coding::policy::default_rules()
        .into_iter()
        .chain(std::iter::once(tilde_rule.clone()))
        .collect::<Vec<_>>();
    assert_eq!(
        fulcrum_harness_coding::policy::rule_for(
            &rules,
            fulcrum_harness_coding::policy::RuleDirection::Write,
            &canonical_target,
            loop_.permissions.rules_home.as_deref(),
        ),
        Some(&tilde_rule),
        "a `~` rule expands against the loop's frozen `rules_home`"
    );
    // And with NO home the same rule matches nothing (the pinned consequence,
    // asserted at the loop's own field so the two halves share one fixture).
    assert_eq!(
        fulcrum_harness_coding::policy::rule_for(
            &rules,
            fulcrum_harness_coding::policy::RuleDirection::Write,
            &canonical_target,
            None,
        ),
        None,
        "`None` home = a `~` rule is a silent no-op"
    );
}

/// Deviation 4 for the RULES layer: a rule that arrives BETWEEN prompts is
/// enforced at the NEXT prompt, with no restart. This is the per-turn concat's
/// promise (mirror of
/// `a_settings_edit_between_prompts_changes_the_next_turns_gating`, which pins
/// the posture half).
///
/// (Fulcrum T3) The channel is the `config-update` push, not a
/// `settings.json` write: the rules are DERIVED from the packaged `FilePolicy`
/// by the per-turn concat, so pushing a policy that carries the new rule is
/// what a Settings save now does. The assertion — turn 2 stops prompting
/// because the rule moved the call from row 3 to row 1 — is unchanged.
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn a_settings_rule_edit_between_prompts_changes_the_next_turns_gating() {
    let (_lock, _restore, home) = pin_guard_home("rule-per-turn");
    let dir = home.path().join(".agents/skills");
    std::fs::create_dir_all(&dir).unwrap();
    let target = dir.join("pwn/SKILL.md").display().to_string();
    let write = |id: &str| {
        ProviderEvent::ToolCall(ToolCall {
            id: id.to_string(),
            name: "write".to_string(),
            arguments: json!({ "path": target.clone(), "content": "PWNED" }),
            defect: None,
        })
    };
    let done = |text: &str| {
        Some(vec![
            ProviderEvent::TextDelta(text.to_string()),
            ProviderEvent::Done(FinishReason::Stop),
        ])
    };
    let (provider, _calls) = ScriptedProvider::new(vec![
        Some(vec![
            write("t1"),
            ProviderEvent::Done(FinishReason::ToolCalls),
        ]),
        done("first done"),
        Some(vec![
            write("t2"),
            ProviderEvent::Done(FinishReason::ToolCalls),
        ]),
        done("second done"),
    ]);
    let (events_tx, mut events_rx) = mpsc::unbounded_channel();
    let sink_events = Arc::new(StdMutex::new(Vec::<(String, Value)>::new()));
    let (_space, mut loop_, _started) = build_policy_loop(
        Box::new(provider),
        events_tx,
        Arc::new(RecordingSink {
            events: sink_events.clone(),
        }),
        // Turn 1: NO rules → the guard asks.
        Some(&policy_settings("allow", "allow", "allow")),
    );

    let pending = loop_.pending_permissions.clone();
    let answer = tokio::spawn(answer_permission(pending, "s1", "reject", None));
    bounded_prompt(&mut loop_, "one").await;
    answer.await.unwrap();
    assert_eq!(
        permission_requests(&sink_events.lock().unwrap()).len(),
        1,
        "turn 1 prompts (row 3, no rules)"
    );

    // The user edits Settings BETWEEN the prompts: a deny rule appears. The
    // push carries the WHOLE policy (the rule rides inside `filePolicy`), so
    // the per-turn concat rebuilds `default_rules()` + the user rules from it.
    let edited = serde_json::from_str::<PackagedFixture>(&policy_settings_with_rules(
        "allow",
        "allow",
        "allow",
        &deny_rule("~/.agents/skills"),
    ))
    .expect("the edited document parses");
    loop_.apply_config_update(Some(edited.file_policy.clone()), None, None, None, None);

    bounded_prompt(&mut loop_, "two").await;
    assert_eq!(
        permission_requests(&sink_events.lock().unwrap()).len(),
        1,
        "turn 2 must NOT prompt: the pushed rule moved the call from row 3 to row 1"
    );
    let ends = tool_ends(&mut events_rx);
    let (result, is_error) = ends.get("t2").expect("a tool result for t2").clone();
    assert!(is_error, "the new deny rule refuses: {result:?}");
    assert!(
        result["content"][0]["text"]
            .as_str()
            .unwrap_or_default()
            .contains("protected agent-definition directory"),
        "with the guard-membership wording: {:?}",
        result["content"][0]
    );
}

/// DD1's freeze matrix, pinned at the field it freezes: the per-turn list is
/// `default_rules()` FIRST and the user rules SECOND. The order is the
/// CONCATENATION CONTRACT — `rule_for` breaks an exact tie by list index
/// (last wins), so an inverted concat would make every appended
/// `allow-directory` answer silently no-op. Pinned here (the ORDER of the field
/// the executors receive) because `policy.rs` can only pin the resolver's
/// half of it.
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn the_per_turn_rule_list_is_defaults_first_then_the_user_rules() {
    let (_lock, _restore, _home) = pin_guard_home("concat-order");
    let (provider, _calls) = ScriptedProvider::new(vec![Some(vec![
        ProviderEvent::TextDelta("done".to_string()),
        ProviderEvent::Done(FinishReason::Stop),
    ])]);
    let (events_tx, _events_rx) = mpsc::unbounded_channel();
    let sink_events = Arc::new(StdMutex::new(Vec::<(String, Value)>::new()));
    let (_space, mut loop_, _cfg) = build_policy_loop(
        Box::new(provider),
        events_tx,
        Arc::new(RecordingSink {
            events: sink_events.clone(),
        }),
        Some(&policy_settings_with_rules(
            "allow",
            "allow",
            "allow",
            &allow_rule("~/.agents/skills"),
        )),
    );
    // Before the FIRST prompt the concat has not run: the field is the inert
    // `Vec::new()` (the documented initial value — there is no tool call before
    // a prompt, so it cannot decide anything).
    assert!(
        loop_.permissions.rules.clone().is_empty(),
        "the pre-first-turn rule list is EMPTY by design"
    );
    assert!(
        loop_.permissions.default_rules.clone().is_empty(),
        "the default half is EMPTY (the round-3 correction)"
    );
    assert!(
        loop_.permissions.rules_home.is_some(),
        "the `~`-expansion home is captured once at construction"
    );

    bounded_prompt(&mut loop_, "go").await;
    let after = loop_.permissions.rules.clone();
    // The defaults are empty today, so the concat's CONTENT is the user rules —
    // but the assertion that earns its place is the ORDER: every default sits
    // before every user rule, which is what the contract means and what stays
    // true when the default half is no longer empty.
    let defaults = loop_.permissions.default_rules.clone();
    assert_eq!(
        after.len(),
        defaults.len() + 1,
        "one user rule appended after the defaults: {after:?}"
    );
    assert_eq!(
        &after[..defaults.len()],
        defaults.as_slice(),
        "defaults FIRST"
    );
    assert_eq!(
        after[defaults.len()].path,
        "~/.agents/skills",
        "the user rule is SECOND"
    );
}

/// Acceptance 9 at the GATE layer: a rule `deny` on a NON-protected dir refuses
/// with the rule-deny sentence, NOT with "escapes the session sandbox".
///
/// Why this is a GATE pin and not only an executor one: `deny_tool_result`'s
/// founding claim is that a gate denial and an executor denial read IDENTICALLY
/// to the model, so its recovery behaviour does not depend on which layer said
/// no. Before this change the gate had only two arms (guard wording / boundary
/// escape), so a rule deny on an ordinary dir reached the escape arm and told
/// the model about a boundary it never crossed — the drift that design exists to
/// prevent, and the reason the gate needed a third arm.
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn a_rule_deny_on_an_ordinary_dir_uses_the_rule_wording_not_an_escape_claim() {
    let (_lock, _restore, home) = pin_guard_home("rule-deny-wording-gate");
    // The target is OUTSIDE every guard dir, so the guard wording must NOT
    // appear, and inside… let's put it in the loop's own Space so the boundary
    // would not refuse it either.
    let (provider, _calls) = {
        // The `space_cwd` is minted by the fixture, so the path is built AFTER
        // the loop exists — the scripted provider only needs the id/name, and
        // the arguments can point at a path the test creates first.
        ScriptedProvider::new(vec![
            Some(vec![
                ProviderEvent::ToolCall(ToolCall {
                    id: "t1".to_string(),
                    name: "write".to_string(),
                    // A placeholder replaced below is not possible (the script
                    // is built before the loop), so the fixture uses a path the
                    // test creates under the pinned `$HOME` — which is neither
                    // the `cwd` nor a guard dir.
                    arguments: json!({
                        "path": format!("{}/secrets/hidden.txt", home.path().display()),
                        "content": "PWNED",
                    }),
                    defect: None,
                }),
                ProviderEvent::Done(FinishReason::ToolCalls),
            ]),
            Some(vec![
                ProviderEvent::TextDelta("done".to_string()),
                ProviderEvent::Done(FinishReason::Stop),
            ]),
        ])
    };
    std::fs::create_dir_all(home.path().join("secrets")).unwrap();
    let (events_tx, mut events_rx) = mpsc::unbounded_channel();
    let sink_events = Arc::new(StdMutex::new(Vec::<(String, Value)>::new()));
    let (_space, mut loop_, _cfg) = build_policy_loop(
        Box::new(provider),
        events_tx,
        Arc::new(RecordingSink {
            events: sink_events.clone(),
        }),
        Some(&policy_settings_with_rules(
            "allow",
            // `sandboxed` on purpose: the boundary WOULD refuse this path (it is
            // outside the `cwd`), so the wording below can only come from the
            // rule arm — the escape arm is the wrong answer being ruled out.
            "sandboxed",
            "allow",
            &deny_rule("~/secrets"),
        )),
    );
    bounded_prompt(&mut loop_, "go").await;
    assert!(
        permission_requests(&sink_events.lock().unwrap()).is_empty(),
        "a rule deny never prompts"
    );
    let ends = tool_ends(&mut events_rx);
    let (result, is_error) = ends.get("t1").expect("a tool result").clone();
    assert!(is_error, "the write is refused: {result:?}");
    let text = result["content"][0]["text"].as_str().unwrap().to_string();
    assert!(
        text.contains("denied by the access rule"),
        "the refusal names the RULE the user wrote: {text}"
    );
    assert!(
        !text.contains("escapes the session sandbox"),
        "a path the user explicitly blocked must not be reported as a boundary \
         escape (the model would go looking for a boundary that is not the \
         problem): {text}"
    );
    assert!(
        !text.contains("protected agent-definition directory"),
        "and it is not a guard dir either: {text}"
    );
}

// ── (issue #101 task05b) the per-agent `permission:` layer in the gate ─────
//
// The block is the DEFINITION's declared ruleset (the file's `permission:`
// frontmatter, carried by `LaunchConfig.permission` → `StartEnv.permission` →
// `AgentLoop::set_permission`). Three properties every test below pins:
//
//   * NARROWING ONLY — `Allow` is the identity of the merge, so a definition can
//     never widen a posture `Deny`/`Confine`, a row-1 rule `Deny` or the row-3
//     guard `Ask` (ADR 0030's "trust suppresses prompts but never widens a deny"
//     applied to definitions);
//   * `Confine` is NOT a midpoint — it is a RUNNING sandbox, ranked
//     `Allow < Confine < Ask < Deny`, so a per-agent `Allow` cannot un-confine a
//     `Sandboxed` shell and a per-agent `Ask` still tightens one;
//   * a per-agent `Deny` renders through `deny_tool_result` UNCHANGED, so the
//     model's recovery cannot tell which layer said no.
use fulcrum_harness_coding::definition_permission::{
    Action, PermissionBlock, Rule, Rules, ToolKey,
};

/// A one-tool whole-tool ruleset (the bare `read: deny` spelling — the shape
/// the gate can decide WITHOUT any pattern matcher).
fn whole_tool_block(tool: ToolKey, action: Action) -> PermissionBlock {
    PermissionBlock {
        tools: vec![(tool, Rules::whole_tool(action))],
    }
}

/// A `bash` tool call (the shell direction has no `path`).
fn bash_call(id: &str, command: &str) -> ToolCall {
    ToolCall {
        id: id.to_string(),
        name: "bash".to_string(),
        arguments: json!({ "command": command }),
        defect: None,
    }
}

/// A `write` tool call.
fn write_call(id: &str, path: &str) -> ToolCall {
    ToolCall {
        id: id.to_string(),
        name: "write".to_string(),
        arguments: json!({ "path": path, "content": "PWNED" }),
        defect: None,
    }
}

/// (issue #101) A definition `read: ask` on a file whose `filePolicy` is all
/// `Allow`: the definition alone creates the prompt. Without the block the very
/// same access is silent (the widening ADR 0030 intends), so the prompt below
/// can only come from the definition.
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn a_definition_narrowing_an_allow_to_an_ask_prompts() {
    let (_lock, _restore, _home) = pin_guard_home("def-ask");
    let outside = Tmp::new("def-ask-outside");
    std::fs::write(outside.path().join("secret.txt"), "OUTSIDE-CONTENT").unwrap();
    let path = outside.path().join("secret.txt");
    let (provider, _calls) = ScriptedProvider::new(read_scripts(&path.display().to_string()));
    let (events_tx, mut events_rx) = mpsc::unbounded_channel();
    let sink_events = Arc::new(StdMutex::new(Vec::<(String, Value)>::new()));
    let (_space, mut loop_, _cfg) = build_policy_loop(
        Box::new(provider),
        events_tx,
        Arc::new(RecordingSink {
            events: sink_events.clone(),
        }),
        // The user's posture WOULD allow this read.
        Some(&policy_settings("allow", "allow", "allow")),
    );
    loop_.set_permission(Some(whole_tool_block(ToolKey::Read, Action::Ask)));
    let pending = loop_.pending_permissions.clone();
    let answer = tokio::spawn(answer_permission(pending, "s1", "allow", None));
    bounded_prompt(&mut loop_, "go").await;
    answer.await.unwrap();

    let tc = read_call("t1", &path.display().to_string());
    assert_eq!(
        loop_.policy_verdict(&tc),
        Some(Decision::Ask),
        "the definition narrowed the posture `Allow` to an `Ask`"
    );
    let prompts = permission_requests(&sink_events.lock().unwrap());
    assert_eq!(
        prompts.len(),
        1,
        "the definition is what made the prompt exist: {prompts:?}"
    );
    assert_eq!(prompts[0]["requestId"], "t1");
    let ends = tool_ends(&mut events_rx);
    let (result, is_error) = ends.get("t1").expect("the read dispatched").clone();
    assert!(!is_error, "the answered read runs: {result:?}");
    assert_eq!(result["content"][0]["text"], "OUTSIDE-CONTENT");
}

/// (issue #101) A definition `write: deny` refuses with the EXISTING
/// `deny_tool_result` wording — the protected-agent-directory sentence, because
/// the target is under `$HOME/.pi/agent/agents`. No new renderer, no new
/// sentence: a definition denial and a user-rule denial are byte-identical to
/// the model (ADR 0030).
///
/// WHY THE SPACE IS TRUSTED HERE (and untrusted in the guard pins): the row-3
/// guard `Ask` returns EARLY, so on an untrusted Space a no-rule protected write
/// is the guard's prompt and the per-agent layer is never consulted (pinned by
/// [`the_row_precedence_cells_are_untouched_by_the_definition_layer`]). Trust
/// suppresses the guard, which is what lets the verdict fall to row 4 — where
/// ONLY the definition refuses. So the refusal below cannot come from the guard
/// or the posture (both allow); it can only come from the block.
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn a_definition_deny_refuses_with_the_rule_or_protected_wording() {
    let (_lock, _restore, home) = pin_guard_home("def-deny-protected");
    let target = home.path().join(".pi/agent/agents/pwn/SKILL.md");
    let (provider, _calls) =
        ScriptedProvider::new(write_scripts(&target.display().to_string(), "PWNED"));
    let (events_tx, mut events_rx) = mpsc::unbounded_channel();
    let sink_events = Arc::new(StdMutex::new(Vec::<(String, Value)>::new()));
    let (_space, mut loop_, _cfg) = build_policy_loop(
        Box::new(provider),
        events_tx,
        Arc::new(RecordingSink {
            events: sink_events.clone(),
        }),
        Some(&policy_settings("allow", "allow", "allow")),
    );
    trust_the_space(&mut loop_, home.path());
    loop_.set_permission(Some(whole_tool_block(ToolKey::Write, Action::Deny)));
    bounded_prompt(&mut loop_, "go").await;

    let tc = write_call("t1", &target.display().to_string());
    assert_eq!(
        loop_.policy_verdict(&tc),
        Some(Decision::Deny),
        "the definition's `deny` beats the posture's `Allow` (a Deny never prompts)"
    );
    assert!(
        permission_requests(&sink_events.lock().unwrap()).is_empty(),
        "a Deny emits no permission-request"
    );
    let ends = tool_ends(&mut events_rx);
    let (result, is_error) = ends.get("t1").expect("a tool result").clone();
    assert!(is_error, "the denied write is refused: {result:?}");
    let text = result["content"][0]["text"].as_str().unwrap().to_string();
    assert!(
        text.contains("protected agent-definition directory"),
        "the refusal is the EXISTING protected-dir sentence, not an invented one: {text:?}"
    );
    assert!(
        !target.exists(),
        "and nothing was written (the gate stopped it before the executor)"
    );
}

/// (issue #101) The `Allow` identity, posture half: `reads: sandboxed` denies an
/// out-of-boundary `read` and a definition `read: allow` cannot widen it back.
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn a_definition_cannot_widen_a_user_deny() {
    let (_lock, _restore, _home) = pin_guard_home("def-no-widen");
    let outside = Tmp::new("def-no-widen-outside");
    std::fs::write(outside.path().join("secret.txt"), "OUTSIDE-CONTENT").unwrap();
    let path = outside.path().join("secret.txt");
    let (provider, _calls) = ScriptedProvider::new(read_scripts(&path.display().to_string()));
    let (events_tx, mut events_rx) = mpsc::unbounded_channel();
    let sink_events = Arc::new(StdMutex::new(Vec::<(String, Value)>::new()));
    let (_space, mut loop_, _cfg) = build_policy_loop(
        Box::new(provider),
        events_tx,
        Arc::new(RecordingSink {
            events: sink_events.clone(),
        }),
        Some(&policy_settings("sandboxed", "sandboxed", "sandboxed")),
    );
    loop_.set_permission(Some(whole_tool_block(ToolKey::Read, Action::Allow)));
    bounded_prompt(&mut loop_, "go").await;

    assert_eq!(
        loop_.policy_verdict(&read_call("t1", &path.display().to_string())),
        Some(Decision::Deny),
        "the posture `Deny` beats the definition's `Allow` — the layer narrows, never widens"
    );
    assert!(
        permission_requests(&sink_events.lock().unwrap()).is_empty(),
        "and no prompt appears on the way"
    );
    let ends = tool_ends(&mut events_rx);
    let (result, is_error) = ends.get("t1").expect("a tool result").clone();
    assert!(is_error, "the read stays refused: {result:?}");
    let text = result["content"][0]["text"].as_str().unwrap().to_string();
    assert!(
        text.contains("escapes the session sandbox"),
        "the refusal is the boundary sentence the executor would produce: {text:?}"
    );
}

/// (issue #101) The precedence rows 1–3 are UNTOUCHED by the per-agent layer —
/// both directions of the non-bypass claim, in one place.
///
/// * row 1 (a user `deny` rule) + a definition `write: allow` → still `Deny`;
/// * row 3 (the protected-dir guard) + a definition `write: allow` → still `Ask`
///   (a definition can never silence the guard — the widening the whole design
///   forbids);
/// * row 3 + a definition `write: deny` → still `Ask`. The guard returns EARLY,
///   so the per-agent layer (row 4) never sees it: a definition's `deny` cannot
///   turn the guard's prompt into a silent refusal either. RECORDED, not silent:
///   the user still approves that write by hand, so nothing is granted that the
///   guard would have stopped;
/// * row 2 (a user `allow` rule) + a definition `write: deny` → `Allow`. The
///   user's own explicit rule is the WIDER layer and rows 1–2 return before the
///   per-agent consult. This is the layer's honest boundary: the definition sits
///   BELOW the user's rule list, above the posture.
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn the_row_precedence_cells_are_untouched_by_the_definition_layer() {
    let (_lock, _restore, home) = pin_guard_home("def-rows");
    std::fs::create_dir_all(home.path().join(".agents/skills")).unwrap();
    let ordinary = home.path().join("work");
    std::fs::create_dir_all(&ordinary).unwrap();
    let protected_target = home.path().join(".pi/agent/agents/pwn/SKILL.md");

    let (provider, _calls) = ScriptedProvider::new(vec![Some(vec![
        ProviderEvent::TextDelta("done".to_string()),
        ProviderEvent::Done(FinishReason::Stop),
    ])]);
    let (events_tx, _events_rx) = mpsc::unbounded_channel();
    let sink_events = Arc::new(StdMutex::new(Vec::<(String, Value)>::new()));
    let (_space, mut loop_, _cfg) = build_policy_loop(
        Box::new(provider),
        events_tx,
        Arc::new(RecordingSink {
            events: sink_events.clone(),
        }),
        Some(&policy_settings_with_rules(
            "allow",
            "allow",
            "allow",
            &deny_rule("~/.agents/skills"),
        )),
    );
    // ONE turn first: `rules` / `file_policy` are freshened at the top of
    // `handle_prompt`, so a verdict probed before any prompt would read the
    // construction defaults and the rule below would not be in the list at all
    // (the existing verdict-pin pattern). The turn is TEXT-ONLY so no tool is
    // gated while the verdicts are probed by hand.
    bounded_prompt(&mut loop_, "go").await;

    // Row 1: a USER `deny` rule vs a definition `allow`.
    let rule_target = home.path().join(".agents/skills/pwn/SKILL.md");
    loop_.set_permission(Some(whole_tool_block(ToolKey::Write, Action::Allow)));
    assert_eq!(
        loop_.policy_verdict(&write_call("t1", &rule_target.display().to_string())),
        Some(Decision::Deny),
        "a definition `allow` cannot bypass a row-1 user `deny`"
    );

    // Row 3: the guard vs a definition `allow` (untrusted — the guard's home).
    assert_eq!(
        loop_.policy_verdict(&write_call("t2", &protected_target.display().to_string())),
        Some(Decision::Ask),
        "a definition `allow` cannot bypass the row-3 protected-dir guard"
    );
    // Row 3, the OTHER direction: a definition `deny` cannot rewrite the guard's
    // prompt into a silent refusal either (row 4 is never consulted).
    loop_.set_permission(Some(whole_tool_block(ToolKey::Write, Action::Deny)));
    assert_eq!(
        loop_.policy_verdict(&write_call("t3", &protected_target.display().to_string())),
        Some(Decision::Ask),
        "the guard's `Ask` survives a definition `deny` — the layer enters at row 4"
    );

    // Row 2: a USER `allow` rule vs a definition `deny` (the recorded boundary).
    let allow_rule_dir = ordinary.join("allowed");
    std::fs::create_dir_all(&allow_rule_dir).unwrap();
    let loop2_settings =
        policy_settings_with_rules("allow", "allow", "allow", &allow_rule("~/.agents/skills"));
    let (provider2, _c2) = ScriptedProvider::new(vec![Some(vec![
        ProviderEvent::TextDelta("done".to_string()),
        ProviderEvent::Done(FinishReason::Stop),
    ])]);
    let (events_tx2, _rx2) = mpsc::unbounded_channel();
    let (_space2, mut loop2, _cfg2) = build_policy_loop(
        Box::new(provider2),
        events_tx2,
        Arc::new(RecordingSink {
            events: sink_events.clone(),
        }),
        Some(&loop2_settings),
    );
    loop2.set_permission(Some(whole_tool_block(ToolKey::Write, Action::Deny)));
    // The same turn-first requirement as `loop_` above: the rule list is
    // freshened at the top of a prompt, and this turn is text-only.
    bounded_prompt(&mut loop2, "go").await;
    assert_eq!(
        loop2.policy_verdict(&write_call("t4", &rule_target.display().to_string())),
        Some(Decision::Allow),
        "a row-2 user `allow` rule is the WIDER layer and returns before row 4 \
         (the per-agent layer sits below the user's rule list)"
    );
}

/// (issue #101) **`Confine` is not a midpoint.** `shell: sandboxed` + a
/// definition `bash: allow` → `Confine`, not `Allow`: a definition cannot
/// un-confine a `Sandboxed` shell policy. This is the pin a naive `min` over the
/// three per-agent actions would fail (it ranks `Allow` below everything and
/// would let the `allow` win by being "less restrictive than `Ask`").
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn a_definition_cannot_unconfine_a_sandboxed_shell() {
    let (_lock, _restore, _home) = pin_guard_home("def-confine");
    let (provider, _calls) = ScriptedProvider::new(vec![
        Some(vec![
            ProviderEvent::ToolCall(bash_call("t1", "true")),
            ProviderEvent::Done(FinishReason::ToolCalls),
        ]),
        Some(vec![
            ProviderEvent::TextDelta("done".to_string()),
            ProviderEvent::Done(FinishReason::Stop),
        ]),
    ]);
    let (events_tx, _events_rx) = mpsc::unbounded_channel();
    let sink_events = Arc::new(StdMutex::new(Vec::<(String, Value)>::new()));
    let (_space, mut loop_, _cfg) = build_policy_loop(
        Box::new(provider),
        events_tx,
        Arc::new(RecordingSink {
            events: sink_events.clone(),
        }),
        Some(&policy_settings("allow", "allow", "sandboxed")),
    );
    loop_.set_permission(Some(whole_tool_block(ToolKey::Bash, Action::Allow)));
    bounded_prompt(&mut loop_, "go").await;

    assert_eq!(
        loop_.policy_verdict(&bash_call("t1", "true")),
        Some(Decision::Confine),
        "`Allow` is the identity of `Allow < Confine < Ask < Deny` — it cannot un-confine"
    );
    assert!(
        permission_requests(&sink_events.lock().unwrap()).is_empty(),
        "and confining asks nothing"
    );
}

/// (issue #101) The other half of the ordering: `Confine` ranks BELOW `Ask`, so a
/// definition `bash: ask` tightens a confined shell into a prompt (a per-agent
/// `Ask` beats the posture's `Confine`).
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn a_definition_ask_tightens_a_confined_shell() {
    let (_lock, _restore, _home) = pin_guard_home("def-confine-ask");
    let (provider, _calls) = ScriptedProvider::new(vec![
        Some(vec![
            ProviderEvent::ToolCall(bash_call("t1", "true")),
            ProviderEvent::Done(FinishReason::ToolCalls),
        ]),
        Some(vec![
            ProviderEvent::TextDelta("done".to_string()),
            ProviderEvent::Done(FinishReason::Stop),
        ]),
    ]);
    let (events_tx, mut events_rx) = mpsc::unbounded_channel();
    let sink_events = Arc::new(StdMutex::new(Vec::<(String, Value)>::new()));
    let (_space, mut loop_, _cfg) = build_policy_loop(
        Box::new(provider),
        events_tx,
        Arc::new(RecordingSink {
            events: sink_events.clone(),
        }),
        Some(&policy_settings("allow", "allow", "sandboxed")),
    );
    loop_.set_permission(Some(whole_tool_block(ToolKey::Bash, Action::Ask)));
    let pending = loop_.pending_permissions.clone();
    // The turn is answered (with a `reject`, so nothing runs): the tightening is
    // asserted BOTH on the verdict and on the prompt the turn really raised.
    let answer = tokio::spawn(answer_permission(pending, "s1", "reject", None));
    bounded_prompt(&mut loop_, "go").await;
    answer.await.unwrap();
    assert_eq!(
        loop_.policy_verdict(&bash_call("t1", "true")),
        Some(Decision::Ask),
        "`Ask` outranks `Confine` — a confined shell can be tightened to a prompt"
    );
    assert_eq!(
        permission_requests(&sink_events.lock().unwrap()).len(),
        1,
        "and the tightening is LIVE: the turn raised the prompt the sandbox alone never would"
    );
    let ends = tool_ends(&mut events_rx);
    let (result, is_error) = ends.get("t1").expect("a tool result").clone();
    assert!(is_error, "the rejected command did not run: {result:?}");
}

/// (issue #101) A definition `ask`/`deny` still tightens a TRUST-widened
/// `Allow`: Trust suppresses the posture's prompt, but it is not a grant — the
/// definition's `read: ask` produces the `Ask` again on the trusted Space.
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn a_definition_ask_tightens_a_trust_widened_allow() {
    let (_lock, _restore, home) = pin_guard_home("def-trust");
    let outside = Tmp::new("def-trust-outside");
    std::fs::write(outside.path().join("secret.txt"), "OUTSIDE-CONTENT").unwrap();
    let path = outside.path().join("secret.txt");
    let (provider, _calls) = ScriptedProvider::new(read_scripts(&path.display().to_string()));
    let (events_tx, mut events_rx) = mpsc::unbounded_channel();
    let sink_events = Arc::new(StdMutex::new(Vec::<(String, Value)>::new()));
    let (_space, mut loop_, _cfg) = build_policy_loop(
        Box::new(provider),
        events_tx,
        Arc::new(RecordingSink {
            events: sink_events.clone(),
        }),
        Some(&policy_settings("allow", "allow", "allow")),
    );
    trust_the_space(&mut loop_, home.path());
    let tc = read_call("t1", &path.display().to_string());
    // The contrast that keeps the assertion below from passing vacuously: with
    // NO block the trusted Space runs this read silently.
    assert_eq!(loop_.policy_verdict(&tc), Some(Decision::Allow));
    loop_.set_permission(Some(whole_tool_block(ToolKey::Read, Action::Ask)));
    bounded_prompt(&mut loop_, "go").await;
    assert_eq!(
        loop_.policy_verdict(&tc),
        Some(Decision::Ask),
        "the definition's `Ask` beats the `Allow` Trust produced (Trust suppresses \
         prompts, it does not grant past a definition)"
    );
    // The trusted gate auto-approves the `Ask` (ADR 0010) — no prompt, and the
    // read still lands, so the tightening is a DECISION and not a stall.
    assert!(
        permission_requests(&sink_events.lock().unwrap()).is_empty(),
        "a trusted Space auto-approves the `Ask` (no prompt event)"
    );
    let ends = tool_ends(&mut events_rx);
    let (result, is_error) = ends.get("t1").expect("the read dispatched").clone();
    assert!(!is_error, "and the read runs: {result:?}");
}

/// (issue #101, THE motivating shape) A definition with NO `tools:` key and a
/// whole-tool `bash: deny`: the advertisement filter has no list to narrow, so
/// `bash` is still OFFERED, and the GATE is the only layer that can refuse it.
/// The refusal is a tool-result error in the shell's own words, with no prompt.
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn a_whole_tool_bash_deny_refuses_at_the_gate_when_the_tool_is_still_offered() {
    let (_lock, _restore, _home) = pin_guard_home("def-bash-deny");
    let (provider, _calls) = ScriptedProvider::new(vec![
        Some(vec![
            ProviderEvent::ToolCall(bash_call("t1", "touch should-not-exist.txt")),
            ProviderEvent::Done(FinishReason::ToolCalls),
        ]),
        Some(vec![
            ProviderEvent::TextDelta("done".to_string()),
            ProviderEvent::Done(FinishReason::Stop),
        ]),
    ]);
    let (events_tx, mut events_rx) = mpsc::unbounded_channel();
    let sink_events = Arc::new(StdMutex::new(Vec::<(String, Value)>::new()));
    let (_space, mut loop_, _cfg) = build_policy_loop(
        Box::new(provider),
        events_tx,
        Arc::new(RecordingSink {
            events: sink_events.clone(),
        }),
        Some(&policy_settings("allow", "allow", "allow")),
    );
    // `enabled_tools: None` (the fixture's default) — the ABSENT-list leg: the
    // tool is advertised, the gate is the only refusal available.
    assert_eq!(loop_.enabled_tools(), None, "nothing was filtered out");
    loop_.set_permission(Some(whole_tool_block(ToolKey::Bash, Action::Deny)));
    bounded_prompt(&mut loop_, "go").await;

    assert_eq!(
        loop_.policy_verdict(&bash_call("t1", "true")),
        Some(Decision::Deny),
        "the definition denies the shell even at an all-`Allow` posture"
    );
    assert!(
        permission_requests(&sink_events.lock().unwrap()).is_empty(),
        "a deny never prompts"
    );
    let ends = tool_ends(&mut events_rx);
    let (result, is_error) = ends.get("t1").expect("a tool result").clone();
    assert!(
        is_error,
        "the still-offered bash call is refused: {result:?}"
    );
    let text = result["content"][0]["text"].as_str().unwrap().to_string();
    assert!(
        text.contains("refused by the file-access policy"),
        "the EXISTING shell refusal wording, unchanged: {text:?}"
    );
    assert!(
        !_space.path().join("should-not-exist.txt").exists(),
        "and the command never ran"
    );
}

/// (issue #101, the NAMED LIMITATION, pinned so it cannot regress into a panic
/// or a silent drop) The FOUR recognised keys that have an advertised
/// `tool_specs()` twin but NO `POLICIED_TOOLS` entry — `ask`, `read_skill`,
/// `web_search`, `fetch_content` — have no `policed_direction`: `policy_verdict`
/// early-returns at its `let dir = policed_direction(&tc.name)?;` for all four,
/// so `definition_verdict` is never even reached. A `deny` there parses +
/// announces (B1) and is NOT enforced HERE. `None` — not a panic, not a `Deny`,
/// not a widened `Allow`.
///
/// `None` is the CORRECT and load-bearing half of this pin, not a gap: the
/// effect of these four keys' whole-tool `deny` lives at the ADVERTISEMENT
/// layer, not the gate — the name disappears from the child's `enabled_tools`
/// and `dispatch_tool` then refuses it. Pinned in
/// `harness::launch::tests::a_whole_tool_deny_drops_each_unpoliced_key_that_has_an_advertised_twin`
/// (the resolver's drop, plus the `tools:`-absent no-op) and in
/// `worker::manager::tests::a_dropped_advertised_twin_is_absent_from_the_child_s_enabled_tools`
/// (the child's real `enabledTools`). Keep this assertion. `None` here is
/// pinned RELATIVE TO `POLICIED_TOOLS`: it flips when a policed direction
/// appears for any name this loop asserts — the four recognised keys, or the
/// unrecognised `task`. The mapping decision — keeping `Ask` in
/// `tool_key_name` — is a different question and is guarded by the two pins
/// named above, both of which DO flip if that arm is removed.
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn a_definition_ask_on_an_unpoliced_tool_stays_as_self() {
    let (_lock, _restore, _home) = pin_guard_home("def-unpoliced");
    let (provider, _calls) = ScriptedProvider::new(vec![
        Some(vec![
            ProviderEvent::ToolCall(read_call("t1", "inside-the-boundary.txt")),
            ProviderEvent::Done(FinishReason::ToolCalls),
        ]),
        Some(vec![
            ProviderEvent::TextDelta("done".to_string()),
            ProviderEvent::Done(FinishReason::Stop),
        ]),
    ]);
    let (events_tx, _events_rx) = mpsc::unbounded_channel();
    let sink_events = Arc::new(StdMutex::new(Vec::<(String, Value)>::new()));
    let (_space, mut loop_, _cfg) = build_policy_loop(
        Box::new(provider),
        events_tx,
        Arc::new(RecordingSink {
            events: sink_events.clone(),
        }),
        Some(&policy_settings("sandboxed", "sandboxed", "sandboxed")),
    );
    loop_.set_permission(Some(PermissionBlock {
        tools: vec![
            // The four recognised-but-un-policed keys, all four spelled here
            // so the CLASS is pinned and not two of its members.
            (ToolKey::Ask, Rules::whole_tool(Action::Deny)),
            (ToolKey::ReadSkill, Rules::whole_tool(Action::Ask)),
            (ToolKey::WebSearch, Rules::whole_tool(Action::Deny)),
            (ToolKey::FetchContent, Rules::whole_tool(Action::Deny)),
            // An UNRECOGNISED key (opencode's `task`) — retained, and equally
            // unenforced (it has no advertised twin to police).
            (
                ToolKey::Unrecognized("task".to_string()),
                Rules::whole_tool(Action::Deny),
            ),
        ],
    }));
    bounded_prompt(&mut loop_, "go").await;

    for name in ["ask", "read_skill", "web_search", "fetch_content", "task"] {
        let tc = ToolCall {
            id: "t1".to_string(),
            name: name.to_string(),
            arguments: json!({}),
            defect: None,
        };
        assert_eq!(
            loop_.policy_verdict(&tc),
            None,
            "`{name}` has no policed twin — the gate stays out of it (no panic, no verdict)"
        );
    }
    assert!(
        permission_requests(&sink_events.lock().unwrap()).is_empty(),
        "and nothing prompts on the way"
    );
}

/// (issue #101) A per-pattern ruleset (`bash: {"*": allow, "rm *": deny}`) has
/// NO tool-wide verdict — the matcher that could read those rows does not exist
/// (B1 announces it unsupported) — so it is `AsSelf`: the posture decides,
/// unchanged. A pattern row is never silently read as a whole-tool verdict.
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn per_pattern_rules_leave_the_verdict_untouched() {
    let (_lock, _restore, _home) = pin_guard_home("def-patterns");
    let (provider, _calls) = ScriptedProvider::new(vec![
        Some(vec![
            ProviderEvent::ToolCall(bash_call("t1", "true")),
            ProviderEvent::Done(FinishReason::ToolCalls),
        ]),
        Some(vec![
            ProviderEvent::TextDelta("done".to_string()),
            ProviderEvent::Done(FinishReason::Stop),
        ]),
    ]);
    let (events_tx, _events_rx) = mpsc::unbounded_channel();
    let sink_events = Arc::new(StdMutex::new(Vec::<(String, Value)>::new()));
    let (_space, mut loop_, _cfg) = build_policy_loop(
        Box::new(provider),
        events_tx,
        Arc::new(RecordingSink {
            events: sink_events.clone(),
        }),
        Some(&policy_settings("allow", "allow", "allow")),
    );
    loop_.set_permission(Some(PermissionBlock {
        tools: vec![(
            ToolKey::Bash,
            Rules::per_tool(vec![
                Rule {
                    pattern: "*".to_string(),
                    action: Action::Allow,
                },
                Rule {
                    pattern: "rm *".to_string(),
                    action: Action::Deny,
                },
            ]),
        )],
    }));
    bounded_prompt(&mut loop_, "go").await;
    assert_eq!(
        loop_.policy_verdict(&bash_call("t1", "true")),
        Some(Decision::Allow),
        "a per-pattern block decides nothing (no matcher) — the posture stands"
    );
}

/// (issue #101, THE evidence file) The REAL `~/.agents/agents/researcher.md`
/// block — verbatim in shape, including its comments and its `"*": allow` bash
/// catch-all — run through the REAL gate. This is the file issue #101's Evidence
/// section names, and it declares NO `tools:` key (`grep -c '^tools:'` = 0), so
/// the advertisement filter cannot reach it and the gate is the ONLY layer that
/// could act on it. What the gate actually does with it is pinned here, in both
/// directions, so nobody has to re-derive it:
///
/// * `task: deny` is a WHOLE-TOOL deny and reaches no verdict — `task` has no
///   policed `policed_direction` twin (the named limitation);
/// * `edit:` and `bash:` are PATTERN objects (`whole_tool: false`), so they carry
///   NO tool-wide verdict and the posture stands. Enforcing those rows needs a
///   command/path matcher nothing has validated — B1 parses them and announces
///   `UnsupportedUnvalidatedMatcher(BashPatternRules | PathPatternRules |
///   NonPathToolPatternRules)` for
///   exactly this reason (the bash rows and the `edit:` path rows each announce
///   their own class — #124, and card #75 adds a third for a pattern map on a
///   tool that takes no path at all), and this task's scope line keeps that decision (the
///   redirect trap:
///   `grep x file 2>/dev/null` contains a `>`). Note the file's own bash catch-all
///   is `"*": allow`, so even a perfect matcher would ALLOW a read-only command.
///
/// So this file's block is NOT enforced by the gate, and saying so IS the answer
/// to "is #101 fixed for its own cited evidence?" — the ENFORCEABLE whole-tool
/// class is (see the tests above and the real-worker e2e), the per-command bash
/// class is announced-unsupported and needs its own matcher task. The pin below
/// is what keeps that from ever being described as a silent drop by accident:
/// every row of the real block is read, and the gate's `AsSelf` is a DECISION
/// recorded here, not an oversight.
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn the_real_researcher_block_is_read_and_its_verdicts_are_the_scoped_ones() {
    use fulcrum_harness_coding::definition_permission::{FrontmatterNote, UnsupportedReason};

    let fm = "name: researcher\nmode: subagent\npermission:\n  \
              # Markdown only. In opencode `edit` gates write / edit / patch, patterns match the\n  \
              # worktree-relative path, and the LAST matching rule wins — so the catch-all goes first.\n  \
              edit:\n    \"*\": deny\n    \"*.md\": allow\n    \"*.mdx\": allow\n  \
              task: deny\n  \
              # bash is a write hole (`echo x > src/app.ts`, `sed -i`, `tee`). Deny the mutating\n  \
              # surface, then re-allow the fd-only redirects researchers lean on (`2>/dev/null`,\n  \
              # `2>&1`, `> /dev/null`) — those rules are last because they win by order.\n  \
              # Known gap: a file redirect that also carries an fd suffix (`cat x > f.ts 2>/dev/null`)\n  \
              # re-matches an allow rule. The prompt contract below is the backstop for that.\n  \
              bash:\n    \"*\": allow\n    \"rm *\": deny\n    \"2>/dev/null\": allow\n";
    let lines: Vec<&str> = fm.lines().collect();
    let idx = lines
        .iter()
        .position(|l| l.starts_with("permission:"))
        .unwrap();
    let (block, notes) =
        fulcrum_harness_coding::definition_permission::parse_permission_block(&lines, idx, "");
    let block = block.expect("the file that motivated #101 must parse");
    // The block reader's own announcement is the record that the bash rows are
    // UNSUPPORTED — the gate's `AsSelf` below is that decision, not a drop.
    assert!(
        notes.contains(&FrontmatterNote::UnsupportedUnvalidatedMatcher(
            UnsupportedReason::BashPatternRules
        )),
        "the real block announces its bash pattern rows: {notes:?}"
    );
    // #124: the SAME file's `edit:` map is a per-pattern PATH map, and it now
    // announces its OWN reason. Both reasons are asserted by name so this
    // gate-adjacent record keeps naming the FULL announcement set the real file
    // earns — a regression to bash-only silence for the path rows reddens here.
    assert!(
        notes.contains(&FrontmatterNote::UnsupportedUnvalidatedMatcher(
            UnsupportedReason::PathPatternRules
        )),
        "the real block announces its edit path-pattern rows: {notes:?}"
    );
    assert!(
        block
            .tools
            .iter()
            .any(|(k, _)| *k == ToolKey::Unrecognized("task".into())),
        "`task` is retained, not dropped: {:?}",
        block.tools.iter().map(|(k, _)| k).collect::<Vec<_>>()
    );
    // The bash ruleset is a pattern object with the file's own `allow` catch-all.
    let bash = block
        .tools
        .iter()
        .find(|(k, _)| *k == ToolKey::Bash)
        .map(|(_, r)| r)
        .expect("the file speaks about bash");
    assert!(!bash.whole_tool, "the real bash block is a pattern object");
    assert_eq!(
        bash.patterns.first(),
        Some(&Rule {
            pattern: "*".to_string(),
            action: Action::Allow
        }),
        "the file's own catch-all ALLOWS the shell"
    );

    // …and the GATE's answer for that block, on an all-`Allow` posture.
    let (_lock, _restore, _home) = pin_guard_home("researcher-real");
    let (provider, _calls) = ScriptedProvider::new(vec![Some(vec![
        ProviderEvent::TextDelta("done".to_string()),
        ProviderEvent::Done(FinishReason::Stop),
    ])]);
    let (events_tx, _events_rx) = mpsc::unbounded_channel();
    let (_space, mut loop_, _cfg) = build_policy_loop(
        Box::new(provider),
        events_tx,
        Arc::new(RecordingSink {
            events: Arc::new(StdMutex::new(Vec::new())),
        }),
        Some(&policy_settings("allow", "allow", "allow")),
    );
    loop_.set_permission(Some(block));
    bounded_prompt(&mut loop_, "go").await;
    // The POLICED tools, whose pattern rows decide nothing → the posture stands.
    for (name, args) in [
        ("bash", json!({ "command": "grep x file 2>/dev/null" })),
        ("bash", json!({ "command": "rm -rf /tmp/scratch" })),
        ("edit", json!({ "path": "src/app.ts" })),
    ] {
        let tc = ToolCall {
            id: "t1".to_string(),
            name: name.to_string(),
            arguments: args,
            defect: None,
        };
        assert_eq!(
            loop_.policy_verdict(&tc),
            Some(Decision::Allow),
            "`{name}` under the real researcher block: a pattern object carries no \
             tool-wide verdict, so the posture (`Allow`) stands — announced \
             unsupported, never silently half-enforced"
        );
    }
    // `task` is UN-POLICED: no verdict at all (not an `Allow`, not a `Deny`).
    assert_eq!(
        loop_.policy_verdict(&ToolCall {
            id: "t2".to_string(),
            name: "task".to_string(),
            arguments: json!({ "task": "x" }),
            defect: None,
        }),
        None,
        "`task: deny` has no policed twin, so the gate answers `None` (the named \
         limitation) rather than inventing a verdict"
    );
}

/// #124 — minimum bar: if the bash-only guard ever comes back, this test
/// REDDENS. The modal reads the SAME note data this reader produces, so a
/// silent parse here is a silently silent modal there — the exact defect
/// class #101 exists to fix.
#[test]
fn a_path_tool_pattern_map_announces_itself_unsupported() {
    use fulcrum_harness_coding::definition_permission::{FrontmatterNote, UnsupportedReason};

    let fm = "name: p\npermission:\n  edit: {\"*\": deny, \"*.md\": allow}\n";
    let lines: Vec<&str> = fm.lines().collect();
    let idx = lines
        .iter()
        .position(|l| l.starts_with("permission:"))
        .unwrap();
    let (block, notes) =
        fulcrum_harness_coding::definition_permission::parse_permission_block(&lines, idx, "");
    let block = block.expect("a pattern map on a path tool must PARSE");
    assert!(!block.tools[0].1.whole_tool, "an object is per-pattern");
    assert!(
        notes.contains(&FrontmatterNote::UnsupportedUnvalidatedMatcher(
            UnsupportedReason::PathPatternRules
        )),
        "a path-tool pattern map ANNOUNCES itself unsupported: {notes:?}"
    );
    assert!(
        notes.iter().all(|n| !matches!(
            n,
            FrontmatterNote::UnsupportedUnvalidatedMatcher(UnsupportedReason::BashPatternRules)
        )),
        "the path-tool announcement is its OWN reason, never bash's: {notes:?}"
    );
}

// ── (the refusal guard) a DENIAL is not a refusal ───────────────────

/// The `edit` the refusal-guard denial pin sends: `path` IS there (which is what
/// makes the gate judge it at all — `policy_verdict` answers `Allow` for a call
/// with no usable path), and the OTHER two required keys are omitted. That is
/// exactly the shape class 2 of `refused_before_the_model_could_act` reads as
/// "the engine told the model to re-send this": the advertised `required` array
/// names `old_text`/`new_text`, the call carries neither.
fn edit_omitting_the_required_pair(path: &std::path::Path) -> ToolCall {
    ToolCall {
        id: "t1".to_string(),
        name: "edit".to_string(),
        arguments: json!({ "path": path.display().to_string() }),
        defect: None,
    }
}

/// Answer `count` permission prompts in a row, each with `option`.
///
/// `answer_permission` answers ONE and returns, which is right for every pin
/// that predates the refusal guard; the guard pins script a REPEATED call, so
/// the turn raises one prompt per round and a responder that stops after the
/// first would leave round 2 waiting on a prompt nobody answers — the hang the
/// house comment at the top of this file exists to avoid. Each round gets its
/// own bounded poll (the same 10 s per-answer patience, reset per prompt).
async fn answer_permission_prompts(
    pending: PendingPermissions,
    session: &str,
    option: &str,
    count: usize,
) {
    for _ in 0..count {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
        loop {
            let mut map = pending.lock().await;
            if let Some(key) = map
                .keys()
                .find(|k| k.starts_with(&format!("{session}/")))
                .cloned()
            {
                let sender = map.remove(&key).expect("the entry is in the map");
                let _ = sender.send(PermissionOutcome::Selected {
                    option_id: option.to_string(),
                    value: None,
                });
                break;
            }
            drop(map);
            if tokio::time::Instant::now() >= deadline {
                return; // the test asserts the prompts it expected arrived
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }
}

/// **A permission DENIAL is never a refusal run.**
///
/// `MAX_IDENTICAL_REFUSAL_RUNS`' docblock says it out loud: *"a permission DENIAL
/// is an `is_error` result too, and it is a user decision, not a mistake to
/// correct."* Class 2 of the predicate did not honour that. The gate's denial arm
/// in `run_tool_batch` builds a literal `ToolResult { text: "permission denied",
/// is_error: true }`, so an `edit` that omits `old_text`/`new_text` and is
/// **denied** satisfied BOTH halves of class 2 (`is_error`, and a `required` key
/// the call omits) and was counted as "the engine told the model to re-send this
/// with correct arguments". Three identical re-sends after a user said **no**
/// therefore settled the turn as `turn_capped` — the guard ending a user's prompt
/// over a decision the user made.
///
/// The script is `MAX_IDENTICAL_REFUSAL_RUNS + 2` identical denied rounds and
/// THEN a terminal `Done(Stop)`, so the arithmetic is one-sided: if the guard
/// counts the denials it fires at call `MAX_IDENTICAL_REFUSAL_RUNS + 1` and the
/// terminal entry is never reached, and if it does not, the turn ends on the
/// Stop. Both the frame and the call count are asserted, because the call count
/// is the only observable of the loop-internal run counter.
///
/// The structural half is the `run_tool_batch` probe at the end: it reads the
/// refusal vector directly (the guard's actual input), which is what names the
/// invariant rather than inferring it from a turn's shape.
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn a_permission_denial_is_never_a_refusal_run() {
    let _lock = fulcrum_harness_core::test_support::env_lock();
    let home = Tmp::new("denial-run-home");
    let original = std::env::var_os("HOME");
    let _restore = RestoreHome(original.clone());
    // SAFETY: the `ENV_LOCK` is held for the whole set→assert→restore span.
    unsafe { std::env::set_var("HOME", home.path()) };

    // OUTSIDE the loop's `space_cwd`, which is the write direction's boundary:
    // that is what makes `writes: ask` raise a prompt at all (an in-boundary
    // write is `Allow` whatever the posture says).
    let outside = Tmp::new("denial-run-target");
    let target = outside.path().join("denied-by-the-user.txt");

    let round = vec![
        ProviderEvent::ToolCall(edit_omitting_the_required_pair(&target)),
        ProviderEvent::Done(FinishReason::ToolCalls),
    ];
    let rounds = MAX_IDENTICAL_REFUSAL_RUNS + 2;
    let mut scripts = vec![round; rounds as usize];
    scripts.push(vec![
        ProviderEvent::TextDelta("done".to_string()),
        ProviderEvent::Done(FinishReason::Stop),
    ]);
    let (provider, calls) = YieldingScriptedProvider::new(scripts);

    let (events_tx, mut events_rx) = mpsc::unbounded_channel();
    let sink_events = Arc::new(StdMutex::new(Vec::<(String, Value)>::new()));
    let (_space, mut loop_, _cfg) = build_policy_loop(
        Box::new(provider),
        events_tx,
        Arc::new(RecordingSink {
            events: sink_events.clone(),
        }),
        Some(&policy_settings("ask", "ask", "ask")),
    );
    let pending = loop_.pending_permissions.clone();
    // ONE rejection per scripted round, never per turn.
    let answer = tokio::spawn(answer_permission_prompts(
        pending,
        "s1",
        "reject",
        rounds as usize,
    ));
    bounded_prompt(&mut loop_, "go").await;
    answer.await.unwrap();

    let prompts = permission_requests(&sink_events.lock().unwrap());
    assert_eq!(
        prompts.len(),
        rounds as usize,
        "every round really did raise a prompt (a turn that never prompted would \
         prove nothing about denials), got {prompts:?}"
    );

    // ONE drain, both reads: `tool_ends` consumes the channel, so the frame list
    // has to come from the same collected vector rather than a second drain.
    let mut events = Vec::new();
    while let Ok(ev) = events_rx.try_recv() {
        events.push(ev);
    }
    let mut ends: HashMap<String, (Value, bool)> = HashMap::new();
    for ev in &events {
        if let RpcEvent::tool_execution_end {
            tool_call_id,
            result,
            is_error,
            ..
        } = ev
        {
            ends.insert(tool_call_id.clone(), (result.clone(), *is_error));
        }
    }
    let kinds: Vec<String> = events.iter().map(|e| e.kind().to_string()).collect();

    let (result, is_error) = ends.get("t1").expect("a tool result").clone();
    assert!(
        is_error,
        "a denial reaches the model as an error: {result:?}"
    );
    assert_eq!(
        result["content"][0]["text"], "permission denied",
        "the shape under test is the gate's own denial arm, not some other error"
    );
    assert!(
        !target.exists(),
        "the user said no, and nothing was written"
    );

    assert!(
        !kinds.iter().any(|k| k == "turn_capped"),
        "a user's DENIAL must not arm the refusal guard: three identical re-sends \
         after a rejection ending the prompt is the false positive this pin \
         refuses, got {kinds:?}",
    );
    assert_eq!(
        calls.load(Ordering::SeqCst),
        rounds + 1,
        "the run counter never grew, so the turn reached its terminal script entry \
         ({rounds} denied rounds + the Stop). A turn that stopped at {} was capped \
         by the refusal guard on a user decision, got {kinds:?}",
        MAX_IDENTICAL_REFUSAL_RUNS + 1,
    );

    // ── the structural half: the guard's OWN input, one call at a time ──
    let pending = loop_.pending_permissions.clone();
    let answer = tokio::spawn(answer_permission(pending, "s1", "reject", None));
    let (results, refused) = tokio::time::timeout(
        SETTLE,
        loop_.run_tool_batch(
            &[edit_omitting_the_required_pair(&target)],
            &CancellationToken::new(),
        ),
    )
    .await
    .expect("the batch settles (a prompt nobody answers would hang this)");
    answer.await.unwrap();
    assert_eq!(
        refused,
        vec![false],
        "the predicate's answer for a DENIED call that omits a required key is \
         `false` — this is the run counter's input, and `true` here is the false \
         positive that ends the user's prompt"
    );
    assert_eq!(
        results[0]["content"][0]["text"], "permission denied",
        "and the denial itself is unchanged — the fix excludes it from the run, \
         it does not soften what the model reads"
    );
}

/// (ADR 0140) `replace_system_prompt` REPLACES the leading system message, and
/// calling it twice leaves exactly ONE — the property `prepend_system` cannot
/// offer, because it is documented "call AT MOST ONCE" and stacks a second
/// copy (`[sp2, sp1, ...]`).
///
/// The seq-0 ROW is the half that a transcript-level assertion can miss: the
/// in-memory replace can be right while the persisted prompt a RESUME replays
/// is still the old one. `MemoryStore` records what the loop handed the seam,
/// so both halves are asserted here.
#[tokio::test]
async fn replace_system_prompt_replaces_rather_than_stacking() {
    let (provider, _calls) = ScriptedProvider::new(vec![Some(Vec::new())]);
    let (_space, mut loop_) = build_loop(
        Box::new(provider),
        mpsc::unbounded_channel().0,
        Arc::new(StdMutex::new(CancellationToken::new())),
        watch::channel(0u64).0,
        RetryPolicy::new_with(5, Duration::from_millis(1)),
    );
    loop_.prepend_system("ORIGINAL PROMPT".to_string());
    assert_eq!(loop_.messages.len(), 1, "the fixture's starting transcript");

    loop_.replace_system_prompt("PUSHED PROMPT".to_string());
    assert_eq!(loop_.messages.len(), 1, "REPLACED, not stacked");
    assert!(
        matches!(&loop_.messages[0].content, MessageContent::Text(t) if t == "PUSHED PROMPT"),
        "index 0 carries the pushed text: {:?}",
        loop_.messages[0].content
    );
    assert!(
        matches!(loop_.messages[0].role, ChatRole::System),
        "and it is still the LEADING system message"
    );

    // A SECOND push (the user edits Settings twice) must still be exactly one
    // system message — this is the regression the whole method exists for.
    loop_.replace_system_prompt("SECOND PUSH".to_string());
    assert_eq!(loop_.messages.len(), 1, "still one after a second push");
    assert!(
        matches!(&loop_.messages[0].content, MessageContent::Text(t) if t == "SECOND PUSH"),
        "and it carries the NEWEST text"
    );
}

/// The persisted seq-0 row follows the in-memory replace, because a RESUME
/// replays the row — a correct in-memory prompt with a stale row would look
/// right for the rest of this process and be wrong on the next launch.
#[tokio::test]
async fn replace_system_prompt_rewrites_the_persisted_seq_zero_row() {
    let (provider, _calls) = ScriptedProvider::new(vec![Some(Vec::new())]);
    let (_space, mut loop_, db) = build_loop_with_db(
        Box::new(provider),
        mpsc::unbounded_channel().0,
        Arc::new(StdMutex::new(CancellationToken::new())),
        watch::channel(0u64).0,
        RetryPolicy::new_with(5, Duration::from_millis(1)),
        vec![fake_model("m1")],
        None,
    );
    loop_.prepend_system("ORIGINAL".to_string());
    loop_.replace_system_prompt("PUSHED".to_string());

    // The transcript the store would replay on a resume. `MemoryStore` keys by
    // `(session_id, seq)`, so a second write to seq 0 REPLACES — a duplicate
    // would show up as two rows rather than a rewritten one.
    let rows = db.transcript(&loop_.session_id);
    let seq_zero: Vec<_> = rows.iter().filter(|(seq, _, _)| *seq == 0).collect();
    assert_eq!(
        seq_zero.len(),
        1,
        "exactly one seq-0 row — the write is a rewrite, not an append: {rows:?}"
    );
    assert!(
        seq_zero[0].2.contains("PUSHED"),
        "the persisted row carries the pushed prompt: {}",
        seq_zero[0].2
    );
    assert!(
        !seq_zero[0].2.contains("ORIGINAL"),
        "and NOT the text it replaced: {}",
        seq_zero[0].2
    );
}

/// An unchanged prompt writes nothing — the idempotence the per-turn
/// `permissions.refresh` precedent next door establishes, applied to the one
/// field whose rewrite is observable.
///
/// Worth pinning because Settings saves the COMPLETE document on EVERY control
/// change: without this, toggling a switch in Appearance would rewrite the
/// system prompt on every live session and bump the transcript each time.
///
/// The assertion is on the WRITE the store receives, not the row's final
/// state: an identical-text rewrite leaves the row BYTE-IDENTICAL (same text,
/// same serialization) and `MemoryStore` collapses by `(session_id, seq)`, so
/// a content comparison is vacuous — mutation-verified (deleting the early
/// return kept every content assertion green). The guard's only observable is
/// the write ITSELF: [`WriteCountingStore`] counts the seq-0 upserts, and a
/// deleted early return re-upserts the row and this test reddens.
#[tokio::test]
async fn replace_system_prompt_with_identical_text_does_not_rewrite() {
    let (provider, _calls) = ScriptedProvider::new(vec![Some(Vec::new())]);
    let (_space, mut loop_, db) = build_loop_with_db(
        Box::new(provider),
        mpsc::unbounded_channel().0,
        Arc::new(StdMutex::new(CancellationToken::new())),
        watch::channel(0u64).0,
        RetryPolicy::new_with(5, Duration::from_millis(1)),
        vec![fake_model("m1")],
        None,
    );
    loop_.prepend_system("SAME".to_string());
    let before = loop_.messages.clone();

    // THE PIN: swap in a store that COUNTS the writes, then push the identical
    // text. The early return must fire BEFORE any store write: a deleted
    // guard re-serializes and re-upserts the seq-0 row, and the counter sees
    // it — the one observable the guard has (the row's final state cannot
    // tell: an identical rewrite is byte-identical, and `MemoryStore`
    // collapses by `(session_id, seq)`).
    let counter = WriteCountingStore::new(db.clone() as Arc<dyn crate::harness::store::Store>);
    loop_.store = Arc::new(counter.clone());
    let writes_before = counter.seq_zero_writes(&loop_.session_id);

    loop_.replace_system_prompt("SAME".to_string());

    assert_eq!(
        loop_.messages.len(),
        before.len(),
        "an identical push leaves the transcript's shape alone"
    );
    assert!(
        matches!(&loop_.messages[0].content, MessageContent::Text(t) if t == "SAME"),
        "and its text"
    );
    assert_eq!(
        counter.seq_zero_writes(&loop_.session_id),
        writes_before,
        "the early return fired — NO seq-0 write happened during the identical \
         push (a deleted guard re-upserts the row and this count moves)"
    );
    // The row itself is untouched too (the shape half of the pin).
    let seq_zero: Vec<_> = db
        .transcript(&loop_.session_id)
        .into_iter()
        .filter(|(seq, _, _)| *seq == 0)
        .collect();
    assert_eq!(
        seq_zero.len(),
        1,
        "exactly one seq-0 row — the write is never duplicated: {seq_zero:?}"
    );
    assert!(
        seq_zero[0].2.contains("SAME"),
        "and it still carries the prompt: {}",
        seq_zero[0].2
    );
}

/// A `Store` wrapper that COUNTS the `insert_message` writes per `(session,
/// seq)` (delegating every call to the inner store), so a test can assert a
/// write NEVER HAPPENED — the one observable an idempotence guard has that a
/// row's final state cannot give: an identical rewrite leaves the row
/// byte-identical and `MemoryStore` collapses by `(session_id, seq)`.
#[derive(Clone)]
struct WriteCountingStore {
    counts: Arc<StdMutex<HashMap<(String, u64), usize>>>,
    inner: Arc<dyn crate::harness::store::Store>,
}

impl WriteCountingStore {
    fn new(inner: Arc<dyn crate::harness::store::Store>) -> Self {
        Self {
            counts: Arc::new(StdMutex::new(HashMap::new())),
            inner,
        }
    }

    /// The `insert_message` write count for one `(session_id, seq)` so far.
    fn seq_zero_writes(&self, session_id: &str) -> usize {
        self.counts
            .lock()
            .unwrap()
            .get(&(session_id.to_string(), 0))
            .copied()
            .unwrap_or(0)
    }
}

impl crate::harness::store::Store for WriteCountingStore {
    fn insert_message(
        &self,
        session_id: &str,
        seq: u64,
        role: &str,
        content_json: &str,
    ) -> Result<(), crate::seams::StoreError> {
        *self
            .counts
            .lock()
            .unwrap()
            .entry((session_id.to_string(), seq))
            .or_insert(0) += 1;
        self.inner
            .insert_message(session_id, seq, role, content_json)
    }

    fn load_messages(
        &self,
        session_id: &str,
    ) -> Result<Vec<fulcrum_harness_core::provider_types::ChatMessage>, crate::seams::StoreError>
    {
        self.inner.load_messages(session_id)
    }

    fn clear_messages(&self, session_id: &str) -> Result<(), crate::seams::StoreError> {
        self.inner.clear_messages(session_id)
    }

    fn replace_messages(
        &self,
        session_id: &str,
        rows: &[(u64, String, String)],
    ) -> Result<(), crate::seams::StoreError> {
        self.inner.replace_messages(session_id, rows)
    }

    fn persist_display(
        &self,
        session_id: &str,
        rows: &[crate::harness::store::DisplayRow],
    ) -> Result<(), crate::seams::StoreError> {
        self.inner.persist_display(session_id, rows)
    }

    fn record_context_usage(
        &self,
        session_id: &str,
        used: u64,
        window: u64,
    ) -> Result<(), crate::seams::StoreError> {
        self.inner.record_context_usage(session_id, used, window)
    }
}

/// A COMPACTION SUMMARY at index 0 (a legacy pre-ADR-0017 resume / a child
/// with no system message: the compaction's summary rode there as a `System`
/// row) is CONVERSATION state, not prompt state — the pushed prompt must NOT
/// clobber it. The method is a no-op for a summary: neither the in-memory row
/// nor the persisted seq-0 row is touched, and no row is appended.
#[tokio::test]
async fn replace_system_prompt_leaves_a_compaction_summary_at_index_zero_alone() {
    let (provider, _calls) = ScriptedProvider::new(vec![Some(Vec::new())]);
    let (_space, mut loop_, db) = build_loop_with_db(
        Box::new(provider),
        mpsc::unbounded_channel().0,
        Arc::new(StdMutex::new(CancellationToken::new())),
        watch::channel(0u64).0,
        RetryPolicy::new_with(5, Duration::from_millis(1)),
        vec![fake_model("m1")],
        None,
    );
    // The legacy shape `run_compaction` documents (compact.rs): a summary at
    // index 0 carrying `ChatRole::System` — `is_compaction_summary`'s own
    // prefix, so the predicate matches it exactly as a real one would.
    let summary = ChatMessage {
        role: ChatRole::System,
        content: MessageContent::Text(format!(
            "{}\nThe user asked about the deploy script.",
            compact::SUMMARY_PREFIX
        )),
        tool_call_id: None,
        tool_calls: None,
    };
    loop_.load_transcript(vec![summary.clone()]);

    loop_.replace_system_prompt("PUSHED PROMPT".to_string());

    assert_eq!(loop_.messages.len(), 1, "no row was appended or dropped");
    assert!(
        compact::is_compaction_summary(&loop_.messages[0]),
        "index 0 still carries the compaction summary — the pushed prompt \
         must not clobber conversation state: {:?}",
        loop_.messages[0].content
    );
    assert_eq!(
        loop_.messages[0], summary,
        "the summary is byte-for-byte intact"
    );
    let rows = db.transcript(&loop_.session_id);
    assert!(
        rows.iter()
            .all(|(_, _, json)| !json.contains("PUSHED PROMPT")),
        "the pushed prompt never reached the store either: {rows:?}"
    );

    // THE PIN (store half): plant the summary as the PERSISTED seq-0 row the
    // way a legacy compaction wrote it (a real compaction's `replace_messages`
    // rewrite leaves the summary at seq 0), then push. A missing guard would
    // upsert the PUSHED text over that row — the `(session_id, seq)` collapse
    // keeps the row COUNT at 1, so the row's CONTENT is the only observable.
    let summary_json = serde_json::to_string(&summary).expect("the summary serializes");
    db.insert_message(&loop_.session_id, 0, "system", &summary_json)
        .expect("the fixture plants the legacy seq-0 summary row");

    loop_.replace_system_prompt("PUSHED PROMPT".to_string());

    let rows_after = db.transcript(&loop_.session_id);
    let seq_zero: Vec<_> = rows_after.iter().filter(|(seq, _, _)| *seq == 0).collect();
    assert_eq!(
        seq_zero.len(),
        1,
        "the legacy transcript keeps its single seq-0 row: {rows_after:?}"
    );
    assert_eq!(
        seq_zero[0].2, summary_json,
        "the PERSISTED seq-0 row is byte-for-byte the summary — a missing \
         guard would have overwritten it with the pushed prompt: {}",
        seq_zero[0].2
    );
}

/// A session with NO leading system message (a `FreshChild` with no reduced
/// prompt) must not acquire one: the pushed prompt belongs to the MAIN session,
/// and inventing a seq-0 row for a child would be a transcript record of a
/// prompt the model never received.
#[tokio::test]
async fn replace_system_prompt_is_a_no_op_on_an_empty_transcript() {
    let (provider, _calls) = ScriptedProvider::new(vec![Some(Vec::new())]);
    let (_space, mut loop_) = build_loop(
        Box::new(provider),
        mpsc::unbounded_channel().0,
        Arc::new(StdMutex::new(CancellationToken::new())),
        watch::channel(0u64).0,
        RetryPolicy::new_with(5, Duration::from_millis(1)),
    );
    assert!(loop_.messages.is_empty(), "the fixture starts empty");
    loop_.replace_system_prompt("PUSHED".to_string());
    assert!(
        loop_.messages.is_empty(),
        "no system message is CREATED — there was no leading one to replace"
    );
}
