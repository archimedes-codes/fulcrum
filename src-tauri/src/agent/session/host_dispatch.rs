//! Host-tool call dispatch on [`SessionManager`] (ADR 0102 / ADR 0117).
//!
//! Extracted from `router.rs` so the Worker event router stays below its size
//! baseline while keeping `WorkerInboundEvent::HostToolCall` dispatch and its
//! reply-address invariants (ADR 0117) isolated in one child module.

use serde_json::Value;

use crate::agent::diagnostics;
use crate::agent::host_tools::HostToolContext;
use crate::agent::tools::ToolResult;
use crate::agent::worker::Inbound;

use super::SessionManager;

impl SessionManager {
    /// Dispatch one `WorkerInboundEvent::HostToolCall` frame, computing the answer
    /// Supervisor-side and writing `Inbound::HostToolResponse` back to the
    /// originating Worker (never a subagent's parent delivery address — ADR 0117).
    pub(super) fn dispatch_host_tool_call(
        &self,
        session_id: &str,
        is_subagent: bool,
        request_id: String,
        origin_id: Option<String>,
        tool: String,
        params: Value,
    ) {
        // A HOST TOOL call (ADR 0102 / issue #183 D1): the Worker's `HostTool`
        // executor framed one call whose SUBSTANCE IS THE DESKTOP'S SQLite (or
        // desktop-owned services such as Mail), and the Supervisor computes the
        // answer HERE and never in the Worker — ADR 0025 makes this process the
        // sole SQLite writer.
        //
        // Internal machine call: do NOT call track_modal! The
        // `FetchRenderRequest` arm in `router.rs` is the shape template and this
        // arm copies its shape for the same reason — no modal, no UI, the answer
        // goes back over the wire. "Its shape" is that machine-call /
        // no-modal / Supervisor-computes-the-answer SHAPE ONLY — explicitly NOT
        // the render arm's REPLY ADDRESSING, which still falls back to the
        // delivery id (`unwrap_or(session_id)`) and is exactly what the rule
        // below forbids.
        //
        // A DELIVERY ADDRESS IS NOT A REPLY ADDRESS (ADR 0117 — the rule
        // survives the frame rename verbatim, and `task_reply_target` is
        // deliberately VOCABULARY-FREE so it does not have to be rewritten with
        // it). For a LIVE SUBAGENT the pump re-keys a child's frames to the
        // PARENT's session id (`pump.rs:91-102`), so `handle_for(session_id)`
        // hits the PARENT's handle, which has no such `request_id` and ignores
        // the frame while the child stays parked on a `oneshot` with no timeout.
        // The REPLY address is therefore the frame's ORIGIN id (`origin_id`).
        // Every path below that fails to answer records an always-on
        // `diagnostics` line.
        let db = self.driver.db.clone();
        let mail = self.mail_service.get().cloned();
        let wm = self.worker_manager.get().cloned();
        let origin_for_exec = origin_id.clone();
        let is_sub = is_subagent;
        // Decided BEFORE the spawn, so the early `return` below exits with
        // nothing spawned and nothing left parked on the Supervisor side.
        let reply_target = match task_reply_target(session_id, is_subagent, origin_id.as_deref()) {
            Some(target) => target,
            None => {
                diagnostics::record(&format!(
                    "host-tool-call: a Subagent frame for delivery {session_id} \
                     carried no origin id, request {request_id} - the answer \
                     was dropped"
                ));
                return;
            }
        };
        tokio::spawn(async move {
            // The executors answer `Result<ToolResult, String>` and the frame
            // carries exactly that, because the crate has no idea what a host
            // tool is and so cannot name a host tool's failure KIND.
            let result: Result<ToolResult, String> = match db {
                Some(db) => {
                    let ctx = HostToolContext { db, mail };
                    crate::agent::host_tools::run_with_ctx(
                        &ctx,
                        origin_for_exec.as_deref(),
                        is_sub,
                        &tool,
                        params,
                    )
                    .await
                }
                None => Err("Supervisor database not available".to_string()),
            };
            let Some(wm) = wm else {
                // The `OnceLock` was never wired — a Worker exists and is
                // parked on this answer, and NOTHING can ever deliver it.
                diagnostics::record(&format!(
                    "host-tool-response: no WorkerManager for request {request_id}"
                ));
                return;
            };
            let Some(handle) = wm.handle_for(&reply_target) else {
                diagnostics::record(&format!(
                    "host-tool-response: no Worker for session {reply_target}, \
                     request {request_id} — the answer was dropped"
                ));
                return;
            };
            let frame = Inbound::HostToolResponse {
                request_id: request_id.clone(),
                result,
            };
            if let Err(e) = handle.send_inbound_frame(frame) {
                diagnostics::record(&format!(
                    "host-tool-response: the answer for request {request_id} could \
                     not be sent: {e}"
                ));
            }
        });
    }
}

