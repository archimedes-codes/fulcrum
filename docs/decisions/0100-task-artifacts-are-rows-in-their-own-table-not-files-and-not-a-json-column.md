---
status: accepted
date: 2026-11-11
superseded-by:
---

# A **Task artifact** is a row in its own `task_artifacts` table — not a file in the Space, and not a JSON column on `tasks`

> ## Superseded by the coding-workspace deletion
>
> No `task_artifacts` table exists and `Db::open` creates no such table. The two remaining mentions are a TypeScript mirror comment in `src/lib/tauri/types.ts` describing a type nothing sends.
>
> Stamped rather than deleted: this ADR's slug is cited, and ADR 0140's rule is that the
> archive is condensed in place with every slug preserved. Its `status:` stays `accepted` —
> the decision was never reversed, the SYSTEM it decided about is gone.

A **Task** needs to hold long-form markdown a **Session** can write and a later **Session** can
read — a spec, a research report — and it needs to hold more than one. We decided a
**Task artifact** is a row in a new `task_artifacts(task_id, key, markdown, created_at,
updated_at)` table keyed `PRIMARY KEY (task_id, key)`, with the markdown stored IN the database,
addressed by a free-form slug.

**Why not files.** This is the same argument ADR 0090 made about a Task itself, one level down, and
it holds for the same measured reason: the natural home for a markdown document in this repo is
`docs/roadmap/`, which is gitignored, whose untracked files are unrecoverable (no `git checkout`,
no stash, no dangling blob), and which the `finish` skill **deletes on ship**. A file-backed
artifact is content that dies when the work it describes succeeds. It also makes a **Detached
task**'s artifacts unreachable (no open tab, so no **Boundary** to resolve the path against) and
gives the **Beyond-boundary policy** a say in whether the model can read its own card's spec —
which is a policy question about the model's own work product that nobody wants to answer.

**Why not the JSON column that is sitting right there.** `sessions.todos_json` is the in-repo
precedent, it has a `gate()` migration and a persistence test, and it is the wrong precedent for
the same reason `manage_todo_list` is called a trap in ADR 0092: **it is write-mostly**. The tool
pushes `todos_update` and never reads a value back, which is the only reason it works over the
Worker's write-only IPC. A **Task artifact** must be read back — that is its entire purpose — and a
JSON column cannot serve the two read patterns this design needs: listing an artifact's KEYS
without deserializing any content (the board read returns every card in the Space on every mount,
and `artifactKeys` is names only), and fetching one artifact without rewriting the others. It also
puts the blob on `TaskRow`, which `get_task` / `create_task` / `edit_task` all return — the exact
shape the `TaskCardView` wrapper exists to avoid, where a field on the row forces a single-row read
to either join or lie.

## Considered options

- **Files in the Space, `tasks` holds a key→path map** — rejected above, on the delete-on-ship
  fact and the **Detached task** reachability problem.
- **`tasks.artifacts_json TEXT`** — rejected above, on the write-mostly precedent and the
  `TaskRow`-widening hazard `TaskCardView` was created to prevent.
- **A closed key vocabulary (`spec` / `plan` / `research` / `review`)** — rejected; it fights ADR
  0090's first Consequence (a **Stage** slug is a free-form string validated in the executor,
  because `tool_specs()` returns a static `Vec` and cannot carry an enum). The key follows the
  identical rule for the identical reason.

## Consequences

- **Zero migration entries, and a schema-pin test changes its own number.** A new TABLE needs no
  `gate()` — the `CREATE TABLE IF NOT EXISTS` batch is already idempotent. But
  `the_three_task_tables_are_in_schema_and_have_no_gate_entry` asserts THREE tables by name, and it
  must become four. The companion assertion (`gate(&mut conn, ` appears exactly 9 times) does NOT
  move, because no column was added. ⚠️ ADRs 0098 and 0099 each add `stages`/`spaces` COLUMNS, so
  whichever of those lands first moves the 9; this change must not "restore" it.
- **No foreign key to `tasks`, for ADR 0090's reason.** A Task survives its Space tab closing
  because `delete_space` deletes from `spaces` alone; an artifact cascading away with a card would
  be that bug one level down. Note the asymmetry with `task_sessions`, which DOES carry an FK to
  `sessions` — because a Session is a row that can actually be deleted, while a **Task has no
  delete verb at all** (`DELETE FROM tasks` has exactly one site in the tree and it is a test).
  If a task delete is ever added, resolve ADR 0090's amendment item 1 first, and this table's
  orphans with it.
