//! The VERB-BY-VERB behaviour half: that `mark_done` reaches the `Db` write, that a
//! refusal crosses as the model-facing sentence rather than a panic or an `Ok`, and
//! that the call deadline is provable.
//!
//! These are the cases that lived in `router.rs`'s inline `mod tests` as
//! `run_task_call_*`. They move here because the code they test moved — ADR 0113's
//! Mirror rule — and the router no longer owns any board logic. What the router's own
//! tests keep is the ROUTING (the reply address, the diagnostics on a miss), which is
//! the thing only `route_event` can prove.
//!
//! Non-vacuity, unchanged from the originals: swap the verb's `Db` method for another
//! and the case reddens; delete the `spawn_blocking` and the runtime's own "no reactor"
//! behaviour is not what catches it — the assertions on the returned payload are.
//!
//! WHAT IS NOT HERE ANY MORE, and it is the whole board half of this file: the eight
//! board / artifact verbs (`list_board`, `get_task`, `create_task`, `edit_task`,
//! `move_task`, `get_artifact`, `write_artifact`, `tag_task`) are gone from the
//! advertised surface, so their behaviour cases went with them. What stays is the
//! Session verb — `mark_done`, the one whose subject is the FRAME — and the two
//! deadline cases, which pin `exec::with_board_deadline` / `spawn_host_call` rather
//! than any particular verb.
//!
//! The ninth verb's cases are NOT here either: `specstream_search` is a production
//! child (`exec/search.rs`), so ADR 0113 gives it its own mirror, `tests/search.rs`.

use std::sync::Arc;

use serde_json::json;

use crate::agent::host_tools::{exec, run};
use crate::storage::Db;

/// A bare temp `Db`, the fixture every case below opens with.
///
/// It used to seed a card (a board read plus a `create_task`), because the cases it
/// served were board cases. With the board gone the only thing left to assert is the
/// Session row, so the fixture is the database and nothing else — a card-less fixture
/// is what makes the `mark_done` write's own answer the observation, instead of a
/// board read that no longer exists.
pub(super) fn seeded(prefix: &str) -> (crate::test_support::ScratchDir, Arc<Db>) {
    let dir = crate::test_support::ScratchDir::in_env_temp(prefix, "db");
    let db = Arc::new(Db::open(&dir.join("db.sqlite")).expect("a temp db opens"));
    (dir, db)
}

/// A recorded Session — the row `mark_done` writes.
fn record_session(db: &Db, id: &str) {
    db.record_session(&crate::agent::SessionInfo {
        session_id: id.to_string(),
        cwd: std::path::PathBuf::from("/tmp/proj"),
        capabilities: json!({ "piSessionId": id, "loadSession": true }),
        config_options: None,
        archived: false,
        title: None,
        context_usage: None,
        cost_usd: None,
        is_subagent: false,
    })
    .expect("record_session (the row the claim writes)");
}

/// Did the claim land? Read through the column the verb writes, RAW, because that is
/// the fact under test and nothing else in the system reports it back:
/// `SessionRow` deliberately carries no `ready` field (it is a crates.io-pinned type
/// and the readiness flag crosses no wire), so the read has to be the SQL itself.
fn session_claimed(db: &Db, id: &str) -> bool {
    let conn = db.conn.lock().expect("db mutex poisoned");
    conn.query_row(
        "SELECT ready FROM sessions WHERE id = ?1",
        rusqlite::params![id],
        |row| row.get::<_, i64>(0),
    )
    .map(|flag| flag != 0)
    .unwrap_or(false)
}

/// The text of a single-text-block result, for the assertions that read the
/// model-facing sentence rather than the payload.
///
/// `pub(super)` because `tests/search.rs` — the mirror child of the new
/// `exec/search.rs` — asserts model-facing sentences too, and a second copy of this
/// three-line reader would be a second owner of "what the model actually sees".
pub(super) fn text_of(result: &crate::agent::tools::ToolResult) -> String {
    match result.content.first() {
        Some(crate::agent::tools::ContentBlock::Text { text }) => text.clone(),
        other => panic!("expected a text block, got {other:?}"),
    }
}

