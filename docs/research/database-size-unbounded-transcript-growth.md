---
status: current
last-verified: 2026-11-22
verified-by: >-
  mixed instruments at `312c60e9` on 2026-11-14 — 3 parallel researchers (write path / disk
  census / decision-corpus audit) + main-agent re-verification of every load-bearing claim. **Live
  read-only SQLite measurement** on this machine's 2.17 GiB `~/.local/share/archimedes/fulcrum.db`
  (`dbstat` per-table sizing, per-kind/per-role payload byte sums, `PRAGMA page_count`/`freelist_count`/
  `journal_mode`/`integrity_check`). **Filesystem census** (`du`/`find`/`lsof`-equivalent open-fd check on
  pid 1790154). **Code**: this checkout + the crates.io-pinned `fulcrum-harness-0.2.0` sources at
  `~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/fulcrum-harness-0.2.0` (checksum `c45f3502…`
  per `Cargo.lock:1665-1668`). **Docs corpus** (81 ADRs, `docs/features/`, `CONTEXT.md`, `AGENTS.md`) +
  `gh` issue searches. **Official docs**: sqlite.org (limits, lang_vacuum, fileformat, wal), webkitgtk
  reference, wry 0.57.0 source. **Second measurement round the same day** (for the "Proposed direction"
  section): last-row-kind census over 2,597 subagents, parent-link availability checked across the
  schema / the wire / the frontend store, `task_sessions` linkage, the display+native reclaim ceiling,
  and the file's growth 2,225 MB → 2,825 MB *during the run*. Same instruments. **Third measurement
  round 2026-11-22** (see "Corrections and additions, 2026-11-22"): live read-only `PRAGMA` + `dbstat`
  re-read against `fulcrum.db` at 2,968,428,544 B, a 24 h-age-bound reclaim census, and a
  `WorkerHooks`/`pump.rs`/`persist.rs` read of the crates.io-pinned `fulcrum-harness-0.3.1` to settle
  whether a parent link is obtainable. Same instruments; the crate version moved 0.2.0 → 0.3.1.
task: tsk_1e926ed5-474f-42db-b6ba-7e84d3b60391
---

# Why `fulcrum.db` is 2.17 GiB — where the bytes went, and whether that is by design