- **The key grammar and the byte cap are owned by storage, never in the schema.** The split the
  decision as originally drawn placed in the command layer ("a shape rule is a wire rule") was
  reversed by the code that shipped in this ADR's own squash commit; the ruling that stands today is
  the storage ownership recorded in §*The two artifact rules live in storage*, below. Slug grammar
  is `[a-z0-9][a-z0-9-]{0,39}`, chosen to match the Mention token grammar `[a-z0-9-]` that
  `taskPrompt.ts` already relies on for tag-safety. Its load-bearing reason survives the move,
  restated at its true extent: `src/lib/taskPrompt.ts` already runs every key through `escapeAttr`,
  so an ill-formed key is **not** a live injection hole in the `<task>` launch block as it stands —
  what the grammar protects is the **invariant** that keys are grammar-shaped, and the harm it
  prevents is the next surface that interpolates a key without escaping inheriting a bug from a row
  this grammar was supposed to make impossible. That is also why the rule refuses where
  `require_title` cleans: a mangled key is a different key.
- **`markdown` is capped at storage, with a redundant command-layer pre-flight, refused and not
  truncated.** It crosses a JSONL pipe
  (the Worker has no `Db`; the **Supervisor** is the sole SQLite writer — ADR 0025), so an uncapped
  `TEXT` is an uncapped frame. A truncation would be the confident, well-formed lie this repo keeps
  documenting: a spec that silently ends mid-sentence reads as a complete spec.
- **The seam carries every verb as one generic host-tool frame pair, so a protocol change happens ONCE.**
  The original delivery widened `trait TaskStore` by two methods with a `TaskRequest` /
  `TaskResponse` wire pair; there is no `trait TaskStore` and no `TaskRequest` / `TaskResponse` pair
  any more — ADR 0102's F3 deleted both from `fulcrum-harness` (published **0.8.0**). The reasoning
  that made artifacts and the five board verbs ONE delivery is unaffected and is now stronger: they
  cross as one generic `Outbound::HostToolCall` / `Inbound::HostToolResponse` pair carrying no tool
  vocabulary, and adding a verb costs a spec and an executor in `agent/host_tools/` and no protocol
  change at all.
  This is the reason artifacts and the five board verbs are one delivery and not two.
- **ADR 0099's final Consequence is superseded in fact, if not in text.** It states "The board
  still has no model-facing tools … none of this touches `fulcrum-harness`: no crate seam, no
  two-package move, no orphan-rule exposure. Desktop-only." This design is exactly that crate seam.
  Per ADR 0099's own wording that Consequence was a statement about the state at its decision time
  and it remains true *of that change*; the board's model-facing tools are this one's to add, and
  `docs/features/task-board-known-gaps.md` §2 is the file that must be updated when they land.

## The two artifact rules live in storage, and the `require_title` split argues the same way

The Consequences above name the command layer as the owner of two rules; the code that shipped in
this ADR's own squash commit moved both rules to storage, and the shipped shape is the decision.

**1. The key grammar and the byte cap are owned by storage, not the command layer.**
`Db::MAX_ARTIFACT_MARKDOWN_BYTES` and `Db::artifact_key_is_well_formed` in
`src-tauri/src/storage/db.rs` are THE ONE OWNER of both rules, and `Db::write_artifact` runs both
refusals — `BoardError::BadArtifactKey` and `BoardError::ArtifactTooLarge` — **before the lock and
before the existence check**, so a rejection touches no connection at all and the "a rejection
writes NOTHING" rule holds for every door rather than only the command's. `commands/tasks.rs` now
*imports* both: its `MAX_ARTIFACT_MARKDOWN_BYTES` is a `pub(crate)` alias of the storage constant
(Rust cannot `use` an associated const by path, so the value still comes from storage and a
divergent pair is not constructible) and `require_artifact_key` calls
`Db::artifact_key_is_well_formed` rather than re-spelling the character classes. **The direction is
command → storage, never the reverse.** The reason is in the shipped docblock verbatim: *"a rule
with two doors belongs on the single path both doors pass through, not duplicated beside each one."*
D1 had one door — the IPC command — and "a shape rule is a wire rule" was true of it. D2's
`impl TaskStore for Db` is the second door, the `write_artifact` TOOL reaches `task_artifacts`
through it, and it called neither rule, so a model could persist a key outside the grammar and a
markdown over the cap that a person could not. The move landed in `2814d561`, whose own message
contains *"D2 fix: enforce key grammar + 256 KB cap in storage backstop (was bypassed)"* — that
commit wrote this ADR and falsified these two bullets at the same time, and only the code was
corrected.

