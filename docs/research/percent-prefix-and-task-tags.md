---
status: retired
last-verified: 2026-12-06
verified-by: 5 parallel research angles — 4 local-code (read-only, repo at 66d9ad2c) + 1 web precedent survey (GitHub, Linear, Slack, Discord, Jira, GitLab, Trello, Obsidian, X, Mastodon, Azure DevOps, Gitea, Notion, Asana); 3 decisive findings re-verified by direct read of the primary source at the author
task: tsk_50359344-9ad6-46fc-afd3-7b6870ca3a58
---

# Move MCP mentions from `#` to `%`, and give `#` to task tags + card search

> ## What changed since this reading
>
> Neither half shipped and neither can: there is no Task card for `#` to name, and the MCP mention is retired. `src/lib/inlineMentions.ts` still carries `TASK_RE` for `#`, reached only through the composer machinery the mail app does not mount.


## Executive summary

The card that seeded this research carried three load-bearing premises. **Each is wrong, and two
of its open questions are already decided in the repo.**

| Card premise | Verdict |
|---|---|
| "`%` barely collides with pasted code" | **True, but for the wrong reason.** The counts favour `%` by 24×; the *user-visible* nuisance inverts. `%` is right because it is the only free glyph — not because it collides less. |
| "Letter-required-after-`#` is my lean" | **Already proposed and rejected.** ADR 0032 rejected grammar-narrowing verbatim: *"the collision is semantic, not lexical."* |
| "Migration is a gated-column ALTER, `archived_column_migration_on_a_preexisting_db` is the shape to copy" | **Forbidden by a test.** `the_three_task_tables_are_in_schema_and_have_no_gate_entry` asserts `tasks` must never appear in a `gate(` call. |

The ask also inverts itself in a way worth stating plainly: moving MCP off `#` **frees `#` for
tasks**, which is what was asked for — but the collision problem does not move with the glyph. It
is inherited by the feature that needs always-on the least, and made worse by a second mechanism
(the picker's substring filter) that the card did not know about.

**Net recommendation:** the `%` swap is still the right first move, but not for the reason the card
gave, and it is **not** self-contained — it needs a collision decision that did not exist when the
card was written. Three of the card's seven open questions are now answered by evidence; two are
intent questions no researcher can answer; one is settled by a test.

---

## Findings

### Q1 — Letter-required-after-`#`, or keep the opt-in gate? **Settled. Option 2, by ADR 0032.**

This is not an open question. The card's Option 1 *is* the option ADR 0032 already considered and
rejected, in almost the words the card uses to describe it.

`docs/decisions/0032-mcp-mention-is-opt-in.md`, Considered Options (re-verified by direct read):

> **Gate by narrowing the token grammar** (reject digit-only tokens, require a non-code-looking
> name): rejected — it fights the shared `$`/`@` grammar for one prefix and still cannot distinguish
> `#include` from a legitimately-named server; **the collision is semantic, not lexical.**

The dispositive clause survives every variant of Option 1. `#include` matches the token grammar;
requiring a letter after `#` excludes *leading digits* and leaves `#include` untouched. The card's
own framing concedes the cost ("not being able to name a numeric tag") while assuming the benefit
(killing the issue-number collision) — but the benefit it actually needs is the `#include` one, and
that is what a letter rule does not touch.

Two smaller facts narrow Option 1 further:

- `#v2` and `#3.14` **already fail today** — `.`, `_` and uppercase are outside `[a-z0-9-]`, so the
  caret token never forms. Option 1's only delta is excluding a leading digit.
- Requiring a letter is *safe* w.r.t. ADR 0031's emergent tag safety (it only narrows the admitted
  set), so it is not dangerous — it is simply **inert against the stated problem**.

#### External precedent (and one correction to the card's framing)

The card did not name external tools; the survey found the pattern is consistent, and that **no
major issue tracker uses `#` for labels at all**:

| Tool | `#` means | Label / tag form |
|---|---|---|
| GitHub | issue **and** PR number — numbers only; `#bug` resolves to nothing | a full URL; a label name auto-renders only from it |
| **Linear** | a *picker trigger* only — never a reference | property, no inline glyph |
| GitLab | issue ref `#123` | **`~label`** — a different glyph |
| Jira / Notion | unused | property cell |
| Slack / Discord | channel only | **no tag concept exists** |
| Asana | unused | tags **cannot be mentioned** — declined |
| Trello | `#label` briefly | **removed silently** |

