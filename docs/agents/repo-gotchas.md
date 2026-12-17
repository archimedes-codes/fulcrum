# Repo gotchas

Traps that have each cost a run real time. Read this when you are about to trust
the output of `gh api`, `git check-ignore`, a file move between the two packages,
or a `docs/roadmap/` deletion.

`AGENTS.md` keeps a one-line statement of the ones that change how you work; this
file carries the evidence, the wrong answer each instrument gives, and the
re-runnable check.

- **The squash-merge convention silently orphans the commit hashes the docs cite — and "the docs"
  includes `.ts`/`.tsx`/`.rs` comments and doc-comments, which are durable prose too** (ADR 0125 §1).
  `docs/decisions/` + `docs/features/` cite **52** distinct 7-hex tokens that resolve to
  commits; **17** are unreachable from `main`, and **10** of those resolve nowhere at all —
  not locally, not on GitHub. Measured at `6f501ab`, re-runnable as:
  `git grep -hoE '\b[0-9a-f]{7}\b' -- docs/decisions docs/features | sort -u` then keep each
  token where `git cat-file -e "$h^{commit}"` succeeds and
  `git merge-base --is-ancestor "$h" HEAD` fails. The cause is structural, not neglect: the
  convention above lands one squash commit, so every per-issue commit the branch described
  becomes unreachable the moment the branch is deleted. Seven of the seventeen still resolve
  because GitHub keeps `refs/pull/N/head` after the branch is deleted — **but only if you have
  fetched those refs** (`git fetch origin '+refs/pull/*/head:refs/remotes/origin/pr/*'`), so
  they are unresolvable in a normal clone, which is what a reader has. Worse case seen live: a
  **dangling stash-commit** cited as forensic evidence is local to one machine and dies to
  `git gc`'s default two-week prune. So: in durable prose — **including a comment in a shipped `.ts`,
  `.tsx` or `.rs` file** — anchor **content-first**, in this order: **file + symbol + test name** (it
  cannot be orphaned at all), then **ADR / issue number**, then **PR number**, then the
  **`main`-reachable squash commit**; **a branch-local hash is never the citation**. And when a hash is
  the *evidence* for a claim — "this shape existed and was wrong" — **quote the text verbatim *before*
  the hash goes** so the claim survives the object. The ranking, the three rejected alternatives
  (quote-then-strip as a general policy, re-point-to-squash as the default, a CI guard) and the guard's
  revisit condition are **ADR 0125**.
  `AGENTS.md` itself was the source of this trap: it told the run to squash, and the docs it
  inherits already cite pre-squash hashes.
  **The scope sentence was the bug, and the reachability asymmetry is the proof it was never applied to
  code.** Re-measured with `{7,8}` on 2026-12-01, on the branch that amended this bullet — dated rather
  than anchored to a hash, because a hash written here would be the very trap this bullet describes and a
  branch name does not survive the squash either. Scope the measurement to `docs/decisions` +
  `docs/features` **only** — the figure does not survive folding `docs/research` in, which changes the
  site count and moves the share, so never write "of 830 sites" without re-measuring:
  `docs/decisions` + `docs/features` → **463** citations resolving to commits, **224 reachable (~48%)**;
  `src/` → **0 of 23**; `src-tauri/` → **2 of 7**, both on `main`'s first-parent line (one a `parents=2`
  squash commit, the compliant shape). `src-tauri/`'s **5** off-`main` citations are exactly what the
  `src-tauri/` sweep removes. Code comments show precisely the distribution a rule that never applied to
  them would produce, which is why ADR 0125 §1 closes the wording instead of leaving it to be inferred.
  **And the instrument above is under-counting, by construction: `[0-9a-f]{7}` with `\b` on both ends
  matches EXACTLY seven hex characters, so it is blind to every 8-hex citation — and 8 is what `git
  rev-parse --short` emits in this repo (`git rev-parse --short HEAD` → 8 chars), so 8-hex is the form
  `git log --oneline` hands a writer, meaning the docs are being fed the form this regex cannot see.**
  Measured on the same tracked set both ways (`docs/decisions` + `docs/features`, this worktree, kept =
  resolves AND is not an ancestor of `HEAD`, identical normalisation on both sides):
  `\b[0-9a-f]{7}\b` → **113** resolve / **71** kept; `\b[0-9a-f]{7,8}\b` → **144** resolve / **91** kept.
  So **31 citations that resolve, and 20 of the kept-orphan class, are invisible to the command as
  written** — which is also why the four 8-hex #155 hashes removed from the #155 docs on 2026-11-15 move
  neither figure above: they are invisible to `{7}` by definition. Under `{7,8}` the same removal takes the
  distinct-token count from **174** (at `HEAD`) to **170** (this worktree) and the resolving count from
  **148** to **144**, while the kept-orphan count stays **91** — correct, since those four are still
  ancestors of `HEAD` and only become orphans at the squash. Use `{7,8}` when you re-measure; the numbers in
  the paragraph above are the `{7}` figures at their stated commit and are left as recorded.
  **The `{7,8}` figures for first-party code, re-measured on 2026-12-01 on the branch that wrote ADR 0125:**
  `src/` + `src-tauri/` hold **28** orphan hash citations — tokens that resolve to a commit and are not an
  ancestor of `main` — and **0 of the 28 are reachable from `main`**. That is **23 citations on 21 lines
  across 12 files in `src/`** (21 lines for 23 citations: two lines each carry two hashes) **plus the 5
  off-`main` citations in `src-tauri/`**; 17 distinct hashes between them. `src-tauri/` holds **2 further
  hash citations that ARE reachable** and are not part of that sweep — a grep finds 7 there, not 5, and the
  extra 2 are the compliant shape rather than missed sites. Re-run it as:
  `grep -rEno '\b[0-9a-f]{7,8}\b' src/ src-tauri/ | while IFS=: read -r f l h; do git rev-parse --verify -q
  "${h}^{commit}" >/dev/null 2>&1 || continue; git merge-base --is-ancestor "$h" main 2>/dev/null || echo
  "$f:$l $h"; done` — 28 lines as measured on 2026-12-01, and re-count before you quote the number, because
  a working-tree
  count written into a durable document is a claim about a moment.
  **And the server-side instrument has a trap that makes a confident wrong answer: `git fetch origin <sha>`
  is VACUOUS as a reachability test.** For an object the clone already holds, git never contacts the server
  — `GIT_TRACE=1` shows only a local `rev-list` and a `FETCH_HEAD` write, **no ssh and no upload-pack** — so
  every fetch-by-sha "success" proves *locality*, not server availability, and a loop written that way
  reports the unreachable as reachable. The sound instrument is
  `gh api repos/archimedes-codes/archimedes/commits/<full-sha>` (expand the prefix with `git rev-parse`
  first — the endpoint wants the full sha), **branched on exit status** per the next bullet, because a 422
  there means the object is gone from GitHub and unrecoverable anywhere. `git for-each-ref --contains <h>`
  is a third and different question — "does any ref *here* hold it" — and it **over-counts dead**, because
  GitHub can serve commits reachable from nothing it advertises. ADR 0125 §5 carries all three.
  **And `docs/` is now in scope, per-directory, since ADR 0125's amendment of 2026-12-02:** that bullet's
  claim that *"None of the `docs/` sites has had a load-bearingness read"* has been retired, and the
  per-directory treatment (re-anchor / quote-then-strip / explicitly-marked-historical / exempt) with its
  full 325-site classification is in ADR 0125's `## Amendment (2026-12-02)` and in
  `docs/research/off-main-hash-citations-in-docs-the-classification.md`.
- **`gh api` writes its error body to STDOUT, not stderr.** So `2>/dev/null` does not suppress a
  404/422, and a `-n "$(...)"` truthiness test is **true for every failure** — a loop built that
  way reported "all 11 commits present on GitHub" for 11 commits that were all absent. Branch on
  exit status (`gh api … >/dev/null 2>&1 && …`), never on captured output. Hit live while
  measuring the bullet above; the wrong answer was confident and well-formed.
- **`git remote prune origin` deletes the remote-tracking ref that is the SOLE LOCAL HOLDER of commits
  tracked files cite.** A cited rev can be held by exactly one `refs/remotes/origin/*` and by nothing on
  `main`; prune deletes that ref the moment GitHub stops advertising the branch, and the citation is
  orphaned in every clone that shares the remote's config. Measured at `11109433` on 2026-12-03 —
  `git remote prune origin --dry-run` (the **dry-run** form; the destructive form must never be run to
  answer this question) lists **9** doomed refs, and **7** revs cited by tracked files are orphanable by
  it: `25eeaa12`, `f23487a1`, `bfc34f98`, `10829a68`, `6a173d70`, `f1b0cbdd` — each held by **exactly
  one** ref, `origin/feature/ready-mark-siblings` — and `338cb051`, held only by
  `origin/bugfix/orphan-hash-citations-in-docs-sweep`, the ref card #67 missed when it counted six.
  **All 7 verified server-OK** at `11109433` with
  `gh api repos/archimedes-codes/archimedes/commits/<sha>`, branched on exit status per the bullet
  above. Note the two claims the immediately preceding bullet makes about this same instrument,
  because both need qualifying in exactly this situation: a 422 there means "gone from GitHub and
  unrecoverable anywhere" — **over-strong as
  written**, since the server can still serve an object that no advertised ref reaches — and
  `git for-each-ref --contains <h>` **over-counts dead** for the *same* reason, the `refs/pull/N/head`
  retention this file names above; that retention mechanism is precisely what makes a prune survivable
  rather than terminal. **The honest recovery claim: recoverable, but only by fetching into a throwaway
  `git init` repo that holds nothing.** Never `git fetch origin <sha>` in a clone that already holds the
  object — that is VACUOUS (ADR 0125 §5), it never contacts the server, and it reports the unreachable
  as reachable. **And state the timing honestly: prune does not break `git rev-parse` in this clone
  immediately** — the objects stay in a pack until `gc` collects them — so a probe run minutes later
  says nothing and the hazard looks theoretical. The deterministic failure is the **fresh
  `git clone --single-branch --branch main`**, which never had the ref and never fetched the pack.
  **Do not write that these refs have no reflog** — all 9 do (1-3 entries each at `11109433`; `bfc34f98`
  is itself a reflog entry of `origin/feature/ready-mark-siblings`). The handle goes for a different
  reason: **prune deletes the reflog along with the ref**, so the reflog is a witness, not a rescue.
  Card #67's option 1 — re-anchor the 7 revs — was **rejected** by the owner, who chose options 2 and 3
  only, so **these 7 are deliberately still un-re-anchored**; the bullet is the record, not an oversight.
- **`gh api … /issues/comments` without an issue number returns the REPO-WIDE latest comment, and a
  PATCH against it destroys an unrelated human comment.** Hit live: to fix a typo in a comment just
  posted on #155, the id was fetched with `--jq '.[-1]'` on the repo-wide list rather than from
  `issues/<n>/comments`, which returned a 2026-10-17 comment on #35 — and the `PATCH` overwrote it.
  **GitHub stores only the current body**, so the original is unrecoverable: the API, the issue
  timeline, and search all return the post-overwrite text. Two things saved the content: the comment
  said it was a *mirror* of a doc, and that doc survives in a **reachable** squash commit
  (`git show f8450d42:docs/roadmap/…`). Note the mirror was ~9 KB of a ~23 KB doc, so it was
  **condensed** — the restore is the full source plus a provenance note, not a verbatim recovery, and
  saying so is part of the fix. The discipline: resolve a comment id from
  `issues/<n>/comments` (issue-scoped), or echo the id you are about to PATCH and confirm its
  `html_url` points at the issue you meant. Never derive an id from "latest" or from a repo-wide list.
