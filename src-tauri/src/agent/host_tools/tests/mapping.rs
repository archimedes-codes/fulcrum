//! The field-for-field DTO mapping, asserted against the STORED row.
//!
//! These pins were carried over from `storage/db/tests/seams.rs`, where they tested
//! `impl TaskStore for Db`'s mapping helpers; ADR 0102 / issue #183 F3 deleted the
//! trait and moved the mapping into the executor arms, and this file moved with it
//! (the Mirror rule wants the test beside the code it guards).
//!
//! WHAT IS HERE NOW IS THE HEADER AND NOTHING ELSE, and the reason is that its
//! subject is gone: every pin in it asserted a field of a board DTO —
//! `create_task`'s ten fields, `edit_task`'s two-state `FieldPatch` fold, the
//! `archived` derivation on every card answer, and `starts_nothing` on an Archive
//! destination. All four drove a board verb, and the eight board verbs are no longer
//! in the advertised surface, so there is no DTO to assert and no row to assert it
//! against.
//!
//! The rule this file existed to state still holds and is worth keeping verbatim,
//! because it is the half `shape.rs` does NOT cover: a shape assertion grades the
//! KEYS, and a mapping that put the wrong card's title in `title` would sail through
//! it. When a verb answers with a row again, the pin that belongs here is every
//! FIELD's VALUE read back through the same `Db` the executor wrote it with — so a
//! mapping that renamed, dropped or re-derived a field reddens on that field's own
//! name.