#[tokio::test]
async fn an_unknown_tool_name_refuses_loudly_rather_than_parking() {
    let (_dir, db) = seeded("ht-verb-unknown-");

    // ADR 0102 §2.5: "The daemon answers, it does not shrug." Reaching this with a
    // name `exec::exec` does not handle means `host_tool_specs()` and the dispatch
    // drifted apart — advertised and unreachable, the one failure class this whole
    // refactor can hide. The honest answer names itself.
    let err = run(&db, None, false, "not_a_host_tool", json!({}))
        .await
        .expect_err("an unhosted name is a failure, never a silent park");
    assert!(
        err.contains("not_a_host_tool"),
        "the refusal names the tool — got {err}"
    );
}

#[tokio::test(start_paused = true)]
async fn a_board_call_still_running_at_the_deadline_answers_an_io_error_naming_the_verb() {
    let err = exec::with_board_deadline(
        "mark_done",
        std::future::pending::<Result<serde_json::Value, crate::storage::HostToolError>>(),
    )
    .await
    .expect_err("a board call still running at the deadline is an error, never silence");
    let sentence = err.to_string();
    assert!(
        sentence.contains("mark_done") && sentence.contains("timed out"),
        "the sentence names the VERB and the expiry — the model reads this verbatim \
         and must be able to tell which call died — got {err:?}"
    );
    // The duration is a LITERAL on purpose. The other spelling —
    // `contains(&format!("{HOST_CALL_TIMEOUT:?}"))` — rebuilds the expected
    // substring from the SAME const the production sentence interpolates, so the two
    // can never disagree and the assertion is tautological; only a literal can fail
    // here (and `30s` is what that const renders as). And the literal is the WHOLE
    // PHRASE and not bare `"30s"`: a bare `30s` is a substring of `130s` and `230s`,
    // so it would still pass if the const were lengthened past the value this doc
    // argues for. Pinning `"timed out after 30s"` pins the sentence AND the number in
    // one assertion. (This is the spelling `main` carried; the move to `host_tools`
    // briefly dropped it to bare `"30s"` and a const of `from_secs(130)` then passed
    // this test — the measurement that put the whole phrase back.)
    assert!(
        sentence.contains("timed out after 30s"),
        "the sentence names the DURATION too, so a supporter can tell a wedged `Db` \
         from a misrouted frame without a stopwatch — got {sentence}"
    );
}

#[tokio::test]
async fn mark_done_accepts_an_outcome_and_still_refuses_every_id_in_params() {
    let (_dir, db) = seeded("ht-verb-mark-done-params-");
    record_session(&db, "sess-p1");
    record_session(&db, "sess-victim");

    let result = run(
        &db,
        Some("sess-p1"),
        false,
        "mark_done",
        json!({
            "outcome": "done",
            "session_id": "sess-victim",
            "task_id": "tsk_someone_elses",
            "space_path": "/somewhere/else",
        }),
    )
    .await
    .expect("extra keys are ignored, not refused");

    assert!(
        !result.is_error,
        "a legal `outcome` is accepted, and the junk beside it is ignored"
    );
    assert!(
        session_claimed(&db, "sess-p1"),
        "the CALLER's row is the one that claimed"
    );
    assert!(
        !session_claimed(&db, "sess-victim"),
        "and the session the model NAMED is untouched — `params` was read for `outcome` \
         alone. Text was {:?}",
        text_of(&result)
    );
    // The named outcome is the one the claim carries, and the answer quotes it back
    // rather than the `space_path` the model tried to pass.
    assert!(
        text_of(&result).contains("`done`"),
        "the model's own `outcome` is what the sentence reports — got {:?}",
        text_of(&result)
    );
}

/// A wrong-typed `outcome` is refused naming the key, not silently dropped.
///
/// `opt_str`'s documented rule, applied to the one key this verb reads: `outcome: 42`
/// means the model meant to send something and sent the wrong thing, and quietly
/// ignoring it would advance a card on an edge the model did not name.
#[tokio::test]
async fn mark_done_refuses_a_wrong_typed_outcome_naming_the_key() {
    let (_dir, db) = seeded("ht-verb-mark-done-badtype-");
    record_session(&db, "sess-bt");
    let err = run(
        &db,
        Some("sess-bt"),
        false,
        "mark_done",
        json!({ "outcome": 42 }),
    )
    .await
    .expect_err("a present-but-wrong-typed parameter is an error, not a silent None");
    assert!(
        err.contains("outcome"),
        "the refusal names the KEY so the model can fix it — got {err}"
    );
}