The `require_title` precedent argues the SAME way, and it is now the closest precedent this file
has. `require_title` used to refuse a title that `clean_title` cleans to nothing in the command layer
only, on the theory that the cleaning was a wire concern. That theory died the same way the one above
did: `tasks` gained a second door through `impl TaskStore for Db`, `tasks.title` is `TEXT NOT NULL`
with no `CHECK`, and a model could write a card labelled `""` that a person could not — so the title
rule MOVED to storage for exactly the reason stated here. Neither rule cleans anything that the other
does not: a key either matches a grammar or it does not, a document either fits or it does not, and a
title either cleans to something or it does not. All three are pure data validation on the row about
to be written, which is exactly what a storage layer may own. The artifact move is the shape the title
rule later followed, and the shape is the argument.

What stayed in the command layer is the one title rule that is genuinely about the WIRE: refusing
`FieldPatch::Clear` on `title`, because the seam maps `None → Keep` and no wire value a model can
send expresses a clear on title. That refusal has no second door to be unreachable through, so the
split is by reachability, not by a difference in kind.

**2. The command layer's checks are a redundant pre-flight, deliberately kept.**
`require_artifact_key` and `require_artifact_size` still run in `commands/tasks.rs` ahead of the
`spawn_blocking` hop, so a bad call costs no DB round trip and still answers the richer `TasksError`
envelope (the `artifact_too_large` `size`/`max` keys, ADR 0063). They are not a second
implementation of anything: `From<BoardError> for TasksError` maps `BadArtifactKey` and
`ArtifactTooLarge` **variant to variant** onto the `TasksError` arms and re-spells no sentence, so
both doors emit one sentence and the wire message cannot drift from storage's single `Display` —
pinned by `the_storage_artifact_refusals_keep_the_command_envelope_exactly`, which tests the two
doors against each other. What survives of the original bullet untouched is its other half: **the
grammar is still not in the schema.** There is no `CHECK` constraint on `task_artifacts` nor anywhere
else in `src-tauri/src/storage/db.rs` (measured: `grep -c "CHECK" src-tauri/src/storage/db.rs`
answers `0`). Only the layer the bullet named moved; *never in the schema* is still true.

**The forward obligation.** The grammar's load-bearing reason — an artifact's key is interpolated
into the `<task>` launch block — is now enforced on the single path every writer passes through,
which is the only place the sentence could be made true of the database rather than of one caller.
Stated as plainly as the shipped docblock states it: `src/lib/taskPrompt.ts` already runs every key
through `escapeAttr`, so an ill-formed key is **not** an injection hole in that block as it stands.
What the grammar protects is the **invariant** — keys are grammar-shaped — and the harm it prevents
is the next surface that interpolates a key without escaping inheriting a bug from a row this grammar
was supposed to make impossible. That is also why the rule refuses where `require_title` cleans: a
mangled key is a different key.

## The seam this file leans on was replaced by ADR 0102 — and this ADR is NOT superseded by it

`superseded-by:` stays EMPTY here, and that is the finding rather than an omission. ADR 0102 /
issue #183 changed nothing this ADR decides: a **Task artifact** is still a row in
`task_artifacts(task_id, key, markdown, created_at, updated_at)`, the markdown still lives IN the
database, the key is still a free-form grammar-shaped slug validated at storage, and the two artifact
verbs still exist. What moved is the DOOR they are reached through, and three facts this file's
original text stated are restated here as the tree now stands:

- The door the artifact verbs answer through is
  `agent/host_tools/exec/board.rs`, which calls the INHERENT `Db::write_artifact` / `Db::get_artifact`
  directly. **The storage backstop this ADR mandates is therefore more load-bearing than before, not
  less**: with the trait gone, nothing at the type level stops the new door from skipping a rule, so
  `MAX_ARTIFACT_MARKDOWN_BYTES` and `artifact_key_is_well_formed` running BEFORE the lock is the only
  thing that holds on both doors. Its pin is
  `agent/host_tools/tests/verbs.rs`'s
  `an_illegal_artifact_key_and_an_oversized_markdown_are_refused_and_write_nothing`.
- `tool_specs()` still "returns a static `Vec` and cannot carry an enum" — true of the engine's
  table, which is now 19 names; the seven board/artifact specs — including both artifact verbs — are
  this repo's own `agent/host_tools/specs.rs`. The constraint is unchanged, and `specs.rs` still
  spells the key as a free-form `string` for exactly that reason.
- The `require_title` split restated in the original Consequences (a shape rule is a wire rule, owned
  by the command layer) was falsified by the same shipped commit that moved the artifact rules; §*The
  two artifact rules live in storage* above records what replaced it.

Condensed to one current statement under ADR 0140 (2026-12-11); its amendment stack is absorbed here.
