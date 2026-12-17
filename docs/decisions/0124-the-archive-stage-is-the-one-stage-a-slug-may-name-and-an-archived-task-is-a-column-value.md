---
status: accepted
date: 2026-12-01
superseded-by:
---

# The **Archive stage** is the one **Stage** a slug may name, and an **archived Task** is a column value rather than a flag

> ## Superseded by the coding-workspace deletion
>
> No `stages` table, so there is no Archive stage and no archived Task. The convention it changed — condensing the ADR archive in place with slugs preserved — is 0140's, and that one is live.
>
> Stamped rather than deleted: this ADR's slug is cited, and ADR 0140's rule is that the
> archive is condensed in place with every slug preserved. Its `status:` stays `accepted` —
> the decision was never reversed, the SYSTEM it decided about is gone.

**Task Archiving** was asked for as "a new kind of thing on the workflow, that you can join to that acts as
an archive". It is not a new kind of thing. It is a **Stage** — one more row of `stages`, seeded, connected
by an ordinary **Stage transition**, and rendered condensed — and an **Archived Task** is a **Task** whose
`stage_slug` names it. The consequence that makes this a decision rather than a default is that **one slug
becomes load-bearing**, in a repo whose glossary says the opposite in as many words: the **Stage** entry
records that `backlog` / `research` / `approved` / `doing` / `done` "are only the SEED a Space gets on first
read — which is why **nothing may key off a slug as though it were a constant**."

This ADR qualifies that rule for exactly one slug and explains why the danger the rule guards against does
not reach this case. It also settles the storage question — archived-ness is **derived in the read**, not
stored — because the two spellings that would store it were both measured and both refused.

**The rule, stated narrowly.** One slug, `archive`, names a fixture **Stage** in every Space. It is a single
Rust `const` with one TypeScript mirror, pinned by a test that asserts the two agree. Nothing else in the
board's vocabulary may be keyed off a slug: a **Stage**'s launch **Skill** stays owned by `on_enter_skill`,
its routing by `next_slugs`, its position by `sort_order`, and its readiness behaviour by `auto` — all four
read from the row, none of them from a name. The exception is the Archive and nothing else, and adding a
second is a new ADR, not an extension of this one.

**Why the guarded danger does not apply here.** The rule exists because `stages` is keyed `(space_path,
slug)` and `tasks.stage_slug` references that key by **string with no foreign key**, so writing a slug would
orphan every card in the column — which is precisely why `rename_stage` writes `label` alone and the editor
shows the slug rather than hiding it. The Archive leans on that same frozen-slug property rather than
fighting it: a rename is the only edit a person can make to the column's identity, and a rename **cannot**
change the slug. A Space that calls it `Graveyard` still keys on `archive`, exactly as a Space that renamed
`approved` still keys on `approved`. The failure the rule prevents is a slug that moves under a reference;
this slug is the one a reference is guaranteed to survive.

**Why not a flag on the row.** A `tasks.archived` column is the literal sibling of `sessions.archived` and
it was rejected on reach, not on taste: `list_board` / `get_task` / `edit_task` / `move_task` / `get_artifact`
address a card by `tsk_…` and filter only on `space_path`, so the owner's requirement that *"archived tasks
can also be found by the existing tools, they are just archived"* is **free** under a column value and costs
a wire change to every one of those verbs under a flag. The flag would also need filtering in `get_board`,
`list_tasks` and `create_task`'s stage validation — five places to remember one fact, where the column value
needs none.

**Why not a stored mirror of the column value.** The design does carry a flag, because a board read and a
tool read should not each re-derive it in prose. It is derived in the read — `(stage_slug = 'archive') AS
archived`, appended LAST to `TASK_COLUMNS` so no positional index in any writer moves. Both spellings that
would *store* it were tested at this HEAD and both failed:

- a `STORED` generated column cannot be added to an existing table at all — `ALTER TABLE tasks ADD COLUMN
  archived INTEGER GENERATED ALWAYS AS (stage_slug='archive') STORED` answers `cannot add a STORED column` —
  so the one genuinely un-driftable shape is unreachable on upgrade and would require the table rebuild this
  repo performs exactly once, for a foreign-key fix;
- an `AFTER UPDATE OF stage_slug` trigger does keep a plain column honest (measured: `1` on move-in, `0` on
  move-out), but `grep -c TRIGGER src-tauri/src/storage/db/mod.rs` reads **0** and all **22** `gate()`
  migrations are column adds — so it is a brand-new mechanism plus a backfill plus schema-pin tests meeting
  a `sqlite_master` row type they have never read, bought for a fact the read can compute.