- **A grounding report's silence is not a measurement of absence.** On this same run, the report for
  the Windows-console area never mentioned the reporter's §3 headline (`CREATE_NO_WINDOW` +
  `start "" cmd /c` → 3/3 visible), so the implementer concluded the harness had *never run* that
  combination, the reviewer praised the resulting caveat as exemplary, and it shipped into a research
  doc and an ADR as "unmeasured, not refuted". It was measured, and the flag **lost** — which is the
  opposite finding and changes what the fix has to be (root suppression goes from candidate to
  required; job-object reaping is confirmed to fix *lingering* only). When a doc claims some case was
  "never measured", **read the primary source it is summarizing** — the issue body or comment, here
  `gh issue view <n> --json comments` — before writing that claim. A sub-claim resting on an
  upstream report's coverage is resting on someone else's completeness.

These are properties of the repo, not of any branch:

- **`npx vitest run src/components` does NOT run `src/lib/toolDetailsRegistry.test.ts`, and the
  file's own tests are the repo's main guard on the tool-details wire contract.** Measured at
  `cb28abd0`: that glob matches 78 files and the registry is not among them. CI is safe — its
  `pnpm test` is `vitest run` with no path filter, so it does cover the file — so this is a
  LOCAL-GATE trap, not a coverage hole: a run that validates "the components" and reports green
  has not touched the registry, and a producer/reader key change it would catch goes untested.
  Run the file explicitly alongside the components glob.
- **Moving a file between the two packages breaks three things that no path grep finds.** The crate
  extraction (T5–T8, **13 sub-commits**: S1–S5b, S7.1–S7.2, S8.1–S8.5) hit each of these repeatedly:
  1. **The orphan rule (E0117) is invisible to every audit that works on paths.**
     `impl From<&BudgetFacts> for Vec<ProviderBudgetDto>` compiled for its whole life while
     `BudgetFacts` was desktop-local; moving that type into `fulcrum-core` made BOTH the trait
     (`From`) and the `Vec<…>` target foreign, so the impl became illegal and had to be rewritten as
     a function (`commands/settings.rs::budget_rows`). Coherence depends on **where a type lives**,
     so no `crate::X::` census, boundary pin, or `Cargo.toml` diff predicts it — only rustc does.
     Before a move: `grep -n '^impl .* for ' <file>` and flag any impl whose Self type AND target
     type are both foreign.
     The two traps that proved it: `CARGO_MANIFEST_DIR.parent()` and the
   `settings.json` pin.

2. **Integration tests that read SOURCE TEXT by PATH break, and they are not symbol references.**
     `tests/provider_gcloud_adc.rs` and `tests/provider_oidc.rs` lint `gcloud.rs` / `oidc.rs` by
     `read_to_string`, so a move reddens them with no compile error anywhere. **A plan's "zero edits
     under `src-tauri/tests/`" claim is wrong the moment a moved file is text-linted** — enumerate
     with `grep -rn CARGO_MANIFEST_DIR src-tauri/tests | grep -E 'join|read_to_string'` and open
     every hit. Cross-package source reads are legal (an integration target reads files, not
     symbols — no cycle), so at the time the fix was a path into the vendored engine
     package; that package is a crates.io dependency now, so **the fix is no longer a path** — read
     the file out of the published crate's sources at the pinned version, or move the lint to the
     desktop's own tree. **Then check any vacuity floor in that lint: scanning one directory after
     the split would pass GREEN having opened 3 of 9 files.**
  3. **`Path::is_file()` does not append `EXE_SUFFIX`; `CreateProcessW` does.** A fixture resolver
     returning a suffix-less `fake_worker` SPAWNS fine on Windows and fails an existence witness —
     so the bug is invisible until a test *observes* the file instead of exec'ing it. Both
     `worker/client.rs` and `worker/manager/tests/mod.rs` carried it and only CI's Windows leg saw
     it; `test_support::fixture_bin()` now owns the name (suffix as a **parameter**, so the rule is
     assertable on Linux, where `EXE_SUFFIX` is `""` and reading the constant would pass vacuously).
     Keep `target_debug_dir()` **directory-only**: appending the suffix there
     would break every caller that joins a directory and then supplies its own file name. The `mcp`
     spawners are unaffected by the missing suffix precisely because they hand the path to a
     `Command` and never OBSERVE the file (`grep -c is_file` over their `fake_mcp_stdio` sites: 0) —
     `CreateProcess` fills the suffix in. **Note the residual gap the helper itself records: those
     `mcp` spawners have no vacuity guard of their own, so only
     `childproc::target_debug_dir_is_where_cargo_actually_builds` stands between a wrong root and a
     silently-green suite.**