#[tokio::test]
async fn mark_done_twice_is_the_same_claim_and_still_succeeds() {
    let (_dir, db) = seeded("ht-verb-mark-done-twice-");
    record_session(&db, "sess-caller");

    run(&db, Some("sess-caller"), false, "mark_done", json!({}))
        .await
        .expect("the first claim");
    let second = run(&db, Some("sess-caller"), false, "mark_done", json!({}))
        .await
        .expect("a model that calls it twice is not punished for it");

    assert!(
        !second.is_error,
        "the second call is an `Ok` — the write is an idempotent `UPDATE`, and a \
         refusal here would teach the model that a repeat is a problem"
    );
    assert!(session_claimed(&db, "sess-caller"));
}

#[tokio::test]
async fn mark_done_refuses_a_subagent_by_name_and_writes_nothing() {
    // A CHILD's frame carries the CHILD's own id, and a child's claim renders nowhere:
    // cards link to the launching Session, and a child's `todos_update` never persists
    // either (`router.rs:46-52`). So the child is REFUSED. A silent `Ok` here is the
    // exact defect this card exists to remove — a supporter could not tell it from a
    // mark that landed.
    let (_dir, db) = seeded("ht-verb-mark-done-child-");
    record_session(&db, "sess-parent");

    let err = run(&db, Some("s-child"), true, "mark_done", json!({}))
        .await
        .expect_err("a Subagent's `mark_done` is a REFUSAL, never a no-op");

    assert!(
        err.contains("Subagent"),
        "the refusal names WHOSE call it rejected and WHY — the model reads this \
         verbatim and has to be able to change what it is doing — got {err}"
    );
    assert!(
        err.contains("launched"),
        "and it points at the fix: finish in the Session that launched the work — \
         got {err}"
    );
    assert!(
        !session_claimed(&db, "sess-parent"),
        "and the refusal wrote NOTHING — no row is claiming a handoff nobody made"
    );
}

#[tokio::test]
async fn mark_done_refuses_a_frame_with_no_origin_and_never_borrows_the_delivery_id() {
    // ADR 0117's rule, second consequence: a delivery id is not a reply address and it
    // is not a SUBJECT either. `task_reply_target`'s own doc refuses the fallback for
    // the same reason, and a fallback here would mark whichever Session the pump
    // happened to re-key the frame to.
    let (_dir, db) = seeded("ht-verb-mark-done-noorigin-");
    record_session(&db, "sess-caller");

    let err = run(&db, None, false, "mark_done", json!({}))
        .await
        .expect_err("no origin id is a REFUSAL, never a default");

    assert!(
        err.contains("frame"),
        "the refusal says the frame carried no origin id — got {err}"
    );
    assert!(
        !session_claimed(&db, "sess-caller"),
        "and NOTHING was written: defaulting to the delivery id would be a mark on a \
         Session nobody chose"
    );
}

#[tokio::test]
async fn mark_done_ignores_a_session_id_the_model_put_in_params() {
    // THE UN-SPOOFABILITY PIN. `params` is untrusted model JSON; the frame's origin id
    // is Worker-supplied. A model that NAMES another session must move nothing — if
    // this verb ever learns to look in `params`, this is the case that reddens.
    let (_dir, db) = seeded("ht-verb-mark-done-spoof-");
    record_session(&db, "sess-caller");
    record_session(&db, "sess-victim");

    let result = run(
        &db,
        Some("sess-caller"),
        false,
        "mark_done",
        json!({ "session_id": "sess-victim" }),
    )
    .await
    .expect("an extra key is ignored, not refused — the spec advertises `outcome` only");

    assert!(
        session_claimed(&db, "sess-caller"),
        "the CALLER's row is the one that claims it"
    );
    assert!(
        !session_claimed(&db, "sess-victim"),
        "and the session the model NAMED is untouched — the subject came from the \
         frame. Result was {:?}",
        text_of(&result)
    );
}

#[tokio::test]
async fn list_tools_advertises_mark_done_to_settings() {
    // The Settings half of the acceptance criteria, on the SAME door the user sees.
    // `commands/settings.rs`'s own test gains the verb in its host loop; this is the
    // one that asks the COMMAND rather than the spec list.
    let names = crate::commands::settings::list_tools()
        .await
        .expect("the composed tool list builds");
    assert!(
        names.iter().any(|n| n == "mark_done"),
        "`mark_done` must be in the Settings list or the user cannot disable it — \
         got {names:?}"
    );
    assert_eq!(
        names.len(),
        crate::agent::harness::tool_specs().len()
            + crate::agent::host_tools::host_tool_specs().len(),
        "and the Settings list is still exactly engine ++ host, each name once"
    );
}