A derived value has no fourth writer to forget, which matters because `tasks.stage_slug` already has three:
`create_task`'s `INSERT`, `move_task`'s `UPDATE` (every door funnels through this one statement), and
`delete_stage`'s bulk relocation — the last a single `UPDATE … WHERE stage_slug = ?2` that is deliberately
**not** a per-card `move_task`, because its own comment calls the per-card version "the five-compactions
bug".

## Considered options

- **A `stages.archives` boolean flag**, switched on in the **workflow settings panel** — the strongest
  alternative, and the one that best honours "nothing may key off a slug". Rejected by the owner on
  capability: it makes the archive a setting rather than a thing you build on the **Workflows canvas**, and
  it costs a column through `gate()` to say what "this is the Archive column" already says.
- **A fourth `stages.on_enter` value, `archive`** — zero migration (`on_enter` is a TEXT union with no CHECK)
  and it reuses the column-header chip. Rejected because `on_enter` means *"what boost runs on entry"*, and
  adding a lifecycle act to it makes that field three unrelated things in a repo where `fresh` already sits
  in it inert (`docs/features/task-board-known-gaps.md` §3).
- **A stored `tasks.archived` column** — rejected above on reach, and above again on the mirror.
- **Slug convention with no fixture and no delete refusal** — the column appears only if a person makes it,
  so existing Spaces get nothing. Rejected because the condensed rendering and the cascade both need the
  column to exist to mean anything, and a person who cannot make it reliably is one click from a board where
  archiving silently does nothing.

## Consequences

- **`DEFAULT_STAGES` goes from five to six, and this amends ADR 0107's roster.** 0107's Consequences
  originally stated "The seed is five and the gate backfills one Skill"; the pins that aged with it, named
  from the tree rather than from 0107's prose, were `get_board_seeds_the_five_default_stages_once`
  (`tests/board.rs`),
  `fresh_database_gets_every_gated_column_from_schema_and_seeds_five`, and TWO prose
  `.expect("get_board seeds the five stages")` messages in `tests/worker_e2e.rs` that name the count and
  would survive a roster change while reading as a lie. 0107's *decision* — a shrinking **Skill** catalog is
  a breaking change against the board, fixed by changing the data — is untouched; only its roster ages.

  **A correction this bullet carries about itself, because it changes what the sentence teaches —
  0124's DECISION IS UNTOUCHED.** One slug, `archive`, still names a fixture
  **Stage** in every Space; an **Archived Task** is still a column value and not a flag; both storage
  spellings that would store it were still measured and refused. What is corrected here is a record
  of a fact, and the review brief that asked for the correction had one detail of its own wrong, so both
  readings are recorded rather than smoothed over.

  - **The misquote is real; the "no such test exists" claim is not.** The first version of this bullet said
    0107 cites `…_from_a_schema_and_seeds_five` — "from **a** schema" — and that **no such test exists**.
    0107's actual text reads `…_from_schema_and_seeds_five`, with no "a". And **that name did exist**: commit
    `c55f68cf` (the squash commit that wrote 0107, "Drop the seeded discuss Stage") created
    `fn fresh_database_gets_the_three_new_columns_from_schema_and_seeds_five`, which `12854f94` renamed to
    `fresh_database_gets_every_gated_column_from_schema_and_seeds_five` and this change renamed again to
    `…_seeds_six`. Verify, do not trust this paragraph: `git grep -n "fn fresh_database" c55f68cf` prints
    the definition, `git grep -n "from_a_schema_and_seeds_five" c55f68cf` exits **1** (the "a"-spelling never
    existed anywhere), and `grep -rn "fn fresh_database" src-tauri/src` prints the single
    `_seeds_six` name. So the prose went stale by **RENAME, twice** — the failure mode 0107's own roster
    note records — and not by invention.
  - **Why the difference matters, and it is not pedantry.** "No such test exists" indicts 0107 for citing a
    name it never wrote, and it teaches the wrong lesson. A name that never existed tells you the doc was
    careless; a name that existed and was renamed twice tells you **a doc that quotes a test name by string
    rots on someone else's refactor**, which is the lesson both ADRs actually need and the reason the durable
    form is a NAME TO GREP FOR (`grep -rn "fn fresh_database" src-tauri/src`) rather than a remembered string.
    This bullet's own instruction — "named from the tree rather than from 0107's prose" — is right, and it is
    the half that survives.
  - **What this ADR never claimed, recorded so the next reader does not look for it.** A review brief asserted
    that 0124's claim about the model's door resting on the **forward gate** needs amending too. It does not,
    because **this ADR makes no such claim.** Scanning the accepted text above this amendment for every word
    such a claim would need — `model`, `forward`, `reachable`, `structural`, `MoveAuthor`, `SessionManager`,
    `downstream` — returns exactly ONE line, and it is the `unreachable` of the generated-column argument
    several bullets above, about `ALTER TABLE`: no door, no gate, no author. The forward-gate claim lived in
    `CONTEXT.md`'s **Archive cascade** entry, and that entry is corrected in this same change. Recording where
    a wrong claim actually sat is part of the correction: a reader who "fixed" it here would have edited a
    sentence that was never false.
  - **What this ADR's Consequences SHOULD have said, and now does, because the Archive's door is its subject.**
    The door is in the tree, and that is the whole claim: `Db::move_task`'s
    `MoveAuthor::Model` arm (`src-tauri/src/storage/db/tasks.rs`) tests `is_archive_slug(to_stage)` and answers
    `BoardError::ArchiveMoveRefused`, before the reachability walk — pinned by
    `a_model_cannot_move_a_card_into_the_archive_on_a_configured_graph_and_a_person_can` and
    `a_model_moving_into_the_archive_on_a_seeded_board_is_refused_as_the_archive_and_not_as_the_walk`
    (`src-tauri/src/storage/db/tests/archive.rs`). It is SECOND in that chain and not
    first: the `board_strict` gate above the `match` on the author reads the card's own row and may answer
    `StrictMoveRefused` ahead of it on a strict Space, and that refusal refuses too, so nothing lands
    either way. The
    reason is this ADR's own cascade — the act needs the `SessionManager`, `storage` cannot name `crate::agent`,
    and the model's door holds an `Arc<Db>` and nothing else — so a model-authored arrival would flag the card
    and leave every linked **Session** live. The forward gate could not carry that guarantee: it refuses what is
    REACHABLE, `forward_reachable` applies the `sort_order + 1` fallback per row and never over a configured
    `next_slugs`, and `reorder_stages` writes any `sort_order` with no Archive check — so a graph that never
    names the Archive, a `sort_order` hole, or a board dragged with the Archive first each let the write land.
    **This narrows nothing this ADR decided**: it adds a refusal where a guarantee had been left to board
    shape, and the person's drag and the **Auto-chain** (which moves through the person's command) still arrive
    and still cascade.