- **A pin that passes on the broken thing is worse than no pin, and five shapes hide it.** Measured
  live during the extraction: (a) a fixture path asserting `starts_with(pkg_root.parent())` **and**
  `!starts_with(pkg_root.join("target"))` — **both true of the wrong path**, so it printed "verified"
  while ~45 spawners would hit `ENOENT`; assert **equality** against the known-good root instead.
  (b) A file-wide `contains` on a parameter's signature text, satisfied by a *different* function
  with an identically-typed parameter — scope the scan to the function's own body. (c) **A seam can
  be fully wired and return nothing:** deleting a shell helper proves it is *instantiated*
  (`E0425`), but making its `providers()` return `Vec::new()` compiles clean and silently changes
  behaviour. Only a mutation that **still compiles** and changes what something **returns** tests
  behaviour — so to falsify a source-text lint, hoist a value into a local rather than deleting it
  (a non-compiling mutation never reaches the lint: two attempts died as `E0433`/`E0425` first).
  Aim at least one break at each NEW assert, not only the thing you already know about.
  **(d) A window delimited by a NEIGHBOUR is set by geography, so its extent AND its verdict are both
  owned by something the subject does not control** — added 2026-12-07 from the Stage-command card
  worked instance below, which is (d) measured end to end. The rule it adds to (b): when you scope a
  source-text scan to a function's own body, **check that the delimiter is the subject's own and not
  the next item's** — `"\n}\n"` (the subject's closing brace) is; `"\n#[tauri::command]"` (the next
  command's attribute) is not, and a doc comment sitting between the two makes the over-run *look*
  like part of the body. `.expect` the delimiter rather than `unwrap_or`, then assert the slice's
  FIRST LINE and a vacuity floor, so a mis-cut or empty slice cannot pass as a verdict.

  **The fourth shape, measured on the Stage-command card, 2026-12-07.**
  `commands/tasks/tests/stages.rs::the_relocation_does_not_call_move_task` claimed to prove that
  `delete_stage`'s relocation never reaches the move verb. Both of its source-text arms were unfailable,
  and the mutation it existed to catch shipped through the **whole lib suite green** (1382 passed / 0
  failed). The two needles, measured — the second spelling because `grep -c` exits 1 on zero matches, so
  a bare run reads as a failed command rather than as the finding:

      grep -c 'db\.move_task(' src-tauri/src/commands/tasks.rs          → 0   (grep exits 1)
      grep -n 'compact_linked_session' src-tauri/src/commands/tasks.rs  → 3, all ABOVE delete_stage

  So neither needle could sit in ANY window anyone scanned, honest or not, and the window's own extent
  came from the next `#[tauri::command]` in the file. That is what the fix is: the test was renamed
  `the_relocation_cannot_return_a_boost_outcome`, both source-text arms deleted, the surviving TYPE
  claim re-delimited on `"\n}\n"` — the idiom `tests/workflows.rs::the_run_commands_signatures_match_the_db_verbs_they_delegate_to` and this file's
  `set_stage_position_command_signature_matches_the_db_verb_it_delegates_to` already use, for the same
  reason (the next command's doc comment sits between the two and is prose about a neighbour) —
  `.expect`ed so a missing brace panics, with two POSITIVE arms so the slice cannot be empty or
  another verb's. Re-derived independently here with the slice arithmetic alone (no build, no suite),
  because a docs task should not spend 150 G of `target/` to check a string scan:

      own-brace delimiter      → 19-line slice, subject-start arm true, 19 > 5 lines, type arm true
      neighbour-brace end      → same three arms TRUE on a 19-line slice too
      delimiter matching nothing → Err, which the shipped `.expect` turns into a PANIC
      one-line slice           → subject-start arm true, vacuity floor FALSE (1 line)

  Read the middle row honestly: **on this subject the neighbour re-anchor reddens nothing at all,
  because `delete_stage` really is 19 lines and its own brace really is the first `"\n}\n"` in it** —
  the card's "re-anchoring reddens a positive arm" was measured by planting the fault, and the
  independent re-derivation is that a neighbour delimiter is undetectable on a subject whose body
  happens to be shorter than the gap to its neighbour. That is the defect sharpened, not softened: the
  positive arm only fires when the over-run is long enough to push a line-count or first-line claim off,
  so the delimiter is the only thing standing between a correct verdict and a lucky one. The card
  recorded one limit of its own, and it stands: the `lines().count() > 5` floor is **not independently
  falsifiable on this subject** — no real slice of `delete_stage` comes out that short, so the floor
  protects against a future mis-cut and proves nothing about today's.

  **The false RED and the false GREEN are one mistake in opposite directions, and both were measured
  on this card's planning.** A red from an unrelated test for an unrelated reason proves nothing, and
  two planted mutation shapes reddened one test while neither was about compaction — an ordering
  `NotFound`, and a clobbered destination. Name the strings so the next reader can recognise the false
  positive instead of celebrating it. The ordering one is
  `TasksError::NotFound(format!("no stage {wanted} in this space"))` in
  `agent/board_error_map.rs`'s `impl From<BoardError> for TasksError`, the `BoardError::MissingStage`
  arm — **and its spelling is conditional**, which is the trap inside the trap: with no other stage
  rows to offer you get the bare sentence, with some you get
  `no stage {wanted} in this space (valid stages: {available})`. Measured here: `grep -rn 'stage doing'
  src-tauri/ --include=*.rs` → **0 hits**, because the sentence is COMPOSED at runtime from a slug the
  caller passed, so a grep for the observed error text finds no site and looks like "no such error
  exists". Re-anchor it on the `format!` above, never on its output. The clobbered-destination shape
  printed as an assertion diff — `left: "backlog", right: "archive"` — a destination the mutation had
  overwritten, not a compaction that fired.

  **The mirror hazard, and it is the one that costs a whole green suite:** a mutation planted against a
  destination that never yields ids proves nothing, because a guard green under a mutation that walked
  nothing was never tested. `Db::delete_stage` returns a non-empty `relocated` list **only** for an
  Archive destination — an `if is_archive_slug(destination)` gate around the id `SELECT` in
  `storage/db/stages.rs` — so the plan's own recipe for planting a per-card `move_task` loop against
  any other column walked **zero** ids and stayed green for the wrong reason. Measured on this branch:
  `PROREACH| relocated.len() = 0 dest = done`, test green; with `dest = archive`,
  `relocated.len() = 2` and the loop body ran. The test that caught the real mutation,
  `a_relocation_into_a_compact_column_owes_no_compaction`, therefore uses the ARCHIVE as its
  destination and says so in its own doc comment rather than leaving it to taste. And the suite-wide
  false GREEN was an empty task id: `Db::move_task` (`storage/db/tasks.rs`) counts
  `SELECT COUNT(*) FROM tasks WHERE id = ?1`, and when the count is 0 answers
  `BoardError::MissingTask(task_id)` before touching `on_enter`, so no compaction was ever reached and
  the **1382-test** suite stayed green. **The reach has to be printed by the mutation itself**, or "the
  suite is green" is indistinguishable from "the mutation never ran" — the same distinction `AGENTS.md`
  draws for `TMPDIR` ("a command that checks less than you think still exits 0") and this file draws
  for a `docs/roadmap/` deletion ("a green suite proves nothing about … a deletion").

  **The wrong-layer observable, which generalises past pins: the observability of an effect is a
  property of the FIXTURE, not of the assertion.** The compaction frame was believed reachable from a
  command-layer test and it is not, for a reason no plan anticipated: `WorkerManager::attach`
  registers a handle but does NOT create the manager's `live` entry — only
  `SessionManager::establish_worker_session` does — and that path's `start` reply is ~4.9 KB because
  the one production `StartEnv` construction stamps `host_tool_specs()` on every envelope (ADR 0102),
  so a frame sent behind it is not acted on by the engine fixture; `detach` races the teardown that
  clears `live`; and the marker (`fake worker: compact requested`, drained to `supervisor.log` under
  the `worker-stderr:` prefix) appeared on ONE run in many. **A control that depends on a race is not a
  control.** So the shipped test RECORDS the frame as an unpinned gap at this layer and narrows its
  claim to the DB-side fingerprint that is observable and mutation-proven — a per-card `move_task`
  re-runs the whole storage verb per card, so it STAMPS each card's `updated_at`
  (`storage/db/tasks.rs::move_task`'s single `UPDATE tasks SET stage_slug, updated_at` is the ONE
  thing that verb writes, and `task_sessions`'s ONE statement is
  `storage/db/board.rs::link_session`'s `INSERT OR IGNORE` (its `session_id` `ON DELETE CASCADE` can
  drop a row when a Session is deleted — a path `commands/tasks.rs` never takes)), while the
  relocation's bulk `UPDATE` deliberately does not.

  **The rule that generalises, and it is the two halves together:** before trusting a source-text pin,
  mutate the thing it names and require the pin itself to redden **for its stated reason** — a false
  red is a mutation that broke something else — AND show the mutation REACHED the code it claims to
  break, printing that reach rather than inferring it from a green — a false green is a mutation that
  walked nothing. Then prefer a behavioural observation whenever the effect is reachable, and when it
  is not, write the gap into the test's own doc comment instead of shipping a guard that reads like one.

  **One more instance of the same defect, found while writing this entry: a rename's damage is not
  confined to the sites a grep of the OLD name finds.** `commands/tasks/tests/mod.rs`'s module doc
  still describes the `stages` subject as holding the guard the card names — the old test's name,
  quoted in prose rather than as a symbol, which is precisely why no sweep caught it. Measured, two
  greps of the same tree: `grep -rl the_relocation_does_not_call_move_task docs
  src-tauri` names `docs/decisions/0114-…`, `docs/features/godfile-decomposition-closeout.md` and
  `docs/agents/file-size.md` — and **not** `tests/mod.rs`; `grep -n 'relocation never calls'
  src-tauri/src/commands/tasks/tests/mod.rs` finds it. The stale site renders the old guard's CLAIM in
  prose rather than its symbol, so a symbol sweep cannot see it, and nothing fails either way — a
  comment has no compiler. **So a rename needs a prose sweep keyed on the CLAIM as well as on the
  symbol.** That site is left unfixed on purpose: `docs/agents/repo-gotchas.md`, `docs/decisions/0114-…`,
  `docs/features/godfile-decomposition-closeout.md`, `docs/agents/file-size.md` and
  `commands/tasks/tests/mod.rs` are all deliberate follow-ups for the doc-hygiene pass, and touching
  them here would mix a prose sweep into a measurement record.

  **(e) A slice helper that turns a deleted needle into an EMPTY STRING rather than a panic.** Added
  2026-12-11 from the tray-presence run, measured at `69d922ea`. `item_body` in
  `src-tauri/src/commands/tray.rs` slices a pin out of its own file with
  `.split(header).nth(1).unwrap_or("")` — a missing header yields an empty String, not a panic — so
  deleting the pinned function leaves every `contains` below comparing against nothing. Four
  `is_empty()` guards stand against NINE `item_body` call sites (`grep -c 'is_empty()'
  src-tauri/src/commands/tray.rs` → 4 at `69d922ea` — two of the four sites spell `!body.is_empty()`,
  the other two are `!install.is_empty()` and `!restore.is_empty()`; ELEVEN
  `grep -n 'item_body'` hits, of which nine are the call sites and the other two are
  the definition itself and one prose mention of the name inside a comment), so the
  unguarded majority is five. **But the emptiness guard itself is only inert
  under TWO conditions at once, and naming only one would teach a rule that reddens a WORKING
  guard.** (1) the text being sliced is a **raw** `include_str!` — not `strip_comments(source)` — AND
  (2) the guard's own message contains the needle, so on deletion the slice runs past the gone
  function INTO the assert's prose, `nth(1)` returns non-empty text and the guard PASSES; the test
  then survives only because unrelated token assertions happen to be absent from that prose. The pin
  at `:1317` has both conditions — its message names `fn probe_status_notifier_host()` and `:1314`
  slices raw `include_str!("tray.rs")` — and is inert; the pin at `:1636` has condition 2 ALONE and is
  **sound**: `:1633` runs `let code = strip_comments(source);` before `item_body(&code, …)`, and
  `strip_comments` (`:1184`) drops only lines whose `trim_start().starts_with("//")`, so the stripped
  text cannot contain the needle even though the assert's continuation lines — indented, so not
  comment lines — survive the strip. **Never remove a needle from a STRIPPED guard's message: that is
  the one move that destroys a working guard.** Rule: delete a pinned function and its pin in the
  same commit. Second measured lesson from the same file: a needle over a long formatted expression
  reddens on `cargo fmt` — no `rustfmt.toml` anywhere in the repo, so defaults with `max_width = 100`,
  which `tray.rs`'s longest line (exactly 100 chars) sits at by construction. Today every needle is
  intra-line so the risk is nil; structurally, the exposed needles are the three multi-line-shaped
  ones — the `.state::<std::sync::Arc<crate::agent::SessionManager>>()` needle and the two
  `cfg!(target_os = "linux")` needles. **Match tokens formatting cannot move** (`.close_to_tray`,
  `load_settings(`) **or a `.find()`-order relationship** — the `decline_at < build_at` assertion in
  the same test is already reflow-proof — never a literal substring of a long expression. The general
  mutation rule above still governs: mutate the thing the pin names and require the pin to redden
  **for its stated reason**.
- **`CARGO_TARGET_DIR` pointed at another checkout's `target/` breaks the `fake_worker` fixture and
  the red reads like a regression in your code.** `AGENTS.md` says a second cold Rust build in a
  sibling worktree is not affordable here (`target/` is ~150 G), and that pressure is exactly what
  makes a run export `CARGO_TARGET_DIR=<primary>/target` before testing in a worktree. Result
  measured on this branch: **46 `src-tauri` tests red** with
  `spawn the session's Worker: worker error: io: spawn the worker: No such file or directory
  (os error 2)`, and nothing in the message names the target directory or the env var.
  **The mechanism is a COMPILE-time path, so a redirected build cannot populate it.** Three
  resolvers spell it out: `agent/session/tests/mod.rs:296-301`,
  `commands/tasks/tests/archive.rs:73-78`, `commands/tasks/tests/seed.rs:66-71` — each is
  `PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent()…join("target/debug/fake_worker")`.
  `env!` bakes the COMPILING checkout's own manifest dir into the binary, `.parent()` is that
  checkout's repo root, so the fixture path always names *that tree's* `target/debug/` while the
  redirected build writes the binary into the OTHER tree's. **41 tests actually reach a spawn**
  (35 in `session/tests/mod.rs`, 6 in `tasks/tests/archive.rs`; a grep counts 83+11+4 tests in
  those files, most of which never build a `WorkerManager`, so quote 41, not the file totals). The
  seven INTEGRATION tests (`tests/{worker_stderr,harness_dispatch_native,
  harness_loop_subagents_db,harness_subagent_dispatch,harness_subagent_worker,ipc,session_native}.rs`)
  are immune, and the reason is the fix: `env!("CARGO_BIN_EXE_fake_worker")` asks CARGO for the
  path instead of reconstructing it — which is exactly what the crate extraction's "S3 Step A-bis"
  note at `tests/harness_loop_subagents_db.rs:32-36` records for the same class of ENOENT (there,
  a single `.parent()` from `crates/` yielded `crates/target/debug/fake_worker`). The lib-side
  resolvers are the ones left unconverted.
  **The discriminator: it is `ENOENT` from a SPAWN, not an assertion failure.** `cargo test --lib
  <one of those tests>` reproduces it while `cargo build --all-targets` in the redirected dir
  SUCCEEDS — a green build plus dozens of spawn-ENOENT failures at once is the harness, not the
  code. Do not start by reading the diff.
  **The fix, and what was actually measured.** Run without `CARGO_TARGET_DIR` so the worktree
  builds its own, or symlink the worktree's `target` at the primary's —
  `ln -s <primary>/target <worktree>/target` — which is what made the suite pass on this branch
  (this worktree's `target` IS that symlink; the `env!`-derived path resolves through it and the
  fixture is found). A plain linked worktree running plain `cargo test` is unaffected: cargo
  creates `<worktree>/target/` and builds the fixture there. **Measured on this machine:** the
  46-red failure, and the symlink making it green. **Not measured:** a third layout — nobody
  tested, for example, a worktree with no `target/` and no symlink while `CARGO_TARGET_DIR` points
  elsewhere, so do not extend this bullet to a configuration nobody here ran.
  **And the same error string has an unrelated second cause, so the string alone does not pick the
  diagnosis.** `commands/key_focus.rs` documents it on `worker_program_from`: `tauri dev` poisons
  `current_exe()` — cargo unlinks and re-links `target/debug/fulcrum` under the running app, the
  kernel appends `" (deleted)"` to what `/proc/self/exe` reads back, and `execve` on that string
  fails `ENOENT` with the SAME message. The two are told apart by where they appear: the
  `CARGO_TARGET_DIR` shape is dozens of `cargo test` failures at once, the `key_focus` shape is a
  running app whose every Session dies after a Rust edit. `key_focus.rs` carries the runtime half;
  this bullet is the test-harness half.
- **Do not `git add -f` a file under `docs/roadmap/` to get it into a sibling worktree — `cp` it there.**
  The directory is gitignored (`.gitignore:36`, the `docs/roadmap/` entry — locate by that string,
  the number moves whenever a rule is added above it) and plan families are working memory: they belong
  on disk, not in a PR. But **an ignored, untracked file does not exist in another worktree** —
  measured: a fresh untracked `docs/roadmap/ZZ-probe-untracked.md` in the primary tree read
  ABSENT from both sibling worktrees, while a committed one read PRESENT in both. That is the
  whole reason the force-add keeps happening: `roadmap` Step 4 says "Commit the plan docs", and at
  wave width ≥2 a child dispatched into its own worktree cannot read its own plan unless the plan
  is tracked. So the instruction and the ignore rule are in genuine conflict, and the run resolves
  it by force-adding — hit live twice: a 6-wave run force-added 14 files across 6 commits and the
  PR carried 14 files of grounding reports beside a 4,500-line refactor, every one committed with
  a message that read like a deliverable ("docs: plan … wave 4"), which is what hid it.
  **The fix is `cp docs/roadmap/<feature>-taskNN-*.md <worktree>/docs/roadmap/` immediately after
  `git worktree add`** — measured: the copy reads PRESENT to the child, does not appear in
  `git status` there, and does not propagate back to the primary tree. Serial (width-1) waves need
  nothing, because the planner and the implementer already share one tree.
  Some files in the directory ARE tracked — `git ls-files docs/roadmap/` returned **2** at
  `11109433` (re-run 2026-12-03; the same 2 in the primary checkout and in this card's fresh worktree,
  because both checkouts sit at the same commit with nothing staged — **not** because they share an
  index: each linked worktree has its **own** index file, and `git rev-parse --path-format=absolute
  --git-dir` names the directory it lives in, which differs per worktree, exactly as `AGENTS.md` says
  ("share the object store, never the index"); two checkouts agreeing is two indexes built from one
  commit, and it is the `--others` forms that differ between them — see the durability bullet below; the
  count is a moving number) — so the directory is not uniformly
  disposable. **Those two are NOT residue and NOT a cleanup target: they are deliberate durable
  follow-ups that were written to outlive the plans that produced them.**
  `frontend-component-extraction-follow-ups.md` was added by `26d0282b`, whose title is literally
  *"docs: write the follow-ups file that survives the plan's deletion on ship"* and whose body names
  `compaction-recovery-hardening-follow-ups.md` as the explicit precedent; both carry `status: approved`
  at line 2 of each; neither contains a single `{7,8}`-hex token. And **14 distinct tracked files cite
  them by name at `11109433`** (re-measured 2026-12-03 with `git grep -l` on the two file names → **9**
  and **8**, combined distinct **14**): `CONTEXT.md`; ADRs `0049`, `0050`, `0074`, `0086`, `0093`; two
  `docs/features/` files; two `docs/research/` files; three `docs/reviews/`; and
  `src/lib/tauriBoundary.test.ts:47`, a **source file** whose comment points at follow-up item 10.
  Deleting either one orphans a test's comment, so the reason they stay is citation from tracked prose
  *and from source*, not neglect. **Never delete either file.** What IS disposable is everything
  untracked, and the untracked half is the genuinely unrecoverable half — git never held it, so there is
  no `git checkout`, no stash, no dangling blob. Delete a shipped plan family by explicit pathspec, print the match list before the
  `rm`, reconcile the count, and **fold anything durable into `docs/features/` or an ADR FIRST**.
  The `finish` skill's cleanup loop names `${FEATURE_NAME}`-prefixed files only, which is the right
  shape — the failure mode is deviating from it, or force-adding so there is more to lose.
- **`git check-ignore <path>` exits 1 for a path that is already TRACKED, and that
  reads exactly like "the ignore rule is gone".** Measured live: an agent verifying
  `docs/roadmap/` ran it, got exit 1, and reported "docs/roadmap/ is NOT gitignored" —
  while `git check-ignore --no-index -v` prints `.gitignore:36:docs/roadmap/` and exits
  0. The legacy tracked leftovers in that directory are in the index, so the naive form
  reports nothing for exactly those paths. **The trap is TRACKED-PATH-SPECIFIC, not general,
  and a reader who over-generalises it will distrust a form that is actually fine.** Re-measured
  at `11109433` on 2026-12-03 in the primary checkout, three calls, same directory, same rule:
  bare `git check-ignore -v docs/roadmap/compaction-recovery-hardening-follow-ups.md` (tracked) →
  **no output, exit 1**; `git check-ignore --no-index -v` on that same path → prints
  `.gitignore:36:docs/roadmap/`, **exit 0**; and the **bare** form on an *untracked* file in the
  same directory, `git check-ignore -v docs/roadmap/durable-sessions.md` → prints the rule and
  **exits 0**. So the naive form is broken for the paths sitting in the index and correct for
  everything else in there — which is precisely the split that makes the wrong answer so
  convincing, since the files an agent thinks to check are the ones it can see listed by
  `git ls-files`. The wrong conclusion is
  expensive here specifically: it makes the bullet above sound stale and the unrecoverable
  files look recoverable. Trust the `--no-index` form.
- **`docs/roadmap/`'s ignored files do not appear in
  `git ls-files --others --exclude-standard` — use `--others --ignored --exclude-standard`
  to see them.** A count built with `--exclude-standard` reports 0 untracked in a directory
  whose every untracked file is ignored by construction, which is the same false "nothing
  to lose" reading as the bullet above, reached from the other direction. Measured at the
  #139/#138 ship — **that sentence is dated history, stamped here on 2026-12-03 and deliberately not
  "corrected" to today's numbers; it was true of the tree it was measured on, and the sentence landed
  in `9d89b4dc` / `eb5f7645` on 2026-11-17**: `--exclude-standard` said 0, `--ignored` named
  `issue-91-fetch-hidden-window-follow-ups.md`, and `git log --all` on that path is empty —
  git has never held it. That last clause still holds at `11109433` (re-run 2026-12-03:
  `git log --all -- docs/roadmap/issue-91-fetch-hidden-window-follow-ups.md` is empty).
- **The `docs/features/` front-matter did not parse as strict YAML — swept on 2026-12-02 in
  `9a83bdbf`.** The historical defect (measured before the sweep, two agents on unrelated files
  hitting it independently and both confirming it failed identically *before* their edit) was a
  multi-line `verified-by:` value missing its `|`/`>` block-scalar indicator, so PyYAML raised a
  `ParserError`. **There are three mechanisms, not one, and the defect is per-key, not per-file** —
  `re-verified:` was hit as often as `verified-by:` (29 and 8 keys respectively):
  **(1)** a multi-line value with no `|`/`>` indicator, which *raises*; **(2)** a bare ` #` inside a
  plain scalar, which *silently truncates* (the next bullet); and **(3)** a `: ` inside a single-line
  plain scalar, which raises `ScannerError: mapping values are not allowed here`. The sweep fixed
  **37 keys across 30 files** (dated 2026-12-02, verified at `11109433` on 2026-12-03 from
  `git show --numstat 9a83bdbf`), split **`docs/features/` 25 keys across 22 files** and
  **`docs/research/` 12 keys across 8 files**; `docs/decisions/` was already clean and was untouched.
  Re-verified at `11109433` with PyYAML `safe_load`: **0 broken keys** by the sweep's detector and, by
  an independent pass, 73 front-matter files across the two directories, 0 parse failures and 0
  truncated keys. It was harmless *while it lasted* because nothing parses those fields
  programmatically — **re-verified at `11109433` that this is still true: the one test that reads
  `docs/features/` is `src/lib/subagentSheetLayout.test.ts`, and it reads the body, not the
  front-matter** — which is exactly why a green suite never proved anything about this class of fix.
- **One file in `docs/roadmap/` has no durable copy in git** (re-measured at `11109433` on
  2026-12-03, not assumed): `issue-91-fetch-hidden-window-follow-ups.md` records the human sign-off
  that closes #91 (its durable content is in the tracked
  `docs/features/window-state-render-webviews.md`, so that one is a
  reconstruction, not a loss). Check for a durable home before deleting anything
  in there; "it's gitignored" is not "it's disposable".
  **This bullet used to name a second file, and that name never existed** — a singular
  `docs/roadmap/` spec-name for the family below has been printed here since `c26191f9` (2026-10-28,
  *"docs/roadmap is gitignored but not disposable"*), and
  `git log --all -- <that path>` is empty, re-run 2026-12-03. What existed was
  a **15-file** `permissions-section-*` family (`git ls-tree -r --name-only a7c2850f^ -- docs/roadmap/ |
  grep -c permissions-section` → 15), it **was tracked**, and it was deleted wholesale in `a7c2850f`
  (2026-10-29, *"docs: correct the last two falsified glossary entries; drop the in-flight plan set"*).
  **And the family was never on `main` at all** — all 12 commits that ever touched
  `docs/roadmap/permissions-section*` (`git log --all --oneline -- 'docs/roadmap/permissions-section*'`)
  fail `git merge-base --is-ancestor <sha> main`, so the tracked copy existed only inside a PR branch.
  Its durable successors are in the repo today: `docs/features/permissions-model.md` and ADR `0083`.
  **The phantom name is deliberately not republished here**: a name that never existed is exactly the
  thing a later reader goes looking for, and finding nothing they conclude the bullet was fixed rather
  than that it was wrong.
  ⚠️ **If you re-state a recovery claim for that family, qualify it by the ref precondition:**
  `a7c2850f` is **not an ancestor of `main`** (`git merge-base --is-ancestor a7c2850f HEAD` → exit 1;
  `git for-each-ref --contains a7c2850f` yields only `refs/remotes/ghpull/119` and `refs/remotes/pr/119`),
  so "recoverable from `a7c2850f^`" is true **only in a clone that fetched the PR refs** — the exact
  asymmetry this file states for `refs/pull/N/head` in the orphan-hash bullet above ("but only if you
  have fetched those refs … unresolvable in a normal clone, which is what a reader has"). A reader in a
  fresh clone cannot recover it.
  **And the directory is FAR from empty of untracked files — the figures depend entirely on which tree
  you stand in, so name the tree and the command every time you quote one.** Measured 2026-12-03 at
  `11109433`: in the **primary checkout** `ls docs/roadmap/ | wc -l` → **24**,
  `git ls-files docs/roadmap/ | wc -l` → **2**, `git ls-files --others --ignored --exclude-standard
  docs/roadmap/ | wc -l` → **22**, `git ls-files --others --exclude-standard docs/roadmap/ | wc -l` →
  **0**; in a **fresh worktree** (this card's own, and the sibling wave's) the same four commands →
  **2 / 2 / 0 / 0**. `ls` versus `git ls-files --others --ignored` is the pair that tells the two trees
  apart. A sentence claiming "the directory holds zero untracked files" is false in the primary tree and
  true only in a fresh worktree — which is the very worktree-vs-disk defect this file documents above
  ("an ignored, untracked file does not exist in another worktree"). So "check for a durable home before
  deleting anything in there" is **more** true than this bullet ever said: in the tree where work
  actually happens, 22 of the 24 files are ignored and git has never held them.
- **A green suite proves nothing about a `docs/roadmap/` deletion** — no test
  reads that directory. The proof is the directory count and the presence of the
  files that must survive. (The one doc-scanning test is
  `src/lib/subagentSheetLayout.test.ts`, and it reads `docs/features/`.)
- **A bare ` #<digit>` inside a `docs/features/` front-matter VALUE silently truncates that
  field, and it is the SILENT half of the bullet above.** ` #` opens a YAML comment inside a
  plain scalar, so there is no `ParserError`, the file still loads, and the value is simply cut
  at the space — the field you just spent the edit writing is gone and every instrument reports
  success. Measured in a throwaway file under `/tmp` (not by editing repo front-matter): a
  105-char `verified-by` reading `Human review of PR #123 plus a full local suite run …` parses
  to the 18 chars `Human review of PR`, and the same line with the corpus's parenthesised
  `(#123)` form parses at its full 96. **The avoidance: inside front-matter use `(#123)`; put a bare
  `PR #123` in the BODY, never in a front-matter value** — which is already the corpus's habit
  (27 `(#NNN)` forms inside `docs/features/` front-matter, re-measured at `11109433` on 2026-12-03: 27
  forms across 11 files). **The fix shape is the block scalar, not the parenthesis** — what actually
  shipped in `9a83bdbf` was `key: >-` with the value's own text on the next line at two spaces, because
  that survives `#` *and* `: ` and does not require the writer to remember which characters are unsafe;
  `(#123)` avoids this one mechanism, `>-` removes the whole class. And when a
  docs edit touches front-matter, **compare the field's length before and after**; a value that
  got shorter than the text you typed is the bug.
  **During this sweep three files lost their `verified-by` value this way and the run caught it
  by exactly that comparison — HEAD-vs-worktree front-matter length after each edit.** The run
  recorded drops of 4,672 → 73 and 8,798 → 139 and a third of similar shape; those intermediate
  trees were repaired before committing, so **they are not reproducible from git history** — what
  survives is the run's detection method and the mechanism, which is reproducible and is stated
  above. Do not go looking in `git log` for those two figures.
  **Do not read every short `verified-by` as your doing: diff against HEAD.** Measured at `HEAD`
  on this tree **on 2026-12-02, before the sweep** — this sentence is HISTORY, it does not describe
  the tree today — **11 of the 34 files in `docs/features/` carried a `verified-by` that parses CLEANLY
  and was ALREADY truncated** — the worst were `image-attachments.md`, `model-selection.md` and
  `thinking-display.md`, whose 117-, 1,899- and 92-char values all parsed to the **2 chars `PR`**,
  because their baseline text opens `verified-by: PR #4 (squash-merged to main as …)`. Those were
  pre-existing, present at `main` at the same lengths, and none of them was the sweep's doing.
  **That class is now 0**, re-verified at `11109433` on 2026-12-03 two independent ways: the sweep's
  detector reports 0 broken keys, and a separate `yaml.safe_load` pass reports 0 parse failures and 0
  truncated keys, with the three named files now parsing at their full 117 / 1,899 / 92 chars. Note the
  interaction with the bullet above, because the two are one trap with two faces: a file whose
  multi-line value is missing its `|`/`>` indicator CANNOT truncate silently — it raises the
  `ParserError` and fails loudly — so the silent class is precisely the files that parse clean,
  and the 11 above were all in that class.
  The re-runnable check (prints both lengths, so a drop is visible without a YAML parser):
  `for f in docs/features/*.md; do awk '/^---$/{n++; next} n==1 && /^verified-by:/ {
  sub(/^verified-by:[ \t]*/,""); v=$0; p=index(v," #"); printf "%-58s raw=%-6d yaml=%d\n",
  FILENAME, length(v), (p?p-1:length(v)) }' "$f"; done | sort -t= -k2 -rn` — run it at `HEAD`
  first and keep that output, then run it in the worktree and diff the two.
  **But this awk check CANNOT certify the fix, and it must not be used as a pass/fail gate.** It
  reads only the first physical line of the value, so after a key is converted to the `>-` block
  scalar that shipped in `9a83bdbf` the fixed files print `raw=2 yaml=2` — the value's first line is
  now empty — which is the **success** signature and is indistinguishable from the already-healthy
  files that always printed `raw=2 yaml=2`. Measured at `11109433` on the three files the paragraph
  above names: `image-attachments.md`, `model-selection.md` and `thinking-display.md` all print
  `raw=2 yaml=2` under this awk, while `safe_load` returns their full 117 / 1,899 / 92-char values.
  The instrument also errs in both directions: it flags files whose value *grew* rather than
  truncated, and it understates every multi-line value by construction. It remains right as exactly
  one thing — a HEAD-vs-worktree **regression diff**, where an unchanged output means nothing moved —
  and nothing else. **Pass/fail on this class needs a parser** (`yaml.safe_load`, then compare the
  parsed string against the text you intended), never a line-counting awk.

- **`cargo test --lib <filter>` with a filter that matches NOTHING prints `running 0 tests` and exits
  0 — libtest reports a zero-test run as `ok`, not as a no-op.** Measured at `69d922ea` on 2026-12-11
  with the `--lib` test binary built from that exact tree (`./target/debug/deps/fulcrum_lib-999b383d802fd51d`,
  the same instrument as `cargo test --lib`):

      running 0 tests
      test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 1445 filtered out; finished in 0.00s

  with exit status **0**. `1445` is the suite's total at that commit, printed by the run itself and
  re-derivable as `cargo test --lib -- --list | grep -c ": test$"`. The working discriminator is the
  opposite shape: a filter that matches something prints `running 1 test` and `1 passed; … 1444
  filtered out`. So under `set -e` a typo'd filter is invisible — the command "succeeds", and a
  dispatched child reading only the exit code takes the run as evidence its test passed when it
  selected nothing. **The rule is BOTH: a zero exit AND a non-zero pass count** — neither alone is
  enough, and the two halves fail in opposite directions. A non-zero pass count on its own would
  accept a run that prints `5 passed; 1 failed` and exits **1**: something was selected and ran, so
  the count looks healthy while the run failed. The exit code on its own is the trap this bullet
  exists for — a filter that matches nothing exits **0** having selected nothing. Require both.
  `AGENTS.md`'s two rules underneath: "any test count is compiler-derived or it is wrong", and "a
  command that checks less than you think still exits 0".

- **The size ratchet's ordering trap: the guard itself never checks ordering, so an out-of-order
  ledger is green to the guard and red only in 18c — and 18c's predicate compares figures NUMERICALLY,
  which its missing `+0` does not change.** `check-file-size.test.sh`'s case 18c
  asserts the ledger runs largest-first with

      awk -F'\t' '!/^#/ && NF == 2 { seen++; if (seen > 1 && $1 > prev) print "entry " seen ": " $1 " > " prev; prev = $1 }' "$real_baseline"

  — `-F'\t'` is set and **`+0` is not**, yet `$1 > prev` compares **NUMERICALLY**: under POSIX a field
  that looks like a number keeps numeric value, and GNU Awk 5.4.1 carries that field as a `strnum`,
  so the missing coercion changes nothing here. The ledger's authoritative order is
  numeric-descending (`check-file-size.sh`'s `--update` writes it with `LC_ALL=C sort -t"$TABS"
  -k1,1rn -k2,2`, and the generated header says "largest first"). And the
  guard never checks ordering at all: every `sort` in `check-file-size.sh` ranks freshly-measured
  data, `grep -c '\bprev\b' scripts/check-file-size.sh` → **0** at `69d922ea`, and `read_baseline`
  treats the ledger as a set. An out-of-order hand-edit is therefore **green to the guard** and red
  only in 18c — which CI's `Shell scripts` job runs and `make check` does not. The rule for placing a
  new row: **a `N` row goes where `LC_ALL=C sort -k1,1rn` puts it — after every larger row, before
  every smaller one — and you never inflate a figure to buy a place in the ordering.** Three measured
  placements, all run at `69d922ea` (2026-12-11) against throwaway copies of the committed ledger
  with 18c's exact predicate: a `736 src-tauri/src/commands/tray.rs` row placed after the `708` row
  printed `entry 20: 736 > 708`; placed directly above the `737` row
  (`src/components/settings/EmailSection.tsx`) it printed `entry 16: 737 > 736` — a larger row
  following a smaller one, the inversion the predicate exists to catch; placed directly below that
  `737` row (between `737` and `735`) it printed nothing, which is the clean placement. The first two
  are the sort rule's two failure modes and the third is the rule itself. The rule above is the
  placement to use, and the predicate enforces it **numerically**: both readings of that sentence
  agree, because the comparison the predicate makes is the same numeric one `sort -k1,1rn` makes. Two
  further measured facts from the same pass: a
  **duplicate** row silently LOOSENS the ratchet, because `verdict_class` looks a measured path up by
  exact match and takes the FIRST row — a second, SMALLER row for the same path (say, a second
  `tray.rs` row recorded below the real 909 one) drops that file's effective floor with a green guard,
  so never add a second row for a path already in the ledger; and
  `scripts/file-size-baseline-test.txt` carries an out-of-order row TODAY that no assertion catches —
  the test ledger gets no sortedness predicate at all, so 18c's own awk run against it prints
  `entry 16: 1151 > 1109` (1151 `src-tauri/src/storage/batching/tests/mod.rs` below 1109
  `src-tauri/tests/provider_oauth_flow.rs`; that is the predicate's literal output — there is no
  "OUT OF ORDER" prefix, that phrase is this file's gloss, never instrument text) while the same awk
  against the production ledger prints nothing. Measured 2026-12-11 at `69d922ea`. The swap has a
  simple, verified cause: `batching/tests/mod.rs` has sat below `1109` since the test ledger was
  born (`94af00d1`, figure 1079), and `4cce1441` edited its figure IN PLACE to 1151 without
  re-sorting, carrying it past `1109` — `sort` is not the culprit, since
  `LC_ALL=C sort -t$'\t' -k1,1rn -k2,2` on `1152/1109/1151/1072/1051` emits `1152, 1151, 1109,
  1072, 1051`, correctly descending. The fix for the out-of-order row is a hand-move, not
  `--update`, because of what `--update` does to the rest of the tree: measured on an isolated copy
  of the tracked tree at `69d922ea` (its own `git init`, so the root argument cannot reach the real
  checkout), `bash scripts/check-file-size.sh --update` exits 0 and rewrites **both** ledgers — and
  in the production book it **drops** the `agent/provider_auth/refresh.rs` (866) and `App.tsx` (711)
  rows entirely. That is a prediction about the command, not a statement that the rows are already
  missing: both rows are PRESENT in the committed ledger at `69d922ea`, and they drop because they
  are LAG rows — those two files now measure 337 and 679 code lines, under
  the 700 production seed, so a fresh `--update` stops recording them. So add rows by hand and leave
  `--update` to a deliberate, whole-tree run.
- **REFUTATION, measured 2026-12-11 at `69d922ea`: this bullet used to say the 18c predicate compares
  figures as text, and that was WRONG — it compares them numerically, and **the absence of a `+0`
  coercion does NOT make an awk field comparison textual** — a digit-only field is a `strnum` and keeps
  its numeric value (POSIX: a field that looks like a number keeps numeric value). The old claim had
  one instrument behind it — read the awk, see `-F'\t'`, see no `+0`, conclude
  `$1 > prev` is text — and no measurement at all. It is refuted
  three ways, all run on GNU Awk 5.4.1. **(1) The three-way forced comparison** forces a digit-count
  crossing (`1086` then `909`) each way at once, so the two readings cannot hide behind the same word
  "fires":

      printf '1086\tx\n909\ty\n' | awk -F'\t' '{if(NR==1){p=$1}else{
        printf "verbatim       : %s\n",(($1>p)?"FIRES":"silent");
        printf "forced-string  : %s\n",((($1"")>(p""))?"FIRES":"silent");
        printf "forced-numeric : %s\n",((($1+0)>(p+0))?"FIRES":"silent");}}'
      # verbatim       : silent        <- the predicate as written
      # forced-string  : FIRES         <- what a text reading predicts
      # forced-numeric : silent        <- agrees with verbatim

  Verbatim lands with the NUMERIC reading and against the text one, so the predicate's behaviour is
  settled without arguing about the spec. **(2) The `strnum` instrument** names the mechanism instead
  of inferring it — `(( $1 + 0 ) == $1)` is true exactly when the field carries a numeric value, and
  it prints `strnum` for both `1086` and `909` (twice, once per line). **(3) The live discriminator in
  the committed ledger**, which is the re-runnable one: entries 8→9 of
  `scripts/file-size-baseline.txt` are `1086 src-tauri/src/agent/errors.rs` above `909
  src-tauri/src/commands/tray.rs`, a genuine digit-count crossing, so run 18c's verbatim awk over the
  real file and then the same awk with `($1"") > (prev"")` in place of `$1 > prev`:

      # verbatim -> prints NOTHING, because 1086 -> 909 descends numerically
      # forced-string -> entry 9: 909 > 1086   ("909" > "1086" is true as text)

  Silence from the real predicate is the correct numeric answer and the wrong text answer, so that one
  adjacency decides it. The predicate is not broken and was never blind — it works: a real inversion
  still fires, `printf '708\ta.rs\n736\tb.rs\n'` through the same awk prints `entry 2: 736 > 708`, and
  `bash scripts/check-file-size.test.sh` is green on the committed ledger, both consistent with the
  numeric reading. Every figure in both books is digit-only today (20 production entries, 18 test
  entries, none matching anything else), so `strnum` holds for the whole ledger and not merely for the
  pair above. **The trap is the inference, not the code:** a reader who re-derives this from the awk
  will see no `+0` and reach the same false conclusion, so the measurement has to be on the page.
  *Recommendation, not a defect —* the predicate needs no fix: `$1+0 > prev+0` is a no-op on both books
  today, measured the same day — the verbatim awk prints nothing on the production ledger and
  `entry 16: 1151 > 1109` on the test ledger, and the `+0` form prints the same two results — so its
  only value is belt-and-braces against a figure that stops being digit-only. Measured on `1,086` above
  `909`, the comma form stops satisfying `($1+0)==$1` — `"1,086"+0` is `1` — so it is no longer a
  `strnum` and the comparison degrades out of the numeric path to the POSIX strnum-versus-non-strnum
  fallback rather than staying numeric. That fallback happens to print a spurious `entry 2: 909 >
  1,086`, and the forced-numeric form prints it too, but neither result is a text comparison: the
  degradation agrees with what a string reading would say for a reason unrelated to the strnum rule.
  A ledger written by `sort -k1,1rn` never holds such a figure, so add the coercion only if you also
  add a guard that rejects non-digit-only figures — otherwise it hardens a shape the generator cannot
  produce.**

## ADR numbers collide on disk

TWO numbers are each used by two files. `0086`:
`0086-glossary-names-govern-new-code-and-are-repaired-on-touch-not-by-sweep.md` and
`0086-two-stage-async-session-titling-with-wire-isolation.md`. `0121`:
`0121-periodic-update-checks-and-github-release-notes.md` and
`0121-a-search-provider-is-host-tool-territory-and-the-search-providers-seam-is-rejected.md`.
Measured on 2026-11-02 (at `4124bde8`): `ls docs/decisions/ | grep -oE '^[0-9]{4}' | sort | uniq -d`
prints `0086`, and the directory held 81 files under 80 distinct numbers. Re-measured on 2026-12-01 (at
`6ca62433`): the same command prints `0086` **and** `0121`, and the directory holds 117 files under 115
distinct numbers — and that single date moved the figure again the same day, to 118/116 at `ac48f121`
and 119/117 at `92822352`, which is why each snapshot below carries its commit and not just its date.
Re-measured at `11109433` on 2026-12-03 (identical in this card's fresh worktree and in the primary
checkout): the same command still prints exactly `0086` and `0121`, and the directory holds **120 files
under 118 distinct numbers**. `0121` reached `main`
twice over, on two branches (`ec5f4f37`, `4fa1a9f3`), so a `git log --oneline` glance names neither as the
commit that landed it. But the instrument is what matters, because **a plan that names the next number is
wrong more often than it is right.** The gate's expected output is therefore `0086` and `0121`, and the
rule is **"no NEW duplicate"**, never "empty output" — `AGENTS.md`'s ADR-numbering rule already says this
correctly and needs no correction here.

The `codemode` spec said `0088`, then "corrected" itself to `0087`, and BOTH were already taken — so the
shipped ADR is `0089`. Do not derive the number from a plan, and do not trust `max+1` on its own: the
directory has gaps (as measured on 2026-11-02 at `4124bde8`, 0001–0089 held 80 distinct numbers, so 9
are missing; re-measured at `11109433` on 2026-12-03 the same nine gaps are still exactly
`0001-0005, 0009, 0012, 0058, 0059` and the arithmetic still holds — 127 slots from `0001` to the
directory's current maximum `0127`, minus 118 distinct numbers, is 9 — what that older sentence states
as a *range* is now stale in its framing only, because the maximum is no longer `0089`), so `max+1` avoids collisions
but a gap-filler will not. The check that matters is `uniq -d` run AFTER you pick, not before.

**Verify against the DIRECTORY, not against `git ls-files`.** At `e0f3811e` a plan checked `0101` free
against the tracked set and was right at that moment, while two UNTRACKED neighbours (`0101`, `0102`,
from a concurrent in-flight design) already held those numbers on disk. The collision lives on disk, so
a tracked-only check cannot see it; the shipped ADR became `0103`. `ls docs/decisions/` reads both sets,
`git ls-files docs/decisions/` reads one.
**At `11109433` (measured 2026-12-03) the two sets are currently identical in `docs/decisions/` —
`ls docs/decisions/ | wc -l` = 120, `git ls-files docs/decisions/ | wc -l` = 120,
`git ls-files --others --exclude-standard docs/decisions/ | wc -l` = 0, and the same command with
`--others --ignored --exclude-standard` = 0 — measured identically in this card's fresh worktree and in
the primary checkout, so the directory-vs-index hazard above is **currently unobservable** there.** Say
that rather than weakening the rule: a concurrent wave at width ≥2 is what re-introduces it, and
`e0f3811e` is what it costs.

## Moving a file between the two packages

The crate extraction hit each of these repeatedly.

1. **The orphan rule (E0117) is invisible to every audit that works on paths.** An `impl` compiled for
   its whole life while its type was desktop-local; moving that type into the crate made BOTH the trait
   and the target type foreign, so the impl became illegal and had to be rewritten as a function. Before
   a move: `grep -n '^impl .* for ' <file>` and flag any impl whose Self type AND target type are both
   foreign. Only rustc predicts this.
2. **Integration tests that read SOURCE TEXT by PATH break, and they are not symbol references.**
   `tests/provider_gcloud_adc.rs` and `tests/provider_oidc.rs` lint `gcloud.rs` / `oidc.rs` by
   `read_to_string`, so a move reddens them with no compile error anywhere. Enumerate with
   `grep -rn CARGO_MANIFEST_DIR src-tauri/tests | grep -E 'join|read_to_string'` and open every hit.
   Cross-package source reads are legal, so at the time the fix was a path into the vendored engine
   package; it is a crates.io dependency now, so the fix is a read out of the published crate's
   sources at the pinned version instead. **Then check any vacuity
   floor in that lint** — scanning one directory after a split can pass GREEN having opened 3 of 9 files.
3. **`Path::is_file()` does not append `EXE_SUFFIX`; `CreateProcessW` does.** A fixture resolver
   returning a suffix-less name SPAWNS fine on Windows and fails an existence witness, so the bug is
   invisible until a test *observes* the file instead of exec'ing it. `test_support::fixture_bin()` owns
   the name now (suffix as a **parameter**, so the rule is assertable on Linux). Keep
   `target_debug_dir()` **directory-only** — appending the suffix there breaks every caller that joins a
   directory then supplies its own file name.

## `make check` does not run the shell harnesses CI runs

**`make check` runs ZERO of the eight `.test.sh` harnesses, and CI has a whole
`Shell scripts` job whose only content is those eight.** Measured, not inferred:
`sed -n '/^check:/,/^[a-z-]*:/p' Makefile | grep -c 'test.sh'` → `0`, and no other
target names one either; `ls -1 scripts/*.test.sh | wc -l` → `8`, which is exactly
the set `ci.yml`'s `Shell scripts` job runs (`grep -oE 'run: bash scripts/[a-z0-9.-]+\.test\.sh' .github/workflows/ci.yml | wc -l` → `8`).
CI is therefore strictly stronger than the documented local merge bar, in a
direction nothing tells you about.

**This is a LOCAL-GATE trap of the same family as the `toolDetailsRegistry` one:**
a green `make check` means "the frontend and Rust suites agree with me", not "the
repo validates". The eight guards are the repo's own shell instruments — the size
ratchet, the lib.rs size guard, the temp-dir census, the crash-log check, the version
check, the command consumer census, the updater-manifest composer, the
release-notes check — and each has a fixture harness precisely because no matrix
step can build the shapes that decide whether the guard means anything.

**Both counts here are derived, and they have already decayed once — re-run the two
commands rather than carrying either figure.** This paragraph used to read `7` twice,
which was true until card #112's own commit added `check-lib-size.test.sh` and its
guard: the eighth harness is this branch's doing, and the grep named in the first
paragraph would have shown it at the moment it went stale. A count of your own
tooling that this file carries as operational instruction is a claim an agent will
act on — it runs the guards it can enumerate — so the figure and the instrument
that produces it belong in the same sentence.

**Two ways this bit, both worth knowing before you trust a local green:**

1. **A guard you ran and did not read.** `check-file-size.sh` prints `error: N
   file(s) broke the size ratchet`. Piping it through `grep -iE 'over|exceed'`
   matches nothing, so a **red exits-looking-green** while the script's own exit
   code was 1. The rule is general: **branch on the exit code, never on a grep of
   the output** — the same failure mode `gh api` writes to stdout already teaches.
2. **`check-file-size.test.sh` asserts the working tree is CLEAN w.r.t. the ledger
   it tests** ("and git status reports the tracked baseline clean after the whole
   suite"). So it REDS if you have a legitimate `--update` ledger change staged but
   not yet committed. That is not a broken harness — it is the harness refusing to
   let a test rewrite the book it tests. Commit the ledger line, then it passes.

**Run them before pushing, and scope `TMPDIR` to the single command.** These
harnesses build throwaway git repos and fixture trees; on a box whose `/tmp` is a
quota'd tmpfs they die with `error: copy-fd: write returned: Disk quota exceeded`
/ `fatal: cannot copy ... exit 128`, which is an environment failure wearing a
test-failure costume. A `TMPDIR=/real/disk` prefix fixes it — but read that as
**a placeholder for a real on-disk directory you have checked, not a runnable
command**: the literal path `/real/disk` does not exist on a normal box, so the
command as written dies with
`failed to create directory via template '/real/disk/tmp.XXXXXXXXXX'` before any
harness runs. Prefix it on the one command, never export it repo-wide, and pick
the target directory so it is **not inside a repository**: a repo-wide export
trades a green frontend for exactly two red Rust tests — and only two, not the
four `AGENTS.md` used to claim (measured at `69d922ea` on 2026-12-11), and only
when the exported directory sits inside a repository, which is what makes
`/tmp` safe: it has no `.git` ancestor, so the git-premise tests
(`git::non_git_directory_returns_none` and
`completion::completion_dir_treats_a_gitignore_as_inert_without_an_ancestor_repository`)
never resolve a parent repository, while the other two readdir-guarded tests take
`/dev/shm` first and never consult `TMPDIR` on Linux at all. The TMPDIR entry in
`AGENTS.md` now carries this same corrected statement; the evidence and the
three-row measurement matrix — which cells are ok and which two go exit 101 with
`TMPDIR` set to the checkout itself — live in
`docs/features/repo-harness-known-gaps.md`, **not** here: this file stops at the
rule. The record also holds the accepted-defect list, so read it before citing
this paragraph as the source of a cell.

## A pinned FEATURE branch name in `on.push.branches` goes stale; the default branch does not

`ci.yml`'s `on.push.branches` now reads **`[main]`**, and it used to read
`[main, feature/*]` under a comment that said *"not a named branch: the merge bar is a
per-branch promise, and a pinned branch name silently stops making it."* That comment is
the trap, because a reader who now finds a named branch directly below a paragraph
explaining the danger of naming one will conclude the file contradicts itself. It does
not, and the discrimination is the whole lesson:

- **A pinned FEATURE branch name silently stops matching once that branch finishes.**
  Squash-merge the PR, delete the branch, and the filter still reads as though it covers
  the branch pattern — it now covers nothing. This is not hypothetical: it is how the
  entry came to be a glob in the first place.
- **`main` cannot go stale.** It is the default branch, it is not deleted when work
  lands, and the repo's own ruleset already refuses to name it literally —
  `conditions.ref_name.include` is `["~DEFAULT_BRANCH"]`, not `["main"]`. A filter that
  names the default branch is stating a fact about the repository's shape, not a fact
  about one branch's lifetime.

So the rule is **"name the default branch, never a feature branch"** — not "never name a
branch". Narrowing `[main, feature/*]` to `[main]` is a *narrowing of the pattern*, which
carries none of the rot the old comment was warning about; replacing `feature/*` with a
literal `feature/xyz` would carry all of it.

**The comment that appeared to contradict this was rewritten by the same change, and now
states this discrimination in place** — it is the comment sitting directly above
`branches: [main]` in `ci.yml`'s `on:` block (it opened that block before the change; the
line numbers moved, so cite it by name, not by number). Read it before quoting the old
one, and read `docs/agents/ci-trigger-deduplication.md` for the measurements the
narrowing rests on: 96 duplicates in the last 300 `ci.yml` runs (32.0 % of runs, **95.0 %
of that window's 101 `feature/*` pushes**), 4,197 runner-minutes on the duplicate legs
= 413 min/day, and the **four shapes that do not work** — a job-level `if:` (a skipped
job reports `success`, so the required context becomes a zero-work green), a unified
concurrency key (nothing suppresses a run, `cancelled` blocks the merge), a `paths:`
filter (a filter-skipped workflow leaves required checks **Pending** and blocks merges),
and `merge_group:` (a third event class, and this repo has no merge queue).

Two consequences worth knowing before you touch the trigger again. First, **`pull_request:`
stays filterless on purpose** — it is now the only trigger that can fire for a feature
branch, and for the 30 non-`feature/*` branches out of the last 100 merged PRs. Second,
**no local gate can catch a trigger regression**: nothing in the repo reads `on:`, so the
proof is a run observed in Actions, and `docs/agents/ci-trigger-deduplication.md`'s
`## Observed outcome` section is where that record goes. That clause is about *trigger keys*
specifically, not about workflow files as a class — the files are read (see the scope in
`docs/agents/ci-trigger-deduplication.md` §*Observed outcome*), just never their `on:`.

## The engine's half of the `childproc` census is GONE, and nothing reddens

**Read this before you believe a green `cargo test` about child processes.** The
child-process census (invariants A–D) was written to police BOTH trees while this
repo vendored the engine: `archimedes-codes-harness-coding`'s own
`#[cfg(test)] mod childproc` walked its crate root plus `src-tauri/src`, and the
desktop half was `src-tauri/tests/childproc_census.rs`.

Deleting `crates/` (the engine is six crates.io dependencies now) removed the engine
half **silently**:

- Its census, its floors and its engine-root labels lived inside a `#[cfg(test)]`
  module, and **`#[cfg(test)]` does not survive into a dependency** — so no manifest
  change could have kept it, and no compiler error marks its absence.
- The roots it policed are gone with it: the `mcp_floor` that named
  `archimedes-codes-harness-mcp/`, the `worker_floor` that named
  `archimedes-codes-harness-worker/`, and the anti-blindness loop that required at
  least one root to be collected. `worker_root_label()` hard-asserted that a root
  labelled `archimedes-codes-harness-worker/` had been collected, so the assertion
  now has no subject — the failure mode is an unreachable check, not a red one.
- Coverage shrank from **seven engine crates plus the desktop to the desktop alone**.
  Nothing in this repo reports that shrink, which is why this section exists: a guard
  that quietly stops looking is the failure class this repo refuses everywhere else.

**What still runs, and what it covers.** `src-tauri/tests/childproc_census.rs`
invariant A ("one child constructor") only. It is anchored on `CARGO_MANIFEST_DIR` +
`src`, so it is unaffected by the deletion, and it reads `src-tauri/src` only —
excluding `**/tests/` and `**/tests.rs`. Measured against the corpus it actually
reads, its vacuity floors clear with room:

| floor | measured at the deletion commit |
|---|---|
| `>= 40` `.rs` files walked | **136** |
| `>= 6000` production code lines | **~65,900** |
| `>= 1` `childproc::command_std(` production site | **5** |

Two figures in that file's own comments are wrong and should not be trusted: `:252`
says "`src-tauri/src` holds 52 `.rs` files and ~7.9k production code lines", and the
walk-count figure quoted in the engine-cutover plan was 184 (the raw `find` count,
test directories included — a number no assertion reads). Only the FLOORS are
load-bearing; the file counts are not pinned by anything.

**Where the lost invariants live now.** In the engine's own CI, in the `archimedes`
repository, over the crates that own the code: invariants B (raw command-line
appends / a second owner of `creation_flags`), C (tool children start at EOF, i.e.
`tools/exec/**`) and D (the crash-log module resolves no data dir) are engine-side
concerns about engine-side files. They are NOT covered by any guard in this repo, and
a change to the pinned engine version is not checked here for them — the only
engine-side signal this repo has is `cargo test` compiling against the new version.

Two more things follow from the same deletion, and both are coverage losses rather
than facts anyone would guess:

- **`tool_specs_advertises_the_nineteen_engine_owned_tools` is gone with it.** That
  invariant was a `#[cfg(test)]` test in
  `archimedes-codes-harness-coding/src/harness/tool_specs.rs`, so it stopped running
  here the moment the crate became a dependency — no manifest change could have kept
  it, and no compiler error marked its absence. The 19-name claim is still policed,
  but from the other side: `src-tauri/src/agent/host_tools/tests/surface.rs` asserts
  the composed advertised set (`tool_specs()` ++ the desktop's host specs) by name and
  pins the engine half at **19**. Re-pin THAT file, not a test that no longer runs.
- **The engine's own `coding-tools` gate is not selectable, so the 19 is not
  configurable either.** The published crate has no `[features]` table at all; see
  `AGENTS.md` §*`coding-tools`: the gate that is NOT selectable* for the measurement
  — and for the answer, not a question: **the gate was never archimedes' to drop.** The
  pair-gate this repo wanted was written **here** and lived only in the vendored tree —
  `88f506f6` added the `coding-tools` **pair**-gate (`BUILTIN_TOOLS` **and**
  `tool_specs()`) to the vendored crate, **together with** a doc comment asserting
  Fulcrum builds with `default-features = false`, and `350035d` deleted the vendored
  tree, taking gate and comment together. `BUILTIN_TOOLS` in the published
  **0.12.12** carries no doc comment at all, and `git log -S coding-tools main` in
  archimedes is empty. A future reader looking for an OFF build to pin will not find
  one, and that is the state, not an oversight.

**`scripts/check-no-stray-processes.sh` is GONE, and the footnote above it went
with it.** It was a stale artifact even before that: `MATCH_IMAGES` named four
images, two of which (`fake_worker_core`, `fake_mcp_stdio_core`) were engine-crate
bins declared by no manifest here. It has now been deleted outright — 4,085 lines,
three CI steps, and the `FULCRUM_CI_RUN_MARKER` plumbing that existed only to feed
it. The runner is ephemeral (a leaked worker dies with the VM), there is no
self-hosted runner for one to outlive, and on Windows it was advisory already:
reports, kills nothing. A HANG is what a leaked worker actually costs, and
`timeout-minutes` on the `cargo test` steps now covers that, sized from
measurement (3.0 min on ubuntu here → 15). The precondition for bringing a census
back is a self-hosted runner, not a slow CI leg.

## The six engine crates came from `archimedes`, and the tarball says so

The agent engine is six `archimedes-codes-harness-*` crates consumed from crates.io
at an exact pin (`=0.12.12`). They are **not** in this checkout — `crates/` was
deleted, the six are not workspace members, and `-p` cannot select them. Two things
people get wrong about that, both measured:

**1. Where the code actually is.** Read engine behaviour in the extracted registry
sources at the pinned version, never in this tree:

```
~/.cargo/registry/src/*/archimedes-codes-harness-<crate>-0.12.12/
```

An old document citing `crates/archimedes-codes-harness-core/src/…` names a path that
no longer resolves here. (Citations inside `docs/decisions/` and `docs/features/` are
historical and stay as written — ADR 0091's amendments rule — so read them as
"the engine at that time", not as a pointer.)

**2. Which repository published them, proved rather than assumed.** Every one of the
six tarballs carries `.cargo_vcs_info.json`:

```json
{ "git": { "sha1": "fdbfae962a9d74a4a84f31aa98a30941d67191d4" },
  "path_in_vcs": "crates/archimedes-codes-harness-<crate>" }
```

That commit is an **`archimedes`** commit — "feat!(mail)!: strip the email surface
out of Archimedes (#297)" — and it **does not exist in this repository**:
`git cat-file -t fdbfae9…` fails here, while `git merge-base --is-ancestor` confirms
it over in `archimedes`. The published crates' own manifests agree
(`repository = "https://github.com/archimedes-codes/archimedes"`).

Why that matters rather than being trivia: it means there is **no fork to reconcile
in this tree**. The engine's behaviour, its feature set (including the absent
`coding-tools` gate), its identity strings (`ARCHIMEDES_DEBUG`,
`<data dir>/archimedes`) and its test coverage are all owned
by the sibling repo. Anything you would change about the engine is an `archimedes`
change, and a red engine-side invariant is not something a guard in this repo can
see — the only engine-side signal here is `cargo test` compiling against the pinned
version.

**Re-runnable check** (from the repo root; needs the registry extracted, which a
plain `cargo fetch` does):

```bash
for d in ~/.cargo/registry/src/*/archimedes-codes-harness-*-0.12.12; do
  printf '%s ' "$(basename "$d")"; jq -r '.git.sha1' "$d/.cargo_vcs_info.json"
done
git cat-file -t fdbfae962a9d74a4a84f31aa98a30941d67191d4   # fails HERE, on purpose
```

## A runner swap changes what a GUARD can see, and `set -e` hides the refusal

The move to Avrea runners reddened CI without the conversion's diff touching a
guard. Two independent mechanisms; the second is the one worth keeping.

**1. A runner's pre-installed `~/.cargo/config.toml` moves cargo's index cache.**
Avrea ships

```toml
[registries.cache]
index = "sparse+https://cache.avrea.com:8443/cargo/"
[source.crates-io]
replace-with = "cache"
```

so `crates-io` is *replaced* and every index record lands under a directory that
is **not** `index.crates.io-<hash>`. `check-lock-yanked.sh` globs exactly that
name, so on an Avrea runner it finds nothing. The log says so on every line —
`Downloaded X (registry \`cache\`)`, not `crates-io` — and that string is the tell
for "this runner's cargo is not talking to crates.io under the name we look
for". A guard whose witness is a *path* inherits every assumption about how that
path got there, and a runner swap is exactly the change that moves it while the
diff stays clean.

**2. `set -e` made the refusal unreachable, so the guard could not say why it failed.**
`index_cache_roots()`'s last command is `[[ -d "$d" ]] && printf …`, which returns
**1** when the glob matches nothing — a function's status is its last command's.
The caller is `roots_text="$(index_cache_roots)"`, a **top-level** assignment, and
`set -e` kills the shell on a failing top-level assignment *before* the
`[[ -z "$roots_text" ]]` refusal below it can run. So on a cold cache the program
exited **1** with an **empty stderr**: no message, and worse, exit 1 is this
script's documented code for "a yanked version IS locked" — a runner with no index
cache was reporting that it had *found* a yanked pin. The fix is `return 0` at the
end of the function.

**1b. And the witness glob had to widen, or the guard cannot run on Avrea at all.**
The `return 0` fix only makes the guard *honest* — it still refuses, because
`registry/index/index.crates.io-*/.cache` never matches a replaced registry.
Observed after that fix landed: the "Fetch the registry index" step **green**
(`cargo fetch` exits 0, populating `registry/index/<some-other-hash>/.cache`), then
"Check Cargo.lock pins no yanked version" **red** — the two steps looking at
different directories. The glob is now `registry/index/*/.cache`, still specific
enough that only a SPARSE index matches (a git index has `.git`, not `.cache`).

The assumption that buys, stated rather than hidden: a pull-through mirror of
crates.io carries the same `yanked` flags, because it proxies the same index. The
alternative — pin the glob to crates.io and accept the guard cannot run on a
replaced registry — trades a real check for a vacuous green, the failure mode this
repo refuses everywhere else.

**The self-test could not see any of this, and that is the part to learn from.**
Every pre-existing case passes `--index-dir`, which sets `index_override` and
bypasses the discovery entirely — the one broken path had **zero** coverage. The
new case (`a cold CARGO_HOME is REFUSED with exit 2 and a reason`) asserts the
**message** as well as the code, and the fix was mutation-verified: deleting the
`return 0` reproduces the CI symptom exactly (`exit 1`, `output: <empty>`).
**An exit code alone cannot distinguish "the refusal ran" from "something else
happened to exit that code".**

**Re-run, do not carry:**

```
ls -d "${CARGO_HOME:-$HOME/.cargo}"/registry/index/*/.cache
bash scripts/check-lock-yanked.sh --self-test
```

Two fixture traps cost a run each on the case that pins the replaced-registry
discovery (`a replaced registry's cache directory is DISCOVERED, not missed`), and
both read exactly like a discovery bug: the sparse layout is
`<n[:2]>/<n[2:4]>/<FULL NAME>` (`somecrate` → `so/me/somecrate` — the directories
truncate, the FILENAME does not), and the `.cargo` level is part of the path
(`index_cache_roots` resolves `${CARGO_HOME:-$HOME/.cargo}`), so planting at
`$HOME/registry/…` reports "no cache found".

**A vendor label is not evidence a label exists, in either direction.** Avrea's
published tables list Windows as a pinned `avrea-windows-2025-*-vcpu` and macOS as
`avrea-macos-26-*`/`27-*`; the `-latest` forms are described only in prose. An
**unknown label leaves a job QUEUED forever rather than failing**, so a missing
docs row neither confirms nor denies. Probed in `archimedes` instead (run
`49998156060`, PR #309, throwaway): all five Avrea labels picked up a runner and
completed, read from each job's `labels` field via `gh api …/actions/jobs/<id>`.
Two notes for the next probe: **`workflow_dispatch` cannot run a workflow that
exists only on a feature branch** (`gh workflow run` → `HTTP 404: workflow … not
found on the default branch`), so a throwaway must ride `pull_request`; and **the
2-vCPU Linux leg ran out of DISK on `cargo test`** (run `49931014763`: `error:
linking with \`cc\` failed`, then `##[error]No space left on device`) — a
runner-capacity failure, not a label one, and `archimedes` did not hit it on the
same label.

## The macOS acquisition failure is NOT Avrea's — observed on GitHub-hosted too

**Run `50018155097`** (this repo, `macos-latest`, GitHub-hosted, no third-party
pool anywhere in the file): the macOS leg came back `cancelled` with
**`runner_id=0`, `steps=0`**, queued 09:13:35Z and cancelled 09:28:36Z — **15
minutes**, the signature. Its ubuntu and Windows legs both succeeded on the same
commit, so this is not a bad commit.

WHY THAT MATTERS: the acquisition failure was first measured in `archimedes` and
could be read as a property of some pool. It is not — **this repo hit it on
GitHub's own `macos-latest`**, which is the second repo and the second independent
observation. So the defect belongs to GitHub's MacCloud arm64 capacity, and no
runner-vendor change touches it. Avrea did not cause it and does not fix it.

The consequence is unchanged and still open: this leg is a required status check, so
a cancelled leg is a **blocked merge**. Retry has been measured NOT to fix it
(`archimedes` run `49844666543`: three attempts, 15m01s / 15m01s / 14m04s).

**Do not conflate this with `docs/agents/flake-registry.md`'s macOS entry.** That
one is a real test failing on a real runner (its instruction is re-run before
investigating, and it works). This one is a job that never received a machine —
`steps=0` is the discriminator, and re-running it is a coin toss, not a fix.

**The measurement is now a tool, not a paragraph: `scripts/ci-macos-status.sh`.**

```sh
bash scripts/ci-macos-status.sh --repo archimedes-codes/fulcrum --run 50018155097
#   verdict: NEVER_ACQUIRED   runner: (none)   steps done: 0 of 0
#   → exit 1: the POOL, not the code
```

Three verdicts and three exit codes, because the question decides where an hour goes:
`ACQUIRED` (0 — a runner ran it, so the verdict is the CODE), `NEVER_ACQUIRED` (1 —
the pool, re-run it), `CANCELLED_AT_START` (1 — a runner was assigned but no step
completed; neither, so read the annotations). A still-queued job exits **2**, never
0, so "still waiting" can never be read as "the code is fine".

**TWO TRAPS IT EXISTS TO PROTECT YOU FROM, BOTH MEASURED:**

1. **`gh run view --json jobs` has no runner field.** Its projection is exactly
   `completedAt, conclusion, databaseId, name, startedAt, status, steps, url` — no
   `runnerName`. So `.runner_name` in a jq expression against it is ALWAYS undefined,
   and an `// "NONE"` fallback prints `NONE` for a job that WAS running. That
   produced three consecutive wrong "never acquired" statements in the sibling repo
   while the job was executing; the raw `/actions/runs/<id>/jobs` endpoint is the
   only one that answers.
2. **`started_at` is a DECOY.** It is set on every cancelled job — GitHub stamps it
   when a job ENTERS the queue, not when a runner takes it — measured across five
   cancellations in the two repos. A discriminator that requires `started_at` to be
   null returns UNKNOWN for every real cancellation; the pair that decides is empty
   `runner_name` AND empty `steps`. The guard's first version made exactly that
   mistake, and `scripts/ci-macos-status.test.sh` pins it as a regression.

## Avrea is not a drop-in for the 2-vCPU Linux leg

The label swap reads as a drop-in. One leg disagrees, **measured**: run
`49931014763` (PR #68's converted branch) died on `cargo test` with

```
error: linking with `cc` failed: exit status: 1
##[error]No space left on device : '/home/runner/_diag/pages/…'
```

A link-stage failure is the process being killed while mapping objects, which is
what memory/disk pressure looks like at that stage — not a code defect.

**It reproduces, and the second observation is the sharper one.** A later run of
this same branch failed `cargo test` with the *same* string `archimedes` had:
`collect2: fatal error: ld terminated with signal 7 [Bus error], core dumped`. So
this is not one repo's disk quota wearing a linker's costume — **two repos on the
same 2-vCPU label die the same way**, one with `No space left on device` and one
with a `Bus error` from `ld`, which is the two faces of the same resource
exhaustion. `archimedes`'s `target/` is far larger, so it was the earlier
observation that looked repo-specific; it is not.

Note the second failure that rides along: `Check the test suite left no temp
directories` also reddens, because a suite killed mid-run leaks its temp dirs.
That step is a symptom here, not a second defect — and it is the shape to
recognise, because the same step going red on a *completed* suite would be a real
temp-dir leak. Avrea's table offers `avrea-ubuntu-latest-8-vcpu`
(8 vCPU / 32 GB) for exactly this.

**Do not fix it by cutting tests.** The failure is capacity, and a narrower test
run would hide it until a release — the same shape as a guard that cannot see its
subject. Re-measure at the size you choose rather than assuming the number.

**And it is bigger than one leg.** `archimedes`'s Windows leg fails six loopback
MCP tests on the same label, and its Metrics tab reads **Disk max 100 %**, Memory
max 90 % — so that is the same exhaustion wearing a network-failure costume, not
a second problem.

**Applied here at 8 vCPU / 32 GB on all three legs** (`avrea-ubuntu-latest-8-vcpu`,
`avrea-windows-latest-8-vcpu`, `avrea-macos-latest-8-vcpu`). Both new labels were
probed first (run `50007609765`, archimedes PR #311): the ubuntu runner reported
29 GB RAM and 233 GB free. Note `avrea-windows-latest-8-vcpu` has **no row in
Avrea's table** and still resolved, so trusting the table would have pinned a year
(`avrea-windows-2025-*`) and inherited the `macos-14`-style brownout.

**The instrument is the job's Metrics tab, not the log.** Open the job, read the
graph, before theorising about a stack trace — an error string supports several
mechanisms and the metrics usually eliminate them in one look.