**Dated point-in-time record:** the revs this file cites — its front-matter measurement stamp, and the WAL-checkpoint change it says changes the shape of a cost — are dated coordinates, not anchors, and none is reachable from `main` (this repo's squash-merge orphans per-issue commits), so re-derive any figure from the paths, symbols and SQL the prose already carries rather than from a commit a fresh clone does not hold.

**Settled question:** where did the 2.17 GiB in `fulcrum.db` go, is unbounded retention the design
or an oversight, and what else does Fulcrum own on disk? A cited report — no fix was designed here.

## Executive Summary

The database is big because **2,197 subagent transcripts averaging ~653 KiB each were deliberately
persisted for a purpose that was never built, and nothing in the schema, the UI, or the decision
corpus provides any path by which they are ever read, capped, or deleted.**

- **It is not bloat.** ~80% of the file (1.74 GiB of 2.17) is live payload; the freelist is ~41 MB
  (1.9%). This is retained data, not churn and not a leak. `integrity_check: ok`.
- **94.5% of it is unreachable by design.** Subagent rows are filtered out of every listing
  (`db.rs:1628`, `:1635`), have no parent link in the schema, and are never archived (0 of 2,197 have
  `archived = 1`). Deleting every session the UI can name leaves 1,680 MB in place.
- **The one ADR that covers this — 0025 — justifies the persistence with a "debug view" that does not
  exist** in the code, in any ref's history, or in the IPC surface. The frontend states the opposite
  in its own comment (`src/store/sessions.ts:72-76`).
- **Growth is normal, not anomalous:** ~35 MiB/day, ~500–675 MiB/month, driven entirely by subagent
  fan-out (peak 147 subagents on 2026-11-11). The arithmetic reproduces the observed file exactly.
  The next 2 GiB arrives in ~60 days at current usage.
- **The repo has treated 11 MB of unbounded growth as an ADR-plus-two-issue defect** (crash logs,
  issues #37/#42). 1.7 GiB of transcripts has never been the subject of a decision: the word "vacuum"
  appears in **zero** ADRs, **zero** features docs, **zero** GitHub issues.

## Findings

### 1. Where the bytes are

Measured with `dbstat` against the live file (read-only), 2026-11-14:

| Object | Rows | Size | What it is |
|---|---|---|---|
| `messages` (payload) | 361,722 | **1,175 MB** | Display transcript — never cleared, never compacted |
| `native_messages` (payload) | 329,557 | **603 MB** | Provider replay history — rewritten by compaction |
| `messages` indexes | | 58 MB | `sqlite_autoindex_messages_1` 36 MB + `idx_messages_session` 22 MB |
| `native_messages` index | | 19 MB | |
| everything else | | <2 MB | `sessions` 0.5 MB (2,275 rows), `tasks`/`task_artifacts`/`spaces`/`stages` |
| freelist | | 41 MB | 10,660 pages |

`PRAGMA page_size` = 4096, `page_count` = 569,758 → 2,333,728,768 B exactly. `journal_mode` reads
**`delete`**, not WAL — see Contradiction 1.

Inside the display table, by `kind`:

| kind | Rows | Size | avg | max |
|---|---|---|---|---|
| `tool-call` | 186,524 | **638 MB** | 3.5 KB | **1,179 KB** |
| `agent-thought` | 127,732 | **509 MB** | 4.1 KB | 254 KB |
| `agent-text` | 46,691 | 24 MB | 0.5 KB | 221 KB |
| `user` | 333 | **2 MB** | 9.2 KB | 661 KB |

Inside the replay table, by `role`: `tool` 439 MB / 178k rows, `assistant` 141 MB / 147k, `system`
11 MB, `user` 10 MB.

**The surprise:** docs/decisions/0008-inline-attachment-persistence.md *(its **Consequences** — "total growth scales with usage (bounded per message by the caps)", and the "**Escape hatch:**" bullet beneath it)* was written specifically
to anticipate this table growing from inline base64 attachments — *"total growth scales with usage
(bounded per message by the caps)"*, with an *"Escape hatch: if growth ever bites, a one-off data
migration rewrites rows to `path` references."* Attachments are **0.16% of the display table** (54
`tool-call` rows / 3.4 MB, 12 `user` rows / 2.6 MB). The one growth event the corpus anticipated is
not the growth that happened.

### 2. What the write path persists — and the asymmetry nobody documented

**There is no size guard of any kind on the persistence path.** `Db::record_message`
(`src-tauri/src/storage/db.rs:1511`) and `Db::insert_native_message` (`db.rs:1831`) bind their `&str`
verbatim into `payload_json TEXT NOT NULL` / `content_json TEXT NOT NULL`. The row payload is an
untyped `serde_json::Value` (`fulcrum-harness-0.2.0/src/store_rows.rs:236-241`) mutated by
`merge_json` — **there is no type to hang a bound on**. Repo-wide greps for `MAX_PAYLOAD` /
`MAX_CONTENT` / `MAX_ROW` / `MAX_JSON` return nothing.

Tool caps do exist — `bash` `MAX_OUTPUT_BYTES = 100 KiB` (`tools/exec/bash.rs:27`), `read` 2000 lines
(`fs_tools.rs:10`), `find`/`grep` 100 results (`search.rs:9`), `fetch_content` 20k default / 200k max
(`web/tools.rs:238-243`) — but they sit **inside the tools, upstream of both sinks**. The model and
the disk receive the same already-capped bytes. So the headline is **not** "truncated for the model,
stored whole." It is the reverse: **two categories of bytes are disk-only surplus.**

1. **`ToolResult.details` never reaches the model, but is always written to disk.**
   `turn.rs:622-627` pushes `result.content` only; `details` appears in no provider serialization
   path (`provider_types.rs` + all three provider modules). It reaches disk via
   `turn.rs:614` (`serde_json::to_value(&result)`) → `normalize.rs:413-423` (`"rawOutput": result`) →
   `compute_display_rows`' `tool_call_update` merge → `payload_json`. This includes `edit`'s unified
   diff: `unified_diff` (`fs_tools.rs:186-231`) elides only the unchanged prefix/suffix, so a
   whole-file rewrite writes a whole-file diff that the model never saw. Two live `edit` rows carry
   548 KB and 446 KB of `rawOutput` against a 164-byte `rawInput`.
2. **`rawInput` is stored twice** — once as `messages.payload_json.rawInput` (`normalize.rs:380-398`),
   again as `native_messages` `assistant.tool_calls[].arguments`.
3. **`codemode` produces the monster rows.** Nested tool calls accumulate in a `FuturesUnordered`
   with no count or concurrency cap (`harness/loop/codemode.rs:878`, `:928`) and the whole snapshot is
   serialized into `details` (`:688-691`, `:757-762`). The largest row in this DB is **1.15 MB**, of
   which `details.calls` is **1,201,073 B across 67 nested calls**.

**`agent-thought` is 509 MB of chain-of-thought that is display-only.** It never enters a
`ChatMessage` — the assistant persist site writes `acc.text` alone (`harness/loop.rs:1431`), and
`native_messages` holds exactly **one** row containing a `thinking` block against 127,732 display
rows. Resume reads only `native_messages` (`session/mod.rs:1492-1497`). So ~509 MB exists purely to
redraw collapsed Reasoning blocks (`src/components/MessageBubble.tsx:403`). No document anywhere
discusses its retention.

**Images do reach the DB, in three places**, all bounded per-message and never per-lifetime: composer
attachments as base64 by design (ADR 0008; `MAX_IMAGE_BYTES` 10 MiB × `MAX_IMAGE_COUNT` 8, worst case
~108 MB/message, `session/mod.rs:161-167`); the `read` tool base64-encoding a whole image with **no
size check** (`fs_tools.rs:37-53`, `fs_backend.rs:94-99`) into **both** tables; and nested `read`
inside `codemode`.

### 3. Is this by design? The three-way verdict

**Documented as intended:**

- **Persisting subagent transcripts at all** — docs/decisions/0025-sessions-in-worker-processes.md *(its **Consequences**, "**The throwaway-DB machinery is deleted**" bullet)*,
  verbatim: *"The Supervisor persists ALL transcripts from the event stream, including **subagent
  transcripts as hidden ephemeral session rows** (never archived, hidden from Space lists,
  inspectable in a debug view — previously discarded, which is why a 32-minute subagent's work was
  un-inspectable after the fact)."* A real reversal of discard-on-teardown, pinned by
  `src-tauri/tests/ipc.rs:832` (`a_subagent_transcript_persists_as_a_hidden_ephemeral_row`).
- **Two tables holding transcript data** — docs/decisions/0022-native-harness-only.md *(the "**What goes:**" paragraph, which keeps the `messages` table, and its first **Consequences** bullet)*,
  the latter recorded as a *reviewer-verified correction*: dropping `messages` *"would have destroyed
  every native session's displayable history."* Different keys, different readers, different clearing
  rules. ADR 0048 proves the split is semantically load-bearing — a retraction must agree in *"the
  harness accumulator, the persisted display row, and the live store"*, and the provider transcript is
  deliberately **not** one of the three.
- **Archive as a pure visibility flag** — ADR 0016 (its *Consequences*: the `sessions` table
  "gains an `archived` flag (one-time `ALTER TABLE` migration, same pattern as `spaces.trusted`)"), `CONTEXT.md:105` (*"a view property —
  the flag and nothing else"*), `db.rs:1694-1700` is one `UPDATE` on one integer column. **Archiving
  all 2,153 candidates reclaims exactly 0 bytes.**
- **Unbounded `messages` growth in principle** — ADR 0008:21, scoped entirely to image attachments.

**Documented as a known gap — barely.** One paragraph, in a research doc about a different subject:

> **Live DB census** (this machine, `fulcrum.db`, **2.33 GB** …). `PRAGMA page_size`=4096,
> `page_count`=569,758, **`freelist_count`=21,643 → 88.7 MB of pages never reclaimed**. **Nothing
> vacuums, prunes, or caps**; `clear_native_messages` runs only on the compaction rewrite path;
> archived sessions keep their transcripts. — `docs/research/whole-window-jank-renderer-saturation.md:318-321`

It sits under §5 of a section whose subject is *"why 25 WebView2 processes is a counting artifact"*.
DB size was examined as a **suspect for jank**, pronounced innocent (`:67`, "DB size — ELIMINATED"),
and put down. Never tracked. `docs/features/transcript-render-perf-known-gaps.md:44-48` opened
*"what a 687 MB database does to write cost"* and closed it by measuring write cost — never asking
whether the data should exist.

**No evidence either way — the load-bearing silences:**

1. **No document states how long a subagent transcript lives, or that it lives forever.** Rows are
   created on every store frame (`persist.rs:279-311`), never archived, never reachable from any UI,
   and no ADR caps or prunes them. ADR 0055 bounds subagent *processes* (30-min dead bound), not rows.
2. **The stated purpose is unimplemented.** "Inspectable in a debug view": `grep -rniE "debug
   view|debugview|debug-view" src/ src-tauri/src/` → **exit 1, no hits**; `git log --all -S "debug
   view"` → nothing on any ref; no IPC command selects `WHERE is_subagent = 1`. Meanwhile
   `src/store/sessions.ts:72-76` says: *"Deleting is safe because **nothing can ask for that transcript
   back**: a child's rows DO persist … but `list_sessions` filters those rows out, so no surface can
   re-open a closed child."* Same fact, written by the same project, in opposite directions.
3. **`sessions` has no `parent_session_id` column** (verified against `PRAGMA table_info`: id, cwd,
   created_at, title, capabilities_json, archived, context_usage_json, is_subagent, todos_json,
   sort_order, cost_usd, title_stage). The parent link exists only on the wire (`seams.rs:274`,
   `subagent.rs:157`) and in `task_sessions`. So `ON DELETE CASCADE` reaches a session's **own** rows
   only — **deleting a parent does not touch its children.**
4. **`DELETE FROM messages` has zero sites in the tree** (re-verified: `grep -rn "DELETE FROM
   messages" --include='*.rs' src-tauri/src/` → exit 1). The display transcript is append-only for the
   life of the database, with no bulk path.
5. **`VACUUM` / `auto_vacuum` / `incremental_vacuum` have zero sites** (re-verified: exit 1 over
   `src-tauri/src/`). Live `PRAGMA auto_vacuum` = 0.

**Compaction shrinks `native_messages` only.** `run_compaction` (`harness/compact.rs:441-519`) rebuilds
the vector and calls `replace_messages` → `Db::replace_native_messages` (`db.rs:1881`), whose first
statement is `DELETE FROM native_messages WHERE session_id = ?1`. **No code in `compact.rs` touches
`messages`** — a compaction *adds* two display rows for its card. The two tables diverge permanently,
by design: ADR 0047 even records that the summary trim *"destroys that text either way"*, while the
display rows for that text survive untouched.

**The precedent that makes the asymmetry sharp:** `docs/decisions/0025-…:37` records, for the
*crash-log* directory, *"**Nothing was ever deleted.** 862 files / 11 MB accumulated"* — fixed with
`MAX_CRASH_LOG_AGE_DAYS = 30` / `MAX_CRASH_LOG_FILES = 50` / `prune_crash_logs`
(`src-tauri/src/agent/crashlog.rs:55-57`, `:218`), tracked as issues #37 and #42. **11 MB of
diagnostic noise triggered an ADR and two issues. 1.7 GiB of transcripts has triggered nothing.** The
distinction (diagnostic noise vs the product's data) is defensible — but nothing in the corpus states
it, so the asymmetry is unexamined rather than argued.

### 4. The disk census — everything Fulcrum owns on this machine

| Bucket | Size | What it is |
|---|---|---|
| Repo `target/` | **29 G** | Cargo debug artifacts (`deps` 23 G, `incremental` 2.3 G) |
| `~/.cache/fulcrum-target/` | 2.6 G | Separate target dir for the harness crate |
| `~/.local/share/archimedes/` | **2.2 G** | `fulcrum.db` 2.17 GiB + `-journal` 8.7 KB + `supervisor.log` 2.5 MB + `.old` 5.2 MB + 2 × `crash-*.log` 16.5 KB |
| `~/.cache/pnpm/` | 1.5 G | **Machine-wide shared store — not Fulcrum-owned** |
| `~/.local/share/codes.fulcrum.desktop/` | **486 MB** | WebKitCache 481 MB + CacheStorage 3.5 MB + localstorage 400 KB + … |
| `node_modules` / `.tmp` / `.git` / `dist` | 566 MB | Dev tree |
| AppImage + live `/tmp` mount | 363 MB | 89 MB + 274 MB |
| **Stale pre-rename dirs** | **219 MB** | `com.fulcrum.desktop` 198 MB + `com.archimedes.app` 21 MB + `.config/com.fulcrum.desktop` 4 KB |
| Fulcrum-specific dev caches | 177 MB | `~/.cache/archimedes-tmp` 114 MB, `~/.cache/tauri` 48 MB, `~/.cache/tmp/archimedes-*` 13 MB |
| Config + keys | 68 KB | `~/.config/archimedes`, `~/.config/codes.fulcrum.desktop`, `~/.archimedes` |

**Two honest totals — do not collapse them:**
- **"Everything Fulcrum owns": ≈ 35.7 GB** (≈ 37.2 GB if the shared pnpm store is attributed here).
- **"What a user would call Fulcrum data": 2.7 GB**, of which one SQLite file is 2.17 GiB.

29 GB of the first figure is a dev-machine build cache that no shipped user has.

**The four data directories are not a bug.** `src-tauri/src/lib.rs:699-717` deliberately bypasses
Tauri's identifier-derived path and uses the `dirs` crate instead:

```rust
// The on-disk dirs are named `archimedes` (NOT the bundle identifier — Tauri's
// `config_dir()` / `app_data_dir()` append the identifier …)
let app_data_dir = dirs::data_dir().map(|p| p.join("fulcrum"))…
```

So app state (`db.rs` via `lib.rs:163`, crash logs, `settings.json`) lives under `archimedes/`, while
the identifier dir holds **only what wry/WebKitGTK and the window-state plugin place automatically**.
docs/decisions/0021-window-state-plugin.md *(its **Consequences** bullet, "The state file lands in **Tauri's** app data dir … **not** the `archimedes` dir the app deliberately uses via the `dirs` crate")* documents the split and uses the word *"deliberately"*.
Confirmed against the running process by open file descriptors, not inference: pid 1790154 holds
`~/.local/share/archimedes/fulcrum.db` and its `-journal`, and nothing under `com.archimedes.*`.

**Gap:** there is **no ADR for the data-dir decision.** The only rationale is commit `c10ebd79`'s
message (*"the old com.archimedes.app ended in `.app`, a macOS footgun"*), whose **stated** reason is
the `.app` collision — the identifier-decoupling is the mechanism it arranges, not a reason the commit
gives.

**The stale dirs are dead** — `git log -L` on the identifier key traces exactly
`a9767585 → com.fulcrum.desktop` (Sep 15) → `a04f7179 → com.archimedes.app` (Sep 28) → `c10ebd79 →
codes.fulcrum.desktop` (Sep 29), and the on-disk mtimes track that **to the day**. Zero references to
either old identifier in the tree. They are not empty (the Sep-28 DB holds 19 sessions / 539 messages),
but they are unreachable. **Reclaimable: 219 MB** — of which 196 MB is dead WebKitCache, only ~2.3 MB
is old databases. 0.6% of everything, 8% of live app data: *not* the disk problem.

**WebKitCache 481 MB** is WebKitGTK's own HTTP cache (`Blobs` 457 MB + `Records` 25 MB, 13,449 files),
dominated by **dev-mode traffic**: 15,857 records for `http://localhost` (the Vite dev server on :1420,
`tauri.conf.json:7-8`), then `w3.org` 1,619, `tailwindcss.com` 1,531, `github.com` 1,436. Purely a
cache — deleting costs re-fetch and nothing else. It lives in `~/.local/share` rather than `~/.cache`
because of wry's own acknowledged gap: `// TODO: Consider taking a cache_directory so this can be in
XDG_CACHE_HOME` (`wry-0.57.0/src/webkitgtk/web_context.rs:32-44`), which sets `base_cache_directory` =
`base_data_directory`. **No byte limit is in effect**: `WebsiteDataManager` exposes no size setter
(only `builder()` and `set_memory_pressure_settings()`), `set_cache_model` exists on `WebContext`
(`webkit2gtk-2.0.2/src/auto/web_context.rs:597`) and **wry 0.57 never calls it**.
Sources: [WebKitWebContext reference](https://webkitgtk.org/reference/webkit2gtk/2.28.3/WebKitWebContext.html),
[independent confirmation of the missing setter](https://github.com/th-lange/eve-online-tooling/pull/1116).

**Logs are bounded and irrelevant.** `debuglog` rotates at `MAX_LOG_BYTES = 5 MiB`
(`fulcrum/src/debuglog.rs:21`, `:84-88`) — proven by `supervisor.log.old` sitting at exactly
5,243,384 B while the current file is 2.45 MB, both generations of the same session across the
rotation boundary. `crashlog` caps at 30 days **and** 50 files. Total ~7.7 MB, permanently.

**None of this is surfaced to the user.** No byte-formatting helper exists anywhere in `src/`; no
registered Tauri command returns a size (`lib.rs:660-694`); the nearest affordance,
`src/components/settings/ClearDetachedSessionsDialog.tsx`, reports **counts, not bytes** (`:41`). The
2.17 GiB file, the 481 MB cache, and the 219 MB of stale dirs are invisible. `README.md:412-413` tells
users the DB *"contains your conversation text"* and not to send it — so there is no supported export
or size-reduction surface at all.

### 5. Growth rate — the arithmetic reproduces the observed file

| Metric | Value |
|---|---|
| Window | 2026-10-04 → 2026-11-14 (41.2 days, 40 active) |
| Sessions | 2,278 — **2,197 subagent**, 81 main |
| 2026-10 | 1,293 sessions (1,270 sub) → 1,011 MiB |
| 2026-11 | 985 sessions (927 sub) → 765 MiB |
| Per active day | Oct ≈ 39 MiB, Nov ≈ 55 MiB; peak day 64 MiB display (2026-11-06, 17,657 rows) |
| **Subagent bytes/session** | **median 653 KiB** (396 KB display + 245 KB native); mean 803 KB; max 5.8 MiB |
| Main bytes/session | median 939 KiB; mean 1.25 MB |
| Rows/session | subagent median 113; main median 211 |
| Row size | median 1,120 B, mean 3,409 B; **17.7% exceed one 4 KB page** |

Subagents/day peaks: **147** (2026-11-11), 126, 123, 118, 110, 109. Main sessions peak at 17/day — so
~9:1 subagent:main on heavy days. **100 subagents × 653 KiB ≈ 64 MiB/day**, and the measured peak
display day is 64 MiB. The observed rate is exactly what heavy orchestrated days produce; no anomaly
is required.

Evidence of the multi-wave runs that generate it: `docs/roadmap/fulcrum-harness-status.md:114-134`
(a 14-wave plan, each wave an autonomous run); `docs/features/improvement-correctness-seams-closeout.md:556-559`
(waves in parallel worktrees); `docs/decisions/0025-…:9` (the app's origin story is *"a panic during an
8-subagent fan-out"*).

**Projection:** ~640 MiB per 1,000 subagent sessions. The file crossed 2 GiB in 41 days; at the
observed mean (~55 sessions/day, ~35 MiB/day of file) **the next 2 GiB arrives in ~60 days.**

### 6. What a 2 GiB SQLite file actually costs

**Costs nothing** (checked, not assumed):
- **Capacity** — the limit is 4,294,967,294 pages regardless of page size, ~17.5 TB here, so this file
  is 0.012% of the ceiling ([sqlite.org/limits.html](https://www.sqlite.org/limits.html) §14).
- **Open time** — measured 5× against the live file: <10 ms, indistinguishable from a 1-row DB. SQLite
  reads the header and schema pages, it does not walk the file.
- **Read path** — the real UI-path query was measured at **3.3 ms** on this same file
  (`whole-window-jank-renderer-saturation.md:446`). **The size is not why anything is slow.**

**Does cost:**
- **`DELETE` never shrinks the file.** [sqlite.org/lang_vacuum.html](https://www.sqlite.org/lang_vacuum.html):
  *"when a large amount of data is deleted … it leaves behind empty space … Running VACUUM to rebuild
  the database reclaims this space."* With no `VACUUM` anywhere and `auto_vacuum = 0`, a mass delete
  would drop rows and leave a 2.17 GiB file. Deleting the 2,153 unarchived sessions reclaims 0 file bytes.
- **Freelist is a one-way ratchet** — free pages are *reused*, never returned
  ([fileformat §1.5](https://www.sqlite.org/fileformat.html)). Good news: a purge followed by regrowth
  consumes the 41 MB freelist first rather than doubling the file. Bad news: the file only ever grows.
- **Write amplification is the real mechanism.** `tool_call_update` rebuilds and re-upserts the **whole**
  row payload from accumulated state on every streaming frame
  (`normalize.rs:772-803` via `merge_json`), and `tool_execution_update` emits one such frame per live
  partial. A 1 MB result streaming N updates is rewritten whole N times, spilling to overflow-page
  chains ([fileformat §1.7](https://www.sqlite.org/fileformat.html)). 17.7% of rows (63,908) exceed one
  page. That is what the ~20% non-payload overhead is made of.
- **Backup is the whole file, always** — `VACUUM INTO` / the backup API copy everything; this very
  research had to snapshot the live file to read it.
- **WAL checkpoint cost changes shape when `2ae39645` ships** — autocheckpoint is ~1000 pages
  ([wal §6](https://www.sqlite.org/wal.html)) and `wal_checkpoint(TRUNCATE)` was measured at **81 ms**
  on a 703 MB DB (`…jank-renderer-saturation.md:288`). Crucially checkpoint cost tracks **WAL content,
  not database size** — so it is the *row sizes* that bite, not the 2 GiB.

## Unresolved Contradictions

1. **WAL or rollback journal.** The code asks for WAL (`db.rs:937-963`, with a readback because the
   mode "refuses silently"); the live DB reports `journal_mode = delete` and an `fulcrum.db-journal`
   file exists. Both researchers independently attributed this to the installed AppImage (Nov 11)
   predating commit `2ae39645` (Nov 14, **untagged** — `git tag --contains 2ae39645` is empty, newest
   tag `v0.13.0`), corroborated by `strings` on the running binary finding the app's
   `"db journal degrade"` sentence 0 times while a current `target/debug` build finds it once.
   Consistent across two independent instruments, but read off binary inspection rather than a version
   report. **Consequence either way:** rollback-journal makes the on-disk high-water mark permanent.
2. **Is 481 MB of WebKitCache steady state or unbounded growth?** No primary source for WebKit's
   eviction formula was found; "sized by a heuristic tied to free space" is community-report level
   only. 70 GB free is consistent with both. **Not determined.**
3. **`record_messages_batch` (`db.rs:1555`) has no production caller** — `persist_display` still loops
   `record_message` per row (`agent/harness/store.rs:120-129`), documented as "moved verbatim". Whether
   that is intentional cannot be determined from the code alone.

## Gaps

- **`codemode` nested-call bound is unknown.** No constant caps how many nested tool rows one call may
  settle; 67 is proven achievable by the 1.15 MB row, the practical maximum is not established.
- **The `read`-tool image path is unbounded and untested.** `fs_tools.rs:37-53` base64-encodes a whole
  file with no size check; the 10 MiB cap guards **composer attachments only**. Not exercised with a
  >10 MiB image.
- **Whether the 2,197 subagent sessions belong to parents the user still has is unanswerable from the
  schema** (no parent column). 0 `messages` rows are FK-orphaned, so the FK is the only link and it
  says nothing about parentage.
- **`~/.cache/tmp/archimedes-*`** — 520 dirs, 13 MB, `archimedes-prompt-*` / `-agents-*` / `-skills-*`.
  Leak or by-design TTL: not determined.
- **Whether anything else on the machine reads the `com.archimedes.*` dirs** (a desktop-file launcher,
  an old AppImage with a pinned identifier, a backup tool) — only the repo tree and running processes
  were checked.
- **`du` reports block size, not apparent size**, and this filesystem may compress, so `target/` at 29 G
  may be smaller on physical media.

## Corrections and additions, 2026-11-22

Re-measured live (read-only `PRAGMA` + `dbstat` against the running database) and re-read the code at
`94af00d1`, where `storage/db.rs` **no longer exists** — it was split into `storage/db/` (ADR 0113).
Four things in this report are now false or sharper than they were. None changes the diagnosis; one
reverses a design conclusion.

**1. WAL shipped — Contradiction 1 is CLOSED.** `PRAGMA journal_mode` now reads **`wal`** (and the
on-disk files are `fulcrum.db-wal` / `-shm`, no `-journal`). The report's own explanation was
correct: the installed AppImage predated the WAL commit, which was untagged at measurement time. It has
since shipped. The consequence the report drew — *"rollback-journal makes the on-disk high-water mark
permanent"* — no longer applies to new writes.

**2. The freelist is not 41 MB, it is ZERO — and that is worse.** The report found 10,660 free pages
(41 MB) and concluded the file "only ever grows". Measured now: `freelist_count` = **0**,
`page_count` = 724,733, `auto_vacuum` = 0, file = 2,968,428,544 B. The freelist did not shrink —
**subsequent writes consumed it**, exactly the reuse the report predicted. So the file has never once
returned a page to the filesystem, and with `auto_vacuum = 0` and zero `VACUUM` sites in
`src-tauri/src/` (re-verified, `grep` exit 1) it never will on its own. The report's
"DELETE does not shrink the file" is not a caveat on a future fix, it is the **entire** mechanism by
which a fix succeeds or fails: a prune that ships without a `VACUUM` story reclaims 0 file bytes.

**3. The "not expressible" conclusion is too strong — the parent link is obtainable, just not for free.**
> **Partly superseded (design, same day).** The "cross-repo change" cost named below is **wrong**: the
> desktop owns the schema (every `sessions` column was added by a desktop `gate(…)`) and the router can
> fill the parent in after the crate creates the row. See "Approved design" part 1. The racy-delivery-id
> finding stands and is the basis of the design's write guard.
The report proved correctly that `sessions` has **no** parent column (re-verified against
`PRAGMA table_info`: id, cwd, created_at, title, capabilities_json, archived, context_usage_json,
is_subagent, todos_json, sort_order, cost_usd, title_stage) and that `cwd` is a Space-level proxy that
would over-delete. It then concluded the archive-triggered half *"requires a schema change as its
prerequisite"*. True of the *column*. But the parent id is **already in the desktop's hands** on every
child frame: `route_event(session_id, is_subagent, evt)` receives the **parent's** delivery id while the
payload carries the **child's** `sessionId`, and the router already computes exactly that pair
(`src-tauri/src/agent/session/router.rs:75-90`). So the desktop could populate a parent link itself.
Two hard reasons it is not free, both verified:
  - `SessionInfo` is **the pinned crate's type** (`src-tauri/src/types.rs:21`,
    `pub use fulcrum_harness::store_rows::{ContextUsage, SessionInfo}`), and the subagent row is created
    *inside* the crate (`fulcrum-harness-0.3.1/src/persist.rs:279` `ensure_session_row`). Adding a field
    to what gets persisted is a **cross-repo change to `archimedes-codes/fulcrum`**, not a desktop edit.
  - The delivery id is **racy by design**: `pump.rs`'s `delivery_id` falls back to the *child's own id*
    once `drives` has removed the entry — which the crate documents as reachable after teardown. So
    "parent" derived from `delivery_id` is correct for most frames and **silently wrong for a child's
    last ones**. A retention rule must not key on a field that can name the wrong session.
  **Net:** the column is still not worth building for bytes, but the reason is now "cross-repo cost +
  a racy source", not "inexpressible". See correction 5 for why the trigger itself is unnecessary.

**4. The `db.rs:1628`/`:1635` citations in this report are dead.** The `is_subagent = 0` filter now
lives in `src-tauri/src/storage/db/sessions.rs:248` and `:255` (both arms of `list_sessions`), plus
`:295` (`session_recency`). The behaviour is unchanged; only the paths moved.

**5. The archive trigger is unnecessary — which removes the proposal's whole prerequisite.**
> **Superseded by the design (same day).** True as a *bytes* argument, and the owner overruled it on
> other grounds: the archive trigger makes retention **user-caused and immediate** rather than a timer,
> and the one-time upgrade sweep covers what no trigger can reach. Do not read this as "skip the trigger".
`list_sessions` filters `is_subagent = 0` in **both** arms, so a child's transcript is unreachable
whether or not its parent is archived. Scoping a prune on `is_subagent` + an age bound therefore gets
**the identical reclaim with no schema change and no cross-repo dependency.** The parent column buys
attribution (a future debug view), not bytes. This is why the 2026-11-14 section's "⇒ requires a schema
change" should not gate a first implementation.

**6. Reclaim measured at a 24 h age bound** (2,583 of 2,639 subagents settled; `sessions` 2,779 rows,
`messages` 467,934, `native_messages` 423,499):

| Quantity | MB |
|---|---|
| Subagent display payload, all rows | 1,354.7 |
| … kept as the newest row per session | **23.4** |
| ⇒ display rows deletable | **1,331.3** |
| Subagent `native_messages` deletable | **710.7** |
| **Total** | **2,042 of a 2,825 MB file (72%)** |

Reproduces the 2026-11-14 last-row census exactly (2,447 children end on `agent-text`, 77 on
`tool-call`, 73 on `agent-thought`), so **keep `MAX(id)` per session and do NOT filter on
`kind = 'agent-text'`** — a kind filter keeps *nothing* for the 6% that end on another kind.

**7. New hazard, found in the write path: the display write is an UPSERT, so a prune can be undone —
and the row that comes back is mis-ordered.**
`record_message` (`db/messages.rs:28`) and `record_messages_batch` (`:85`) both use
`ON CONFLICT(session_id, kind, message_key) DO UPDATE SET payload_json = excluded.payload_json` — not
an insert-if-absent, but functionally an **upsert that inserts when the key is absent**, which is all
resurrection needs. Display rows reach it through `BatchingPersistence`, which **buffers rows per slot
and flushes on an interval**. A prune that deletes a session's rows while its slots are still in that
buffer will have them **re-inserted by the next flush**. Three consequences, each worse than the last:
  - the reclaim is silently undone;
  - the resurrected row gets a **new, larger `rowid`**, and every read orders by `id`
    (`messages_for` `:112` `ORDER BY id`; `messages_page` `:139`/`:159`) — so it reappears **at the END
    of the transcript**, out of its original position. This is a correctness defect, not just a size one;
  - because the `sessions` row is deliberately **kept**, the FK does **not** refuse the late insert. Had
    the parent row been deleted, `PRAGMA foreign_keys` would reject it. Keeping the row is exactly what
    makes this failure silent.
  Any prune must therefore be gated on the batch buffer holding nothing for the target sessions (or run
  only when nothing is live, which subsumes it). Not previously recorded anywhere.

**8. An age bound alone is unsafe as a settle test — ADR 0055 says so.** ADR 0055 removed the absolute
duration bound precisely because *"a Worker that deadlocks INSIDE a tool keeps an outstanding
`tool_call_id` forever and is therefore never reaped"* — so a live child can be older than any age
bound. An age bound is a necessary but **not sufficient** guard; the second guard must be that nothing
is running when the prune executes (which also satisfies hazard 7). `SessionManager::session_count()`
(`agent/session/mod.rs:1456`, rows whose `live` slice is set) is the existing accessor.

**9. Three claims in this report are false — corrected at ADR 0118, which is written against the
corrections.** 9a and 9b arrived as fan-in from the implementation tasks; 9c was found when this work was
re-based onto `1428c941` and re-probed.

  a. **The idle gate is THREE conditions, not the one part 6 names.** Part 6's "Why this is safe" rests safety
     on `SessionManager::session_count() == 0`. That is **not sufficient**: a running Subagent session is
     **invisible** to `session_count()`, because `row.live` is set at exactly one production site (the
     main-session start/resume path) and a Subagent session never passes through it. The crate says the same
     thing about its own accessor — a subagent Worker **"is NOT in `workers`, so `test_session_count` never
     sees it"**. The gate is `session_count() == 0` **AND** `WorkerManager::test_session_count() == 0` **AND**
     `WorkerManager::test_drive_count() == 0`, and the third term is the one that sees an in-flight child.
     **Part 6's "Why this is safe" is superseded as written**; the corrected gate is in ADR 0118, because that
     gate is what answers the ADR 0055 objection correction 8 raises.

  b. **"self-heals on the next frame" (part 2) is false.** The crate inserts the `drives` entry once, at
     dispatch, and removes it at teardown — it is never re-inserted. A delivery-id miss can therefore only
     occur at the **end** of a child's stream, and no later frame exists that could resolve it. The **guard is
     still correct** (skip when `session_id == child_id`; leave `parent_session_id` `NULL`; never invent a
     parent) but the *reason* given here is wrong, and the consequence is weaker than claimed: a child whose
     delivery id raced keeps `NULL` **permanently**. Do not repeat "self-heals" anywhere — a doc that ships it
     ships a recovery mechanism that does not exist.

  c. **"`0117` is free" — twice, in "What must be fixed in the same change" and in "Recording constraint
     for the design" — is FALSE, and the sentence is the reason the number moved.** Both clauses were
     verified against the directory at `94af00d1` and were true there. `1428c941` carries
     `docs/decisions/0117-a-frames-delivery-address-is-a-ui-scope-key-and-never-a-reply-address.md` — a
     **different** decision, about a frame's delivery address being a UI-scope key and never a reply address
     (the 255m55s `get_artifact` board hang). **The retention ADR is `0118`**, verified free against the
     directory and against `git log --all --diff-filter=A` at `1428c941`. This is `AGENTS.md`'s ADR-collision
     rule doing exactly what it exists to do: the number was checked once, at a base, and a decision landed
     after the check. The two neighbouring ADRs share a subject (**Subagent session**s) and share no
     decision; `0118` says so in its own "What this is NOT" section so a reader cannot conflate them. Do not
     edit the two clauses above — they are the record of what was true on 2026-11-22 — but do not re-cite
     `0117` as free either.

## Proposed direction (user-proposed 2026-11-14 — measured feasibility, NOT a design)

> **Read "Approved design (2026-11-22)" before acting on anything below.** Three claims here are
> superseded: *"not expressible against the current schema"* (corrections 3 and 5 — the parent id is
> obtainable desktop-side, and the trigger question was settled by the owner, not by the byte count);
> the 2,107 MB ceiling (correction 6 measures **2,042 MB at a 24 h age bound**); and *"nothing can
> display the kept summary"* — **false**, the parent's own `subagent` tool-result row already carries the
> child's report and `ToolCallCard` renders it. The rest stands.

> *"If a session is archived, and sub-sessions it has — so subagent runs — should be deleted, but only
> the final message (usually a summary) kept. This should help cut down the DB size."*

Measured against the live DB. The **intent is sound and the reclaim is large**, but as stated the rule
is **not expressible against the current schema**, and deleting would not shrink the file. Three
findings, one per clause.

### "usually a summary" — ✅ verified, and the kept payload is tiny

The premise is correct. Of 2,597 subagent sessions, **2,447 end on an `agent-text` row** (77 end on
`tool-call`, 73 on `agent-thought`), and those rows are genuine closers, not stubs — **2,253 of 2,447
exceed 2 KB**, and sampling them shows real final reports:

> *"All five steps done. The full triage report is above. To re-state the verdict compactly: **#139 is
> genuinely open** — created 2026-10-15, zero activity since creation…"*

**Keeping only that one row per subagent reduces 1,384 MB of subagent display payload to 22.9 MB** — a
98.4% cut of the display side, at a cost of ~23 MB total for the whole history of every subagent ever
run. That is a very good trade, and it is exactly the shape the idea proposes.

### "sub-sessions it has" — ❌ the schema cannot name them

**There is no parent link in the database.** `parentSessionId` exists only in the **in-memory frontend
store** (`src/lib/tauri/types.ts:689`, read at `SubagentTranscript.tsx:80`,
`SubagentDelegatingCard.tsx:127`) and **on the wire** (`fulcrum-harness-0.2.0/src/harness/dispatch.rs:36`,
`seams.rs:274`) — it is **never persisted**. `PRAGMA table_info(sessions)` has no parent column, and
`task_sessions` (80 rows, 33 tasks) points at **0 subagents** — it links *board cards* to *main*
sessions only.

So "the sub-sessions of this archived session" is **not a query that can be written today**. The only
available proxy is `cwd`, and it is Space-level, not session-level: **9 distinct `cwd` values across
2,639 subagents** against 8 across 139 mains. A `cwd` join attributes a subagent to a *Space*, never to
the session that spawned it — so it would over-delete, sweeping up a live session's children because an
unrelated session in the same Space was archived.

**⇒ This clause requires a schema change (a persisted `parent_session_id` on `sessions`) as its
prerequisite.** That is the one durable thing this proposal costs, and it is also the thing that would
finally make the ADR 0025 "hidden ephemeral rows" attributable at all.

### "should be deleted" — ⚠️ two hard mechanics, one of them bigger than the proposal

1. **`DELETE` does not shrink the file.** No `VACUUM` exists anywhere (§3). Deleting rows would leave a
   2.8 GB file with ~2 GB on the freelist — the size problem survives the delete unless a `VACUUM` (or
   `auto_vacuum`) ships with it. `VACUUM` rewrites the **whole** file and cannot run inside a
   transaction; against this file that is a multi-second, whole-file operation on a live DB.
2. **The `native_messages` half is dead weight that needs no parent link at all.** **723 MB** of
   subagent `content_json` is *unconditionally* unreachable: `native_messages` is read only by the
   resume path, and **no surface can resume a closed child** (`src/store/sessions.ts:72-76` — *"nothing
   can ask for that transcript back … no surface can re-open a closed child"*). So the 723 MB can be
   reclaimed by scoping on `is_subagent` + settled, **independent of the archive trigger and independent
   of the missing parent column**. It is the larger and the strictly easier half.

**Reclaim ceiling: ~2,107 MB of a 2,825 MB file** (1,384 − 23 display + 723 native), and note the file
**grew 2,225 MB → 2,825 MB (+600 MB) during the hour this research ran** — the multi-wave runs are
writing right now, which is why the ceiling is quoted against the later figure.

### The gap this proposal exposes

Deleting the children but keeping the parent's summary is right — but **nothing can display the kept
summary today.** The subagent sheet reads the in-memory `useSubagents` store
(`SubagentTranscript.tsx:68`, `MAX_CLOSED_ENTRIES = 20`), never the DB, and `load_history` can only be
asked for a session the lists can name. So the 23 MB kept is kept **for a reader that does not exist** —
the same defect that made the original 1.68 GB pointless, just at 1/70th the size. If this direction is
taken, the kept row needs a reader (the parent's delegating card showing its child's final report) or
the right thing is to delete the subagent row **entirely** and keep nothing.

**Sequencing implication:** the parent column is a prerequisite for the archive-triggered half; the
723 MB `native_messages` half is not gated on it; and neither is worth shipping without a `VACUUM`
story, or the file stays 2.8 GB with the bytes merely moved to the freelist.

## Approved design (2026-11-22) — supersedes both "Proposed direction" and "Approved scope"

> **Terminology, settled against `CONTEXT.md` first.** The predicate is a **closed Subagent
> session** — one whose **Worker process** has exited, which is terminal and irreversible because a
> Subagent session is *ephemeral, no resume* (glossary, ADR 0025). **Do not write "settled"** —
> `agent_settled` is a *turn*-level event that fires many times per session, and the glossary lists
> "Settle timeout" under _Avoid_ precisely because conflating turn-end with liveness was the defect
> ADR 0055 existed to fix. Nor **"Dead"** — a child that finished successfully is not a **Dead
> Subagent**, which means specifically *silent with nothing in flight for the Dead bound*. The two
> tables are the **stored display rows** (`messages`) and the **provider transcript**
> (`native_messages`) — `CONTEXT.md:332`, not "display/native transcript".

Six parts. This **supersedes the "archive trigger is unnecessary" argument in correction 5** — the
owner chose the archive trigger anyway, and correctly: correction 5 measured only *bytes*, and the
archive trigger's real value is that retention becomes **user-caused and immediate** rather than a
timer. The one-time sweep then covers what no trigger can reach.

**1. `sessions.parent_session_id`** — nullable, **no `DEFAULT`**. `NULL` means "parent never known",
which is honest for the ~50% already orphaned; a `DEFAULT` would invent a parent, re-creating the
phantom-`$0.00` defect the `cost_usd` migration refuses (`db/mod.rs:686-696`). Added by a desktop
`gate(&mut conn, "sessions", "parent_session_id", …)`. **No crate change** — this corrects correction
3: `SessionInfo` being the pinned crate's type does not block it, because the crate's
`ensure_session_row` creates the child row and the desktop fills the parent in afterwards.

**2. The router writes it.** `route_event(session_id, is_subagent: true, payload{sessionId})` is the
single funnel for every child frame and already holds `self.driver.db` (`router.rs:317`). Write AFTER
`p.apply(…)` so the row exists. **Guard: only when `session_id != child_id`** — when they are equal the
crate's `drives` lookup missed and the delivery id is the child's own id, the racy case `pump.rs`'s
`delivery_id` documents. Skipping is *safe*: it leaves `NULL`, never a wrong parent. Idempotent,
self-heals on the next frame. A parent is always a main session (`subagent` is stripped from a child's
tools), so one column and two levels.

**3. Archive prunes its closed children.** `set_session_archived(id, true)` → per closed child:
`BatchingPersistence::flush_session(child)`, then delete every `native_messages` row and every
`messages` row except `MAX(id)`. **Inline, not deferred** — a parent's children are hundreds of rows;
only the `VACUUM` is expensive.

**4. Delete prunes its children** — the same verb. This is the case the archive trigger can *never*
reach: **1,325 of 2,643 existing children (50.1%)** have a parent that was already deleted, because
`ON DELETE CASCADE` destroys the parent's rows (the ones naming the children) while the children
survive. Delete is confined to stored sessions (Archived + Detached per ADR 0016), so no live-parent
path exists to guard.

**5. One-time upgrade sweep, marked by `PRAGMA user_version`.** Verified unused (`grep` exit 1), so it
needs no meta table and no schema change. On boot, if below the marker: sweep every closed child older
than **24 hours**, then set the marker. **Not inside `Db::open`** — `db/mod.rs:556-558` records that the
gates are "the expensive writes … the reason an upgrade-first open used to stall the window", and a 2 GB
delete there reintroduces exactly that stall. The precedent for the *shape* (one-time, destructive,
idempotent-by-construction, one transaction) is `db/mod.rs:575-584`, the `agent_id` drop-migration.

**6. `VACUUM`** — background, after boot, off the main thread, only when
`SessionManager::session_count() == 0`, and only when `freelist_count × page_size` exceeds a threshold.
Accepted consequence: `Db` holds ONE `Connection` behind a `Mutex`, so a `VACUUM` blocks every other DB
verb for its multi-second duration; the idle gate mitigates, it does not cure.

**Why this is safe.** The idle gate is what makes it *correct*, not merely polite. `session_count() ==
0` means no session has a `live` slice, so no child can be running — which answers ADR 0055's objection
to a duration bound alone (a child deadlocked inside a tool holds an outstanding `tool_call_id` forever
and is **never** reaped, so it can outlive any age bound). For the archive and delete triggers,
"closed" plus the buffer bound covers it: `DEFAULT_FLUSH_INTERVAL` is **250 ms** (`batching.rs:276`) and
the buffer is **in-memory only** (no `CREATE TABLE` in `batching.rs`), so a >24 h-old child cannot have
rows in it — **the age bound closes the resurrection hole for the sweep by construction**, and the two
triggers close it explicitly with `flush_session`.

**Reclaim: 2,042 MB of a 2,825 MB file (72%)** at upgrade, keeping 23.4 MB of final reports.

**The reader question is CLOSED, and the report was wrong about it.** "The kept row has no reader" is
**false**. A child's final report is delivered to the parent as the `subagent` tool result and persisted
in the **parent's own** stored display row — `payload_json.rawOutput.content[0].text`, which this change
does not touch — and `ToolCallCard` renders `rawOutput` on expand (`ToolCallCard.tsx:31`, `:71-73`).
Measured: **1,102** `subagent` tool-call rows in main sessions carry a `rawOutput`, **961** of them over
500 chars, max **212 KB**; of the 2,449 children whose last display row is `agent-text`, **889 (36.3%)**
match a parent's `rawOutput` on a 160-char prefix. So the kept row is partly **redundant**, and it is
kept anyway (owner's decision) for 23.4 MB — 0.8% — because the 64% that do not match have not had
their cause measured, and the child's own last row is the only verbatim copy for those.

### What must be fixed in the same change

Four verified items, each detailed under "Docs the change must confront" below: the stale
`subagent-sessions.md`; `transcript-diff-channel.md`'s now-false `verified-by` probe; the §5.1 "no data,
no knob" posture the `VACUUM` threshold must answer with a measurement; and an appended `## Amendment`
section on ADR 0025 retiring *"inspectable in a debug view"* (`0117` free; `superseded-by:` is reserved
for whole-decision replacement and is **not** the instrument here).

**Status (2026-11-23): ruled.** The six parts above are ADR 0118, and the four items named in the paragraph
immediately above are corrected in that ADR's own commit. The `VACUUM` threshold the design left as "a threshold" is
`VACUUM_FREELIST_THRESHOLD_BYTES` = 256 MiB. **What is measured is that a gate is required; 256 itself is chosen.**
`VACUUM` costs about the same whether there is anything to reclaim or not (6.9 s and +1 GiB of peak disk to reclaim
**nothing** at an 847 MiB file with an empty freelist), so the gate is what makes it runnable at all — and 256 MiB is
one week of growth (≈33 MiB/day) rounded to a power of two, not a measured optimum. ADR 0118 says so in those words.

## Approved scope (2026-11-22) — decided, not yet designed

> **Superseded by "Approved design (2026-11-22)" above.** Kept as the record of the scope decision.
> Its "the archive trigger was dropped" and "no schema change" lines are **no longer the plan** — the
> owner reinstated the archive trigger and the `parent_session_id` column, and added the one-time
> upgrade sweep. Its measurements still stand.

Put to the owner as three questions with measured figures; these are the answers. **This records a
decision, not a design** — no code was written, and the card is in research to have the design written.

1. **Full prune of settled Subagents.** Delete each settled `is_subagent = 1` session's
   `native_messages` **entirely**, and its `messages` rows **except the newest one** (`MAX(id)` per
   session, regardless of `kind`). The `sessions` row survives (0.6 MB for 2,639 rows, and it carries
   `cost_usd`). Chosen over "native-only" (710 MB) and "delete everything, keep nothing" (2,081 MB):
   keeping the final report costs 23.4 MB — 0.8% — and preserves ADR 0025's inspectability intent.
   **The archive trigger was dropped** (correction 5), so there is **no schema change**.
2. **`VACUUM` runs in the background, after boot, off the main thread, only when idle.** Accepted
   knowingly with both stated costs: the reclaim lags, and a `VACUUM` can contend with a live run's
   writes. A second accepted consequence: `Db` holds **one** `Connection` behind a `Mutex`, so a
   `VACUUM` blocks every other DB verb for its whole (multi-second, on this file) duration. The idle
   gate is the mitigation, not a cure.
3. **Autonomy:** run unattended to review/finish.

**Settle test = an age bound AND an idle gate, never an age bound alone** (correction 8, ADR 0055).
**The prune must respect the batch buffer** (correction 7) or a flush resurrects the rows it deleted.

Out of scope, deliberately: the `parent_session_id` column; a *reader* for the kept final report (the
2026-11-14 section proved none exists, so the 23.4 MB is kept for a future surface, not a current one);
`agent-thought` retention in **main** sessions; `codemode`'s unbounded nested-call payload; the
unbounded `read`-tool image path; the 481 MB WebKitCache; the 219 MB of stale pre-rename dirs.

**Recording constraint for the design.** ADR 0025's justification is the parenthetical *"never archived,
hidden from Space lists, inspectable in a debug view"* — and the rows were persisted precisely because
they were *"previously discarded, which is why a 32-minute subagent's work was un-inspectable after the
fact"*. **Deleting at 24 h re-creates that defect on a delay**, so the new decision must say what changed
in the *argument*, not merely that the bytes are large. This repo's instrument for that is an
`## Amendment (YYYY-MM-DD) — <scope>` section appended to the original file, opening by naming what still
stands and stating *"This ADR is NOT superseded"* — 33 of 109 ADRs use it, and ADR 0025 already carries
one (its 2026-10-18 crash-log amendment). `superseded-by:` in front matter is reserved for whole-decision
replacement. `0117` is free (verified against the directory *and* `git log --all --diff-filter=A`; the
sole duplicate is the pre-existing `0086`).

## Docs the change must confront (each VERIFIED at `94af00d1`)

Three pieces of existing prose interact with this change, and two of them are already wrong.

- **`docs/features/subagent-sessions.md` is already false, and the retention ADR will be blamed for it.**
  Its `status: live`, `last-verified: 2026-10-27` copy still says *"Subagent sessions are **ephemeral**
  (the driver's `db` is `None` — the child's `native_messages` writes go to a throwaway `Db` discarded on
  teardown)"* (`:31-32`) and still describes opening a *"throwaway child `Db` … guarded by a
  `TempFileGuard`"* (`:85-86`, `:90-91`, `:117-118`). **ADR 0025 deleted that machinery on 2026-10-04**
  (`open_throwaway_db`, `TempFileGuard`, the FK dance) — and `grep -rn "open_throwaway_db\|TempFileGuard"
  --include='*.rs' src-tauri/src/` is **exit 1** today. The stamp post-dates the deletion. A reader who
  trusts that section concludes subagent rows never persist at all, and that this retention rule is a
  no-op. Fix it while touching subagent persistence, not after.
- **`docs/features/transcript-diff-channel.md` has a self-declared falsifiable claim this change
  breaks.** Its `verified-by:` states *"`grep -rn "DELETE FROM messages" src-tauri/src/` hits exactly one
  line — a doc-comment … **not a live statement**"*. Verified exit-1-for-a-live-statement today. The
  first real `DELETE FROM messages` **makes that sentence false**, and it is in a `verified-by:` stamp
  that advertises itself as re-runnable. Update it in the same commit that adds the delete.
- **`docs/features/transcript-render-perf-known-gaps.md` §5.1 sets a precedent the `VACUUM` threshold
  must answer.** It declines to tune `wal_autocheckpoint` — *"un-tuned, on purpose"*, *"tuning the
  autocheckpoint blind … would trade one stall"* — i.e. this corpus has an explicit **"no data, no
  knob"** posture on DB tuning. A `VACUUM` freelist threshold is a **first-ever tuning decision** on this
  database, so it needs its own argued paragraph (with the measurement that justifies the number) or it
  inherits that objection. The same file's §5.3 also records that `insert_native_message` is deliberately
  unbatched because batching reddens `src-tauri/tests/ipc.rs::a_subagent_transcript_persists_as_a_hidden_ephemeral_row`
  — ADR 0025's pin — which a background deleter could race.

**The question the decision must actually answer — ANSWERED, and the answer was "the report was wrong".**
The claim that the kept final-report row has **no reader** (§"The gap this proposal exposes", and the
re-verification above) is **false**. A child's final report is delivered to the parent as the `subagent`
tool result and persisted in the **parent's own** stored display row — `payload_json.rawOutput.content[0].text`,
which this change does not touch — and `ToolCallCard` renders `rawOutput` on expand (`ToolCallCard.tsx:31`,
`:71-73`). Measured on the live DB: 1,102 `subagent` tool-call rows in main sessions carry a `rawOutput`,
961 over 500 chars, max 212 KB; of the 2,449 children whose last display row is `agent-text`, 889
(36.3%) match a parent's `rawOutput` on a 160-char prefix. So the row **does** have a reader, and is
partly **redundant** with it. It is kept anyway for 23.4 MB (0.8%), because the 64% non-matching majority
have not had their cause measured and the child's own last row is the only verbatim copy for those. See
"Approved design" for the full resolution.

**And the reviewer question the ADR should pre-empt:** `resume_native_session`
(`src-tauri/src/agent/session/mod.rs`) has **no `is_subagent` guard** — verified, the function body never
mentions the flag. The only thing preventing a child resume is that no UI list ever names a child id. So
deleting settled children's `native_messages` cannot break a *reachable* path, but the ADR should say so
explicitly, because "what if someone resumes it?" is the first question this change invites.

## Related

- `docs/research/whole-window-jank-renderer-saturation.md` §4–§5 — the prior census paragraph (§3 above);
  it eliminated DB size as a *jank* suspect and never asked the retention question. Not superseded:
  different subject.
- docs/decisions/0025-sessions-in-worker-processes.md — the subagent-persistence decision this
  report audits *(its **Consequences**, "**The throwaway-DB machinery is deleted**" bullet)*; its "**Nothing was ever deleted.** 862 files / 11 MB accumulated" bullet — the crash-log precedent.
- `docs/decisions/0016-session-archive-first-delete.md` — why archive reclaims nothing.
- docs/decisions/0022-native-harness-only.md — the two-table decision *(the "**What goes:**" paragraph and its first **Consequences** bullet)*.
- docs/decisions/0008-inline-attachment-persistence.md — the growth concern that did not
  materialize, and its unused escape hatch *(its **Consequences**: the growth bullet and the "**Escape hatch:**" bullet)*.
- `docs/decisions/0118-a-closed-subagent-sessions-transcripts-are-pruned-at-24-hours-and-vacuum-needs-a-measured-freelist.md`
  — the ruling this report's §"Approved design (2026-11-22)" fed. The report stands as the measurement, the ADR is
  the decision; it adds the `VACUUM` measurements §5.1 of `docs/features/transcript-render-perf-known-gaps.md`
  asked for and amends ADR 0025's never-implemented "debug view" rationale. Not superseded: this file is the census,
  and a census does not expire because the thing it counted got a rule.