- **Existing Spaces gain the column on their next board read, with no migration.** `seed_default_stages`
  grows an insert-if-missing **outside** its `count > 0` early return. That early return is the reason the
  seed has never healed a board (known-gaps §5, and 0107's "Existing Spaces keep their `discuss` columns
  indefinitely, by design"), so this is the first time the seed heals anything, and it is bounded to the one
  row this ADR makes a fixture.
- **`delete_stage` must refuse the Archive slug.** Forced by the previous consequence, not chosen for
  tidiness: because the seed re-inserts on every board read, a permitted delete would revive the column
  silently on the next read. A column that cannot be deleted is honest; one that returns after you delete it
  is a bug report. `BoardError` grows a refusal beside the existing `LastStage` and `StageReferenced`.
- **The seed ships the column UNCONNECTED.** `done → archive` is a person's edge to draw, because seeding it
  would make every existing Space archive automatically on upgrade — a board changing behaviour under someone
  who asked for nothing. This is the design's stated assumption and `specify` should confirm it, not inherit
  it silently.
- **`CONTEXT.md` becomes false in two places until amended.** The **Detached task** entry lists `archived
  task` under `_Avoid_` with the reason *"nothing archived anything"*, and the **Stage** entry carries the
  no-slug-constant rule this ADR qualifies. Both are amended in the same change; leaving either is the
  glossary arguing with the code.
- **`archived` is not indexable**, so it cannot be filtered cheaply in a `WHERE`. Accepted at board scale (a
  Space's cards, read by one `get_board`). If a Space ever holds enough archived cards for that to matter,
  the fix is the table rebuild this ADR declined to pre-pay for, and it will be a measured decision.
- **ADR numbering was verified at this HEAD, not derived.** `ls docs/decisions/ | grep -oE '^[0-9]{4}' | sort
  | uniq -d` prints `0086` alone — the pre-existing duplicate this repo's own rules say to expect, not a
  failure — and `0124` is absent from the directory. 0107's numbering note is the reason the check is run
  against the DIRECTORY rather than trusted from `max + 1`.

Condensed to one current statement under ADR 0140 (2026-12-11); its amendment stack is absorbed here.
