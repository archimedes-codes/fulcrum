//! The ONE host verb whose SUBJECT IS THE CALLING SESSION.
//!
//! The verbs that took their subject from `params` are gone with the board, and this
//! one never did: it takes its subject from the frame ([`super::run`]'s `origin`) and
//! its parameter object is deliberately EMPTY of identity. There is nothing for the
//! model to get wrong, and no session id for it to name, which is what makes the claim
//! un-spoofable: a Session can only mark ITSELF done.
//!

use std::sync::Arc;

use serde_json::Value;

use crate::agent::tools::ToolResult;
use crate::storage::{Db, HostToolError};

use super::{opt_str, spawn_host_call};

/// `mark_done` — this Session claims its work is done and a person should look at it.
///
/// ONE optional parameter — `outcome` — and the interface risk is still entirely in
/// who is allowed to make the claim: the two refusals below and the rule that
/// `params` is read for `outcome` and for no id of any kind.
///
/// # Why the subject is the frame's origin id and never a value in `params`
///
/// `params` is untrusted model JSON; `origin` is the `session_id` the Worker put on
/// its own request frame. A verb that let the caller NAME the session it is finishing
/// would let one Session mark ANOTHER done — and the mark links to the launching
/// Session, so the claim would land on a Session the caller has no business claiming.
/// This is the same rule `task_reply_target`'s own doc states for the reply address in
/// `agent/session/router.rs`: a delivery id is not a reply address, and here the
/// generalisation is that a delivery id is not a SUBJECT either. So a frame with no
/// origin id is REFUSED, never defaulted to the delivery id.
///
/// # Why a child is refused rather than quietly accepted
///
/// A child's frame carries the CHILD's own id, and a child's claim would render
/// nowhere. A Subagent's completion is not the caller's fact — the handoff belongs to
/// the Session that launched the work. So this REFUSES and names the reason. It never
/// no-ops: a silent success here is precisely the defect this verb exists to remove,
/// and `Ok` is the one answer a supporter cannot distinguish from a mark that landed.
///
/// # What the mark no longer decides
///
/// This verb used to answer with a `details.advanceAdvice` payload: whether the
/// Session's board card advanced, to which column, and the bound that stopped it. The
/// board subject is gone, so nothing advances anything and there is no decider to ask
/// — `mark_done` writes ONE row (`sessions.ready`, `sessions.advance_outcome`) and
/// says what it wrote. The claim itself is unchanged: the flag is still the fact a
/// restart cannot reconstruct, and it is still the one this verb exists to write.
pub(super) async fn mark_done(
    db: &Arc<Db>,
    origin: Option<&str>,
    is_subagent: bool,
    params: &Value,
) -> Result<ToolResult, HostToolError> {
    if is_subagent {
        return Err(HostToolError::Invalid {
            message: "mark_done is not available to a Subagent: a Subagent's completion \
                      is not a Session's fact. Finish in the Session that launched the work \
                      and mark that one done."
                .to_string(),
        });
    }
    let Some(session_id) = origin else {
        return Err(HostToolError::Invalid {
            message: "mark_done needs the calling Session's id from the frame, and this \
                      frame carried none — the delivery id is not a substitute for it. \
                      Nothing was written."
                .to_string(),
        });
    };

    // THE ONE PARAMETER, and the rule that keeps it the only one. `params` is read for
    // `outcome` and NOTHING else: no `session_id`, no `task_id`, no `space_path`. A
    // session id in `params` is a session id the model chose, so honouring one would
    // let this Session mark ANOTHER's claim — the un-spoofability pin in
    // `super::tests::verbs` is what reddens if this line ever grows a second
    // `opt_str`.
    // Owned, because the closure below runs on the blocking pool and is `'static`.
    let outcome: Option<String> = opt_str(params, "outcome")?.map(str::to_string);

    // Two bindings, because the id has to survive the closure that consumes it: the
    // sentence below NAMES the id, and a sentence that does not say what it wrote is a
    // sentence the model cannot act on.
    let session_id = session_id.to_string();
    let origin_session_id = session_id.clone();
    // A second binding for the same reason the id has two: the closure consumes one and
    // the sentence below names what the model actually asked for.
    let named_outcome = outcome.clone();
    let db = db.clone();

    // ONE blocking call. The write is the whole of it: `set_session_ready` updates
    // `ready` AND `advance_outcome` in ONE statement because they are one fact — a
    // claim, and the transition it claims — and a name persisted in a second statement
    // could be left behind by a turn-start clear that lands between the two.
    let claimed = spawn_host_call::<_, HostToolError, _>("mark_done", move || {
        Db::set_session_ready(&db, &origin_session_id, Some(true), outcome.as_deref())
            .map_err(Into::into)
    })
    .await?;

    Ok(ToolResult::ok_text(
        sentence_for(&session_id, claimed, named_outcome.as_deref()),
        None,
    ))
}

/// The model-facing sentence, and the ONLY thing this verb answers with.
///
/// Every branch says what HAPPENED, because that is the fact the model cannot get from
/// anywhere else — the flag it just set it can see in its own tool result, and nothing
/// else in the system reports the claim back to it.
fn sentence_for(session_id: &str, claimed: bool, outcome: Option<&str>) -> String {
    // The one arm where the write itself failed, and the reason it is not an error: the
    // caller cannot retry its way into a row that does not exist, and a failed tool
    // result invites exactly that. It comes FIRST, because an `Ok` that says "marked"
    // about a row it did not touch is the confident lie this verb exists to remove.
    if !claimed {
        return format!(
            "mark_done wrote nothing: this frame's origin session id `{session_id}` \
             matches no Session row, so nothing was flagged"
        );
    }
    match outcome {
        Some(name) => {
            format!("this Session is marked done — a person should look at it (claim: `{name}`)")
        }
        None => "this Session is marked done — a person should look at it".to_string(),
    }
}

#[cfg(test)]
mod tests {
    //! The sentence table, pinned at the one door that renders it.
    //!
    //! This region is INLINE rather than a child of `host_tools/tests/` for a
    //! mechanical reason: [`sentence_for`] is private, so a test that goes through
    //! `run` can only reach the two arms a real `Db` fixture produces. ADR 0113
    //! permits an inline region (the mirror binds the naming of a `tests/` directory
    //! that exists; `agent/` holds inline regions beside its children).

    use super::*;

    /// The row that is not there: the write matched no row, and the sentence says so
    /// instead of answering `Ok` about a mark that never landed.
    #[test]
    fn a_missing_session_row_answers_that_nothing_was_written() {
        let text = sentence_for("sess-gone", false, None);
        assert_eq!(
            text,
            "mark_done wrote nothing: this frame's origin session id `sess-gone` \
             matches no Session row, so nothing was flagged",
            "the un-claimed sentence names the id and refuses to claim a mark"
        );
    }

    /// The claim that landed, with and without the model's `outcome`.
    #[test]
    fn every_claim_sentence_is_pinned_byte_for_byte() {
        for (label, text, want) in [
            (
                "no outcome named",
                sentence_for("sess-1", true, None),
                "this Session is marked done — a person should look at it".to_string(),
            ),
            (
                "outcome named",
                sentence_for("sess-1", true, Some("escalated")),
                "this Session is marked done — a person should look at it \
                 (claim: `escalated`)"
                    .to_string(),
            ),
        ] {
            assert_eq!(
                text, want,
                "the `{label}` sentence changed byte-for-byte — both are read by a model"
            );
        }
    }
}