/// Where a host-tool answer must be delivered: the ORIGIN (the Worker that emitted
/// the frame), never the pump's delivery id. For a Subagent the delivery id is the
/// PARENT's, and answering it writes a correct `HostToolResponse` into the parent's
/// stdin, where the parent's per-Worker pending map has no such `request_id` and
/// ignores it exactly as its contract requires — the child then parks with no
/// bound. `None` means UNROUTABLE: a child frame with no origin must NOT fall back
/// (ADR 0117). A main session's delivery id IS its own id, so for a main frame the
/// delivery id is an identity, not a fallback.
///
/// This function is deliberately VOCABULARY-FREE — no parameter names a task, a
/// board or a tool — and that is what let ADR 0102 / issue #183 replace the
/// `TaskRequest` arm with the generic `HostToolCall` arm without touching the ADR
/// 0117 rule at all. Keep it that way: a future host tool reaches this same
/// function, and the first name that says `task` in here is the first sign the rule
/// is being re-narrowed to the frame family that prompted it.
///
/// A free function and not an inline `match` precisely so all three branches are
/// unit-testable: the positive "the answer reaches the child" case needs a real
/// `drives` entry, which only exists in the end-to-end (a child's `WorkerHandle`
/// is unreachable from a desktop unit test — `dispatch_subagent` is `pub(crate)`
/// in the crate and `WorkerHandle` exposes no accessor for frames written into a
/// Worker). What is testable here is the DECISION, and that is what this owns.
fn task_reply_target(delivery_id: &str, is_subagent: bool, origin: Option<&str>) -> Option<String> {
    match origin {
        Some(origin) => Some(origin.to_string()),
        None if is_subagent => None,
        None => Some(delivery_id.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use serde_json::{json, Value};
    use tempfile::TempDir;

    use super::*;
    use crate::agent::events::EventSink;
    use crate::agent::host_tools::{run_with_ctx, HostToolContext};
    use crate::agent::persist::TranscriptPersister;
    use crate::agent::session::router::tests::manager_seeded;
    use crate::agent::session::SessionManagerBuilder;
    use crate::agent::worker::client::WorkerInboundEvent;
    use crate::mail::MailService;
    use crate::storage::Db;

    struct NoopSink;
    impl EventSink for NoopSink {
        fn emit(&self, _event: &str, _payload: Value) {}
    }

    #[tokio::test]
    async fn builder_with_mail_service_wires_mail_into_session_manager_and_host_tool_context() {
        let dir = TempDir::new().expect("temp dir");
        let db = Arc::new(Db::open(&dir.path().join("archimedes.db")).expect("open db"));
        let sink: Arc<dyn EventSink> = Arc::new(NoopSink);
        let mail = Arc::new(MailService::open(dir.path(), sink.clone()).expect("open mail"));
        let persister = Arc::new(TranscriptPersister::new(db.clone()));

        let (manager, _wm) = SessionManagerBuilder::new(
            dir.path().to_path_buf(),
            db.clone(),
            sink.clone(),
            persister.clone(),
        )
        .with_mail_service(mail.clone())
        .build();

        let wired = manager
            .mail_service()
            .expect("mail service should be wired onto SessionManager");
        assert!(
            Arc::ptr_eq(&wired, &mail),
            "SessionManager::mail_service must return the exact Arc<MailService> passed to the builder"
        );

        let ctx = HostToolContext {
            db: db.clone(),
            mail: manager.mail_service(),
        };
        assert!(ctx.mail.as_ref().is_some_and(|m| Arc::ptr_eq(m, &mail)));
        let res = run_with_ctx(&ctx, None, false, "list_mailboxes", json!({})).await;
        assert!(
            res.is_ok(),
            "list_mailboxes via run_with_ctx should succeed: {res:?}"
        );

        let (unwired_manager, _wm2) =
            SessionManagerBuilder::new(dir.path().to_path_buf(), db, sink, persister).build();
        assert!(
            unwired_manager.mail_service().is_none(),
            "SessionManager without with_mail_service must report None"
        );
    }

    // ── The host-tool answer that never arrives (ADR 0117) ───────────────────
    //
    // A `HostToolCall` the arm cannot answer used to be SILENT three times over:
    // no `WorkerManager`, no `handle_for` hit, or a `send_inbound_frame` `Err` —
    // and the Worker sat parked on a `oneshot` with no timeout, which is how
    // `get_artifact` hung for 255m55s. What these cases own is the half only
    // `route_event` can prove: the REPLY ADDRESS, and the always-on
    // `diagnostics::record` on every non-answering path.
    //
    // The OTHER half of that failure class — the deadline on the board CALL —
    // moved with the code it bounds, to
    // `agent/host_tools/tests/verbs.rs`. Both of its cases keep their exact names
    // there (`a_board_call_still_running_at_the_deadline_…` and
    // `a_board_call_whose_blocking_task_died_…`), so the census sees two MOVES and
    // no loss.

    /// Restores the global diagnostics target to UNARMED on scope exit — INCLUDING
    /// on a panicking assertion, which the plain "call `init(None)` last" shape
    /// does not (`naming.rs`'s `DisableDiagnosticsOnExit`, same reason).
    struct DisableDiagnosticsOnExit;
    impl Drop for DisableDiagnosticsOnExit {
        fn drop(&mut self) {
            crate::agent::diagnostics::init(None);
        }
    }

    /// Read `diagnostics.log` until the line this channel is expected to have
    /// written lands. Bounded and self-proving: a line that never arrives returns
    /// `""` and reddens the caller's assertion, so this is a scheduling guard, not a
    /// sleep that manufactures a pass.
    ///
    /// It polls for the EXPECTED line and not merely for a non-empty file, and that
    /// is load-bearing rather than tidy: `diagnostics`'s target is ONE
    /// process-global directory, so a sibling test's orphaned task (a `naming.rs`
    /// pass whose spawned task outlives its own `env_lock` scope) can land its lines
    /// in this dir BEFORE ours does. A "first non-empty read" helper then returns a
    /// file that has nothing to do with this test, and the assertions redden for a
    /// reason that is not a defect.
    async fn diagnostics_log(log_dir: &std::path::Path, expected: &str) -> String {
        let path = log_dir.join(crate::agent::diagnostics::FILE_NAME);
        for _ in 0..500 {
            if let Ok(text) = std::fs::read_to_string(&path) {
                if text.contains(expected) {
                    return text;
                }
            }
            tokio::task::yield_now().await;
            tokio::time::sleep(std::time::Duration::from_millis(1)).await;
        }
        std::fs::read_to_string(&path).unwrap_or_default()
    }

    /// Only the lines THIS arm writes, so a sibling's line in the shared file can
    /// neither satisfy a positive assertion nor trip a negative one. The prefix is
    /// the arm's own, `host-tool-response:` — renamed with the frame, because a log
    /// line that says `task-response:` about a frame that is no longer a task
    /// request is a lie a supporter reads.
    fn host_tool_response_lines(content: &str) -> Vec<&str> {
        content
            .lines()
            .filter(|line| line.contains("host-tool-response:"))
            .collect()
    }

    /// The `#[allow(clippy::await_holding_lock)]` is INTENTIONAL (`naming.rs`'s
    /// precedent): the guard holds the process-global diagnostics target for the
    /// whole test, so a sibling's `diagnostics::init` cannot repoint it between
    /// the `route_event` and the read.
    #[allow(clippy::await_holding_lock)]
    #[tokio::test]
    async fn an_unanswerable_host_tool_call_records_a_diagnostic_naming_the_request_id() {
        // The lock is declared FIRST so it outlives both, and `_disable` LAST so it
        // drops FIRST (locals drop in reverse) — which is the order wanted: the
        // process-global target is cleared to UNARMED before the dir it names is
        // removed, so no sibling can resolve a target onto a deleted path.
        let _lock = crate::test_support::env_lock();
        let log_dir = crate::test_support::ScratchDir::in_env_temp("router-log-", "log");
        let _disable = DisableDiagnosticsOnExit;
        crate::agent::diagnostics::init(Some(log_dir.to_path_buf()));

        // `manager_seeded` never wires `worker_manager` (the `OnceLock` stays
        // unset), which is exactly the arm's first non-answering path — and one of
        // the five the ADR enumerates that produce the identical invisible hang.
        let (_dir, manager, _db, _emitted) =
            manager_seeded("router-host-tool-call-unanswerable-", &[]);
        manager.route_event(
            "sess-orphan",
            false,
            WorkerInboundEvent::HostToolCall {
                request_id: "task-req-42".to_string(),
                // A MAIN frame with no origin (a stale/foreign Worker binary): it
                // routes to its delivery id — an identity, not a fallback — and so
                // reaches the `wm`-missing path this test pins.
                session_id: None,
                // ANY name the Supervisor does not implement is fine here: the arm's
                // non-answering paths run BEFORE dispatch, so this row pins the
                // reply address and the diagnostics record, not the verb.
                tool: "list_board".to_string(),
                params: serde_json::json!({ "space_path": "/gone" }),
            },
        );

        let content = diagnostics_log(log_dir.path(), "task-req-42").await;
        let lines = host_tool_response_lines(&content);
        assert!(
            lines.iter().any(|line| line.contains("task-req-42")),
            "a dropped board answer is recorded in the always-on log, and the \
             `request_id` is what ties it back to the parked tool call — got \
             {content:?}"
        );
        assert!(
            lines
                .iter()
                .any(|line| line.contains("no WorkerManager for request task-req-42")),
            "the line names WHICH non-answering path fired (here: the unset \
             `worker_manager` `OnceLock`) — got {content:?}"
        );
        // The CONTENT rule (`diagnostics`'s module doc: ids and our own error
        // sentences only, never user content). The `task_id` inside `params` is an
        // argument the MODEL sent, so it must not ride along — and note this is now
        // a stronger pin than it was: the generic frame carries the whole params
        // OBJECT, so a `record` site that interpolated `params` would leak the
        // entire document a `write_artifact` call was carrying.
        assert!(
            !lines.iter().any(|line| line.contains("tsk_absent")),
            "no task id, no key, no prompt text at a `record` call site — got \
             {lines:?}"
        );
    }

    // ── The reply address (ADR 0117) ─────────────────────────────────────────

    /// The misroute, pinned at the level the bug lived at: the answer goes to the
    /// ORIGIN (`child-1`), and the value the arm used to use (`parent-1`, the
    /// pump's delivery id) is not what comes back.
    #[test]
    fn a_subagents_host_tool_call_is_answered_at_its_origin_and_not_its_delivery_id() {
        assert_eq!(
            task_reply_target("parent-1", true, Some("child-1")),
            Some("child-1".to_string()),
            "a Subagent's board answer must be addressed to the Worker that ASKED \
             for it; `parent-1` is the pump's UI-scope key and answering it is the \
             hang ADR 0117 records"
        );
    }

    /// THE ADR 0117 PIN. A child frame whose origin is absent is UNROUTABLE and
    /// must NOT fall back to the delivery id — a fallback here is precisely the
    /// misroute, wearing the costume of a defensive default. This test reddens the
    /// instant anyone writes one.
    #[test]
    fn a_subagent_frame_with_no_origin_is_never_routed_to_the_delivery_id() {
        assert!(
            task_reply_target("parent-1", true, None).is_none(),
            "`None` means UNROUTABLE, not \"use the delivery id\": for a Subagent \
             the delivery id is the PARENT's, so falling back re-creates the \
             255m55s hang this whole change exists to kill"
        );
    }

    /// The third branch, and the reason the arm is not simply `origin.unwrap()`:
    /// a MAIN session's delivery id IS its own id, so routing a main frame with no
    /// origin field to the delivery id is an IDENTITY, not a fallback.
    #[test]
    fn a_main_frame_with_no_origin_routes_to_its_delivery_id_because_they_are_the_same_id() {
        assert_eq!(
            task_reply_target("main-1", false, None),
            Some("main-1".to_string()),
            "for a main frame delivery id == origin id, so this is an identity"
        );
    }

    /// The unroutable child is VISIBLE, and the line names the `request_id` so a
    /// supporter can tie it to the parked tool call.
    #[allow(clippy::await_holding_lock)]
    #[tokio::test]
    async fn an_unroutable_host_tool_call_records_a_diagnostic_naming_the_request_id() {
        let _lock = crate::test_support::env_lock();
        let log_dir = crate::test_support::ScratchDir::in_env_temp("router-log-", "log");
        let _disable = DisableDiagnosticsOnExit;
        crate::agent::diagnostics::init(Some(log_dir.to_path_buf()));

        // `is_subagent: true` + `session_id: None` — a child frame with no origin.
        let (_dir, manager, _db, _emitted) =
            manager_seeded("router-host-tool-call-unroutable-", &[]);
        manager.route_event(
            "parent-of-orphan",
            true,
            WorkerInboundEvent::HostToolCall {
                request_id: "task-req-77".to_string(),
                session_id: None,
                // ANY name the Supervisor does not implement is fine here: the arm's
                // non-answering paths run BEFORE dispatch, so this row pins the
                // reply address and the diagnostics record, not the verb.
                tool: "list_board".to_string(),
                params: serde_json::json!({ "space_path": "/gone" }),
            },
        );

        let content = diagnostics_log(log_dir.path(), "task-req-77").await;
        let lines: Vec<&str> = content
            .lines()
            .filter(|line| line.contains("host-tool-call:"))
            .collect();
        assert!(
            lines.iter().any(|line| line.contains("task-req-77")),
            "an UNROUTABLE board answer is recorded in the always-on log, and the \
             `request_id` is what ties it back to the parked tool call — got \
             {content:?}"
        );
        assert!(
            lines
                .iter()
                .any(|line| line.contains("no origin id") && line.contains("was dropped")),
            "the line names WHICH path fired (no origin id ⇒ the answer was \
             dropped), not just that something went wrong — got {lines:?}"
        );
        assert!(
            !lines.iter().any(|line| line.contains("tsk_absent")),
            "no task id, no key, no prompt text at a `record` call site — got \
             {lines:?}"
        );
    }
}
