//! THE SHAPE ASSERTION — the pin the lossy-twin trap exists to justify.
//!
//! ADR 0102 §"The lossy inherent twins" calls spelling an arm back to the inherent
//! twin "the most likely way to break this", and it is the ONE mutation a host-tool
//! executor can make that ships green: the answer COMPILES, it is desktop-green,
//! CI-green and `pnpm build`-green, and a key is simply gone from every payload the
//! model sees. A `contains` on a file's text cannot see it — it can be satisfied by
//! a comment, by a docstring, by a string literal in an unrelated sentence, and by
//! the very code that is broken. So this file's rule is that a shape is graded on
//! the DECODED `serde_json::Value`, never on source text.
//!
//! # WHAT THIS FILE ASSERTS TODAY, AND WHY IT IS SHORT
//!
//! Every test it used to hold drove one of the eight board / artifact verbs
//! (`list_board`, `get_task`, `create_task`, `edit_task`, `move_task`,
//! `get_artifact`, `write_artifact`, `tag_task`) and graded the payload's key set —
//! `details.board`, `details.task`, `details.moveOutcome`, `details.artifactMeta`,
//! `details.advanceAdvice`. Those verbs are gone from the advertised surface, so the
//! fixtures they needed (a seeded Space, a card, an artifact, a stage graph) are gone
//! with them and there is no payload left to grade.
//!
//! The ONE shape claim that survives is `mark_done`'s, and it lives in
//! `tests/verbs.rs` beside the verb's behaviour: `mark_done` now answers with a bare
//! sentence and NO `details` at all, so the pin there is `details.is_none()`.
//!
//! The reason this file keeps its name and its rule is that the mutation is still
//! possible for whatever a future verb answers with. When a verb carries a payload
//! again, this is the file that grades its key set — and the fixture that grades it
//! has to be a real one, because an optional field compiles against every fixture in
//! the repo and then renders nothing when real data arrives.
