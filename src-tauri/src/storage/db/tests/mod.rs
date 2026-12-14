//! The `db` test tree — ADR 0113's MIRROR of the production split: one child per
//! production sibling, same names, and [`support`] as the only fixture child that
//! mirrors nothing.
//!
//! `mod.rs` above (`db/mod.rs`) keeps `Db::open`, `gate`, `SCHEMA` and
//! `LAST_ACTIVITY`, so [`open`] is the child that mirrors the parent; every other
//! child has a production sibling of the same name. `support` holds the fixtures
//! several subjects share — the raw-SQL probes and the legacy-schema fixtures.
//!
//! THE MIRROR IS NOW SMALLER THAN IT WAS, and the diff is the deletion rather than
//! a gap: the children for the board subjects (`board`, `tasks`, `stages`,
//! `stages`' two subject-split replacements `stage_lifecycle` / `stage_setters`,
//! `artifacts`, `edges`, `archive`, `tags`, `workflow_runs`, `auto_guards`,
//! `advise` and its two subject-split companions `advise_cost` / `advise_outcome`)
//! are gone because their production siblings are, and with them the three tenants
//! (`chat_sessions`, `task_assistant`, `tenant_filter`) and the session→card read
//! (`session_card`, `parent_link`'s board half, `spaces`). What is left mirrors
//! exactly: `messages`, `migrations`, `open`, `retention`, `rows`, `seams`,
//! `search_providers`, `sessions`, `scratchpad`.
//!
//! ONE PRODUCTION SIBLING HAS NO SAME-NAMED TEST CHILD, and it is
//! [`errors`](super::errors): the `DbError` / `HostToolError` / `FieldPatch`
//! declarations with no child of the same name, their coverage arriving through the
//! children that exercise the verbs they describe. The count of unmatched
//! production names was never stable, so the arithmetic here is a MEASUREMENT with
//! a commit on it, not a rule: re-diff the two directories rather than trusting the
//! number.
//!
//! `support` is declared FIRST, and the `#[macro_use]` attribute is what makes the
//! order matter. It is NOT needed by anything inside `support.rs`: the
//! `SCHEMA_WITHOUT_*` fixtures are built by `legacy_batch!` INSIDE that file, below
//! the macro, and a `macro_rules!` is already visible to the rest of the module that
//! declares it without any attribute. What the attribute is load-bearing for is the
//! CHILDREN: it puts `support`'s macros into the textual macro scope of the `mod`
//! list that follows, so a child may spell `legacy_batch!` / `legacy_*!` in its own
//! fixture. Measured: moving the declaration below the `mod` list breaks a child
//! that uses a macro — the compiler prints `error: cannot find macro
//! `legacy_sessions_complete` in this scope`, with NO error code attached (an earlier
//! version of this comment quoted `E0658`, which this toolchain never emits for it —
//! the message is bare `error:`), and every failure lands in the CHILD, never in
//! `support.rs` itself. Keep it first.
#[macro_use]
mod support;

mod messages;
mod migrations;
mod open;
mod retention;
mod rows;
mod seams;
// The desktop-owned Search-provider key store is its own production sibling
// (`db/search_providers.rs`), so it gets its own same-named child (ADR 0113's
// mirror rule names the file, not the verb).
mod search_providers;
mod sessions;
// The Scratchpad tenant's marker table is its own production sibling
// (`db/scratchpad.rs`), so it gets its own same-named child (ADR 0113's mirror
// rule names the file, not the verb). Its subject is the TWO reads the re-attach
// and the cap need — the per-Session Space lookup and the per-Space id list.
mod scratchpad;