**The card's implicit assumption that Linear "avoided `#`" was half-right, and the correction
matters:** Linear never used `#` for issues — `#LIN` / `#design` arms a search whose argument is
alphabetic, while the reference form is `ABC-123`. That is Option 2's shape, shipped.

Where letter-requiring precedent *does* exist — Obsidian ("`#1984` is not valid, but `#y1984`
is"), X ("at least one letter"), Mastodon ("at least one non-digit") — it is a **tag-validity**
rule in tools where `#` has no issue-reference meaning. Citing them as "a tool solved
issue-vs-tag collision by requiring a letter" would be invention, and the survey flags this
explicitly rather than filling the gap.

**The worst observed outcome in the survey is the one to design against.** Trello had `#label`,
then it **stopped working, silently** — no changelog, no rationale, and users only discovered it
years later asking in the forum. Whatever ships here must *say why* when a token resolves to
nothing. The repo already has this pattern (the Skills dialog's inert row "carries no `$` glyph"
and "says why in a tooltip").

**Recommendation: Option 2 — keep the gate. Do not narrow the grammar.**

### Q2 — Does `%` need a settings switch? **Yes, and the reason is worse than the card thought.**

The card said `%` is a *better* fit for MCP than `#` ever was. Measured, the collision **counts**
do support `%`, emphatically — but they measure the wrong thing, and two independent angles found
a mechanism the card did not know about.

#### The counts favour `%` (verified, reproducible)

Grammar `(^|\s)%[a-z0-9]+([a-z0-9-]*[a-z0-9])?` vs the same for `#`, over all 1263 git-tracked
files:

| Glyph | Token-start matches | Already a prefix? |
|---|---|---|
| `#` | **4357** | yes — MCP (the one being moved) |
| `%` | **182** | **no — free** |

Every one of the 182 is a C/awk format verb (`167 × %s`, plus `%r`, `%p`, `%9d`, …). In
**non-test** source (`src/**/*.ts(x)`, `*.css`, `src-tauri/src/**/*.rs`) the count is **0** for `%`
against **2513** for `#`. Percent-encoding — the most-cited "coding users paste URLs" worry — does
**not** collide: `50%`, `%20`, `%3A` all fail the grammar. `%` has no structural grammar in code or
prose anywhere in the repo.

**Corpus-bias caveat, stated as inference:** this repo is unusually `#`-rich for self-referential
reasons (2454 of its own issue refs, 1837 hex colours from its own 10 palette files). A user
pasting third-party code sees fewer of both and more `#include`. The *direction* is safe on any
corpus containing shell/C code, but **182 vs 4357 overstates the margin**; a defensible figure is
"single-digit vs four-digit ratio here, unknown elsewhere."

#### The user-visible nuisance inverts (this is the finding that changes the plan)

`src/hooks/useMentionPicker.ts:393` filters by **substring**, not exact match — re-verified by
direct read:

```ts
const matchedRows = rows.filter((r) =>
  r.name.toLowerCase().includes(query.toLowerCase()),
);
```

So the dominant `#` classes produce **zero** picker rows, while the dominant `%` classes produce
**several** — because single letters are substrings of most server names:

```
"#3"   → 0 rows      "%s" → postgres, slack, filesystem,
"#fff" → 0 rows                sequential-thinking, sentry, brave-search   (6)
"#123" → 0 rows      "%p" → postgres, puppeteer, playwright                 (3)
```

This is not corpus-dependent — it follows from the substring filter plus the shape of C format
verbs, so it holds wherever `%s` does. A `%` prefix reusing the `[$#@%]` class at
`src/lib/skills.ts:332` **inherits the collision problem that put `#` behind a flag, with no flag.**

#### Two collision classes nobody anticipated

1. **`%` is already a hostile-URL rejection signal in this app.** `src/components/AgentMarkdown.tsx:350-355`:
   > "```java&#9;script:``` arrives as `java%09script:alert(1)`. A `%` is illegal in a scheme; without
   > this test the override would let through a class the DEFAULT filter refused."

   One glyph currently means "this URL is hostile." Making it also mean "name an MCP server" puts a
   security-rejection signal and a trusted-resource trigger on one character. Low blast radius
   (different code path, expansion is catalog-gated), but it is exactly the kind of semantic
   collision this codebase treats as load-bearing.

2. **`[image #N]` is MOVED, not FIXED.** This refutes a benefit the card implicitly claimed. Proven
   by execution, with an MCP server named `3` (which `is_mentionable_name` accepts — its own tests
   use `"0"`):

   ```
   "[image #3]"  + server named "3"  → collides: ["3"]
   "[image %3]"  + server named "3"  → collides: ["3"]     ← IDENTICAL
   ```

   The entire mask machinery — `imageMarker`, the `\uE000` sentinel, the bounded-replacer guard, and
   the `ChatStream.test.tsx` pin — needs **the identical treatment** under `%`. **Backlog card #86
   is therefore doubly load-bearing**: it is not a `%`-independent follow-up, it is part of this
   feature's blast radius.

#### What the "free glyph" argument actually says

`$`, `@`, `#`, `?` and `/` are all taken (`ComposerPrefix`, `src/lib/skills.ts:282`). **`%` is the
only free glyph**, which is a real argument the card never makes. It should replace the collision
argument, which is true only for the wrong reason.

**Recommendation: keep `mcpMentionsEnabled`, rename the glyph, and rewrite the Settings copy.**
Retiring the flag has no clean precedent — ADR 0066's fold had a *replacement* to fold into; this
would be a behaviour change for everyone who deliberately left it off, with nothing to fold into.

### Q3 — Tags: schema, the one-door rule, and who may write

#### The schema claim is CONFIRMED, with one hard addition

`CREATE TABLE tasks` has exactly **ten** stored columns (`src-tauri/src/storage/db/mod.rs:997-1008`);
`TaskRow` carries an eleventh that is a *derived expression*, `(stage_slug = 'archive') AS archived`.
No tag column, and **no task-search verb of any kind** — no `LIKE`/FTS over `tasks`, no index on
`tasks` at all. Every read is keyed by `id` or `space_path`. This is a new data model.

**But the card's migration instruction is unworkable.** A `tags` column may **not** be a gated
column — `src-tauri/src/storage/db/tests/open.rs`, `the_three_task_tables_are_in_schema_and_have_no_gate_entry`
(re-verified by direct read) asserts:

> `"`{table}` is a NEW TABLE, not a new column — it must not appear in a `gate(` call"`

for `tasks`, `task_sessions`, `task_artifacts`, `workflow_runs`, `chat_sessions`. The reason is
stated in the test: a gated column on `tasks` "would mean a pre-existing database held a `tasks`
table of some other shape, **which it never did**."

So a `tags` column rides `SCHEMA`'s `CREATE TABLE IF NOT EXISTS` batch only — one line, no gate, no
migration, no backfill. **The real cost is not the DDL; it is the five pins that move with it:**

| Pin | Location |
|---|---|
| `TASK_COLUMNS` const + golden list | `db/rows.rs:421-440`, `tests/rows.rs:294-309` (`EXPECTED_TASK_COLUMNS: [&str; 11]`) |
| `TaskRow` field + positional mapper | `db/rows.rs:372-410` |
| the wire DTO | `src/lib/tauri/types.ts:587-607` |
| the `INSERT` (10-placeholder literal) | `db/tasks.rs:196-200` |
| the `UPDATE` (fixed-arity `CASE` per field) | `db/tasks.rs:291-307` |

The column must be **appended last** — there is a compile-time tie
`_: [(); TASK_COLUMNS.len()]` that makes an out-of-order insert a build failure.

**Shape of a multi-valued field is a genuine choice, not forced.** Both shapes exist in-tree:
`stages.next_outcomes` is a JSON array in a TEXT cell read by lenient parsers, and `task_artifacts`
is a junction table. Note `task_artifacts`' PK is `(task_id, key)` — the closest structural analogue
to `(task_id, tag)`, keyed by a grammar-checked lowercase string. **No delimiter-joined TEXT column
exists anywhere in `SCHEMA`** — the only TEXT-list precedent is JSON. `get_board` reads all cards
of a Space unfiltered, so a column costs nothing extra on the read path while a junction table costs
a fifth statement under the same lock.

#### The one-door rule — and the card picked the wrong precedent

The card cites `patch_title`/`clean_title`. The repo has **two** write-rule shapes and argues
explicitly for the *second*:

| Shape | Precedent | Behaviour |
|---|---|---|
| clean-then-refuse | `clean_title` (`src-tauri/src/text.rs:77`) | rewrite, then refuse if nothing survives |
| **refuse, never clean** | `artifact_key_is_well_formed` (`db/artifacts.rs:91-101`) | caller's spelling comes back **unchanged** or the write is refused |

The repo's own argument for the second, at `src-tauri/src/commands/tasks.rs:1750-1754`:

> *"That is also why this rule is a pure PREDICATE where the title rule is a CLEAN-then-refuse —
> **a mangled key is a different key**, and silently renaming a document the caller asked for is the
> same class of lie as writing a title nobody typed."*

**A tag is a key, not prose.** It is an identifier a `#` mention must resolve against exactly. So it
takes the refuse-never-clean shape. Consequences, all following from verified precedent:

- **Grammar:** `[a-z0-9]+(?:-[a-z0-9]+)*` — the Mention token class, which
  `artifact_key_is_well_formed` deliberately mirrors ("so a key survives the launch block's
  tokenizer", `db/artifacts.rs:71-76`).
- **No leading `#`.** The glyph is a *composer trigger*, not part of a stored name; the existing
  regexes capture the name *after* the `#` and the picker inserts `#${name}`.
- **No case folding.** Nothing in the tree folds a user-authored key; both precedents refuse instead.
  Folding is precisely what ADR 0031 §3 warns collapses emergent tag safety.
- **Door placement:** in `Db`, at storage, *before* `conn.lock()` — because `tasks` now has two doors
  (the IPC command and `exec/board.rs`), and the rule is that a two-door rule lives on the shared
  path. Note `impl TaskStore for Db` **was deleted** (ADR 0102 / #183 F3; `db/seams.rs:10-30` records
  where its 110 lines went) — several comments still cite it as the live second door. The *rule*
  survives; the trait does not.

#### Who may write: a tag verb fits precedent

The model already writes `title`, `body`, `spec_path` and artifact markdown. `MoveAuthor`'s doc says
the posture plainly: *"`Person` is not more trusted than `Model` in any sense this gate reasons about
— the model is the intended author of most moves"* (`db/tasks.rs:31-38`). What the model is refused
is a **specific affordance** (forward moves, Archive entry), not card fields.

Three constraints a tag verb inherits:

- Every model-written card field today is a **`string`**; there is no precedent for an array-valued
  wire field on a board verb.
- `edit_task`'s wire is **two-state** — it refuses *all* clears, deferred to #183/ADR 0102. So "remove
  one tag from a card" has no precedent and needs its own decision.
- New verbs must join `TASK_ASSISTANT_TOOLS` and `CHAT_SESSION_TOOLS`, both intersected with
  `settings.enabled_tools` per ADR 0127.

**Open, with no precedent:** free-text vs a per-Space controlled set; multi-tag vs one tag per card;
whether to cap tag length (artifact keys cap at 40; nothing suggests a tag should).

### Q4 — What does a selected card expand into? **The block already exists, and the cost is measured.**

`src/lib/taskPrompt.ts:233` already builds a `<task>` block — for the **launch buttons**, never
expanded as a mention:

```
<task id="01JZ…" stage="research" title="…">
<artifacts>research, plan</artifacts>
{the whole card body}
</task>
```

Measured token cost (4 chars/token heuristic — no tokenizer installed, so treat as a lower bound):

| Prefix | Block shape | Tokens | |
|---|---|---|---|
| `$` skill | whole SKILL.md, **uncapped** | 1,100 – **12,482** | per mention |
| `@` agent | name + description + hint | 96 – **370** | 1024-cp cap |
| `#` MCP | name + hint + summary | 54 – **306** | 1024-cp cap |
| `<task>` **with body** | p50 / max card | **666 / 5,031** | unbounded |
| `<task>` **keys-only** | id, number, title, stage, keys | **~50–80** | inference |

The distribution that makes this concrete, read-only SQL over this install's 165 cards / 8 Spaces:
card `body` median **2,498 chars** (≈624 tok), p90 6,571, **max 20,124** (≈5,031). Artifacts are an
order of magnitude larger — median 7,849 chars per key, **max 99,095**, and up to **439,226 chars
across 10 keys on one card**.

**ADR 0031 splits mentions hard vs soft**, and that is the deciding frame: `$` is HARD ("the injected
text IS the task"), while `@`/`#` are SOFT pointers — a short hint, and the agent decides whether to
act. A `<task>` block carrying the body is a *soft* mention costing **6× to 46×** the most expensive
existing one, and ADR 0031 explicitly rejected the fat variant for `@`/`#`. It also lands **in the
persisted message**, not just the wire.

**The repo already measured and removed exactly this.** Inlining a skill body into launch messages put
18 KB in every message and was reverted (`src/store/taskLaunch.ts:408-418`: "measured on a real
launch: 0 blocks collapsed, 18,076 of 18,076 characters raw"). That is the strongest available
precedent against a fat `<task>` block.

**Recommendation: keys-only, ~50–80 tokens.** The model reaches the body through `get_task` when it
actually wants it, which is the same lazy pattern `list_board` already uses — its model-visible text
is one line per card while the body rides in `details`, which "the UI sees" and the model does not.

Truncation precedent exists *inside* the mention path: `MENTION_INTERPOLATED_BUDGET = 1024`
code points, applied to the agent description and MCP summary. So Mentions are not "always
complete" — they are "always-complete for the payload that IS the instruction, capped for the
payload that is decoration."

### Q5 — Tags only, or tags and title? **Intent. Not answerable by research.**

The ask says "search/tag", which reads as both, but a tag-only catalog is a *much* smaller and more
predictable picker than a title search over every card in a Space. **Genuinely open — needs the
owner.**

### Q6 — Cross-Space? **No precedent, and it does not resolve cleanly. Defer explicitly.**

Tasks are per-Space by `space_path`, with **no FK to `spaces`** — deliberately, and pinned by
`no_board_table_has_a_foreign_key_to_spaces`, because a cascading board "would lose a person's
workflow to a click that deletes nothing else." `tasks.number` is per-Space and never reused
(ADR 0090); `stages` PK is `(space_path, slug)`, so the same slug may exist in two Spaces.

The obstacle is not the schema, it is the picker: **ADR 0031's exact-match invariant assumes a name
maps to at most one resource.** Nothing in the repo resolves a cross-Space name collision, and the
two in-tree answers to a collision (`StageSlugTaken`, `MissingStage`) are "refuse and name the valid
set" — neither scales to mention resolution. **Defer it as an explicit non-goal.**

### Q7 — Do old `<mcp>` messages keep rendering? **Yes — free, and now confirmed rather than assumed.**

The card asked for confirmation, not assumption. Three independent confirmations:

1. The field doc says so (`src-tauri/src/config/settings_types.rs:320-328`): *"Gates the TRIGGER
   only — the display side still parses a persisted `<mcp>` block."*
2. The gate is **one argument on the send side** — `src/hooks/useChatPromptDispatch.ts:263`,
   `mcpServers: mcpMentionsEnabled ? mcpServers : []`. The catalog *fetch* is deliberately ungated.
3. It is **pinned by a test**: `src/components/ChatStreamMentionPicker.test.tsx:1036`,
   *"a persisted `<mcp>` block still renders its chip with the `#` trigger OFF (display is not
   gated)"*, seeded with `mcpMentionsEnabled: false`.

**The corollary that matters for the plan:** what would break this is changing the **block shape**
`MCP_BLOCK_RE` matches (`src/lib/skills.ts:786`) — *not* the trigger glyph. The glyph never appears
in persisted text at all; the token is removed and only the appended block is added. So the `%` swap
is display-safe for free, provided the `<mcp>` block shape is left byte-identical.

---

## Corrections to the card's implementation notes

Each of these was asserted in the card and measured false or misleading.

1. **`ComposerRow.triggers.test.tsx` asserts nothing about `#`.** Zero `#`, zero MCP — 5 tests, all
   `$`/`@`, 105 code lines. It is a file that needs *new* tests for a `%`/task trigger button, not
   one whose assertions move deliberately.

2. **The binding size gate is the TEST class, not `useMentionPicker.ts`.** The hook is **211 code
   lines** (587 raw, 64% prose) — 589 lines of headroom under the 800 gate, and not even baselined.
   But four mention test files are ledgered at *exactly* their current figure, so the ratchet has
   **zero slack**: `ChatStream.test.tsx` 1760, `skills.test.ts` 1395,
   `ChatStreamMentionPicker.test.tsx` 1273, `ChatStreamDirectoryCompletion.test.tsx` 1241. **Any
   test added to any of them is a red `check-file-size.sh`** needing an `--update` diff justified in
   the PR body. The clean escape the repo has already used is the one that *produced*
   `ChatStreamMentionPicker.test.tsx` — split it out again.

3. **The uncapped-Mentions contract is already PINNED, not merely undocumented.**
   `ChatStreamMentionPicker.test.tsx:1367-1431` is an `it.each` over the three prefixes seeding 150
   entries, asserting `toHaveLength(150)` and that row 150 is keyboard-reachable. **Adding a task
   catalog as a fourth row makes the cap question a pinned decision** — it cannot stay open. And the
   card's own note machinery (`useMentionPicker.ts:430-467`) is hard-gated to `?`, so a capped task
   catalog would arrive with no explanation line.

4. **The card's fall-through warning is correct and worth keeping verbatim.** The `else` arm at
   `useMentionPicker.ts:387` passes `prefix` through *verbatim*, so an unclaimed glyph produces rows
   badged with its own glyph sourced from the skill catalog. Verified by execution: an unclaimed `%`
   with an empty query yields `["%debug", "%add-idea"]`. A sixth prefix needs **its own arm before
   line 372**, not a case in the ternary.

5. **`fulcrum_seams.rs` does not pin `mcpMentionsEnabled`** (`grep -c` → 0), contradicting
   `settings_types.rs:20`'s claim that it pins the values crossing IPC for this key set. Do not let a
   plan cite it.

6. **`settings_types.rs:16`'s "28 fields" is stale.** The struct has 31 `pub` fields (30 serialized);
   28 is `AppSettings`' key count, matching a hard-coded literal at `src/test/fixtures.test.ts:123`
   that retiring the flag would have to move to 27.

7. **Glossary constraint the card did not mention.** `CONTEXT.md`'s **Mention** entry lists **`tag`**
   and **`reference`** under *"_Avoid_"*. A feature documented as a "`#` tag" or "`#` reference"
   contradicts the project's own vocabulary rule, and ADR 0086's on-touch rule would require repairing
   that entry. A Task mention must be called a **Mention**. Relatedly, `CONTEXT.md` already rules that
   a **Task** is not an issue, and Tasks already have a numeric identity (`T12`, the Task badge) —
   an argument for a distinct prefix rather than borrowing `#`.

8. **Ten prose sites state the prefix count** and go stale on any change: `useMentionPicker.ts:26,341`,
   `skills.ts:308` ("five prefixes"), `ComposerMentions.tsx:72`, `ChatComposer.tsx:17`,
   `ComposerRow.tsx:14,17`, `ChatStream.tsx:395,486`, `QueueRow.tsx:289`.

9. **Two glyph-keyed sites outside `skills.ts`** that a rename must not miss:
   `src/lib/inlineMentions.ts:16` (`MCP_RE`, the *rendering* tokenizer, feeding both the composer
   overlay and sent messages) and `src/lib/chatAttachments.ts:152-167` (the `[image #N]` design
   rests on `#` being a mention glyph). Good news on the first: `OVERLAY_STYLES` and `BUBBLE_STYLES`
   are total `Record`s over the kind union, so a new kind is a **compile error** until styled.

10. **Test surface, measured with comments stripped** (a naive grep badly inflates these — issue refs
    like `#85` appear in test *names*): ~**51 real `#`-glyph assertions** and ~**76 MCP references**
    across 510 `it()` blocks. 28 files seed `mcpMentionsEnabled`. The toggle's own pins are
    `SettingsPage.test.tsx:1079/1104/1116`, plus `:1129` which pins the *Settings copy* mentioning
    `#include`/`#123` — so rewriting the copy reddens a test.

---

## Evidence

**Local, read-only** — repo `/home/daniel/Coding/Fulcrum/archimedes` at `66d9ad2c`, tree clean.
Three findings re-verified by direct read at the author rather than taken on a subagent's report:
the gate ban (`db/tests/open.rs:1211-1252`), ADR 0032's rejected option
(`docs/decisions/0032-mcp-mention-is-opt-in.md`), and the picker's substring filter
(`useMentionPicker.ts:393`).

Primary sources: `src/lib/skills.ts` (prefix union, grammars, block builders, the 1024 cap, display
splitters) · `src/hooks/useMentionPicker.ts` (the `pickerRows` chain, the stale-token guard, the cap
comment) · `src/hooks/useChatPromptDispatch.ts` (send-side expansion, the `\uE000` mask) ·
`src/lib/taskPrompt.ts` (the existing `<task>` block) · `src/store/taskLaunch.ts` (the measured
18 KB inlining removal) · `src-tauri/src/storage/db/` (`mod.rs` SCHEMA + gate, `tasks.rs`,
`rows.rs`, `artifacts.rs`, `errors.rs`, `board.rs`) · `src-tauri/src/commands/tasks.rs` (title rule,
artifact-key rule) · `src-tauri/src/config/settings_types.rs` + `config.rs` (the gate field, the
ADR 0066 retirement mechanism) · `src-tauri/src/agent/host_tools/` (the model's card verbs) ·
`scripts/check-file-size.sh` + the two baselines · ADRs 0031, 0032, 0044, 0066, 0102, 0124 ·
`CONTEXT.md` (Mention, Task, Task badge).

**Data** — read-only SQLite on `~/.local/share/archimedes/fulcrum.db`: `tasks` (165 rows),
`task_artifacts` (240 rows); skill bodies from `~/.agents/skills/*/SKILL.md` (23), agent descriptions
from `~/.agents/agents/*.md` (4).

**Web precedent** — GitHub autolinked references and basic writing syntax · Linear changelog
2020-03-04 + docs/labels · Slack formatting docs + `slackhq/slack-api-docs` · Discord message
resource · Notion database properties · Jira auto-link + AutoLink · Trello community threads (the
silent `#label` removal) · GitLab labels + quick actions · Asana rich text · Obsidian tags + forum
threads · X hashtag help · Mastodon documentation issue #1981 · Azure DevOps resolution mentions ·
Gitea automatically-linked references.

**Reproduction note for future angles:** the per-glyph counts above were produced with
`git ls-files -z | xargs -0 rg -o --pcre2 '(^|\s)<glyph>[a-z0-9]+…' | wc -l`, **run per glyph** —
a single multi-glyph loop was SIGKILLed at ~3 GB during this research, and both `node` and `python3`
sanity checks died the same way. If a count looks impossible, check that it was not a truncated run.

---

## Unresolved contradictions

1. **`%` collision: counts say better, usability says worse.** Both are measured and both are true —
   they measure different things (frequency in a corpus vs how often a token opens a multi-row
   picker). This is not a contradiction to resolve but a **trade to decide**: the swap ships
   `%`-for-MCP with the flag kept, or it does not ship. The substring-filter finding is
   corpus-independent, so it is the stronger half of the pair.

2. **The task-catalog cap.** The code's stated argument for leaving Mentions uncapped is that their
   catalogs are "small and user-owned"; a Space's board is neither. The file's own escape clause
   applies — *"if we ever want a cap there, it deserves its own change with its own note and tests"*
   — but the `it.each` at `ChatStreamMentionPicker.test.tsx:1367` turns any decision here into a
   pinned one.

3. **Whether the swap is worth shipping at all.** The card assumed it was a prerequisite. It is a
   prerequisite *only if `#` must stay an MCP glyph*. If tags take a distinct prefix instead
   (GitLab's `~label`, or the `T` the Task badge already uses), the `%` swap becomes optional and
   card #86's `[image #N]` collision stays where it is. **This is the largest unresolved question
   in the report and it is an intent question.**

---

## Gaps

**Not answered, and not answerable by research:**

- **Q5** — tags-only catalog vs tags-and-title search. Intent.
- **Q6** — cross-Space, recommended explicitly deferred, needs the owner to confirm.
- **Whether the `%` swap ships at all** (contradiction 3 above). This decides whether there is a
  first wave.
- Multi-tag vs one tag per card; free-text vs a per-Space controlled set; tag length cap; whether a
  model may *remove* one tag (the only analogue, `edit_task`, refuses all clears).

**Measured but under-sampled:**

- The 182-vs-4357 collision margin is corpus-specific and the corpus is this repo. A third-party
  corpus was not measured.
- Token figures use a 4 chars/token heuristic; no tokenizer is installed, so they are lower bounds
  and markdown prose with headers and code fences runs higher.

**Next step:** three of the card's seven open questions are now settled by evidence (Q1 → keep the
gate; Q4 → keys-only `<task>` block; Q7 → yes, free). Two are intent (Q5, Q6). **The one that
gates everything is contradiction 3 — whether `#` must be freed from MCP at all.** Plan from this
report only after the owner rules on that; a `%`-swap wave written before that ruling risks
shipping a prerequisite nobody needs. The `%`-swap half, if it ships, is ~20 files / ~30 sites plus
a collision decision on the substring filter — and its size cost lands in the *test* class, not the
hook.