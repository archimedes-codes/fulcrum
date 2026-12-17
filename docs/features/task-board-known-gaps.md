---
status: retired
last-verified: 2026-11-25
verified-by: >-
  re-measured at the tip of the task-board-selected-space run — the comment-only claim covers the run's ADR 0106 commit ALONE (landed in **PR (#186)**) and not the run — that commit changed no behaviour (its four `src` edits are comment text in `src/components/SessionConfigBlock.tsx`, `src/hooks/useActiveSpaceCwd.ts`, `src/components/StageEditor.test.tsx` and `src/store/sessions.ts`, so no test can show THOSE). The RUN is not comment-only, and two behavioural changes in it ARE test-visible — (i) the board's Space key moved from a prop to a store read, `TasksBoard` now calling `useSessions((s) => s.activeSpacePath)` and taking no Space prop at all, pinned by `renders the board for a SELECTED Space with no active Session (the board is per-Space)` in `src/components/TasksBoard.test.tsx` and by `the board loads for the selected Space when every Session is archived` in `src/App.test.tsx`; (ii) the sidebar's Archived section changed its open rule to follow the Landing Session, pinned by `the Archived section is OPEN by default when it holds the active Session`, `the Archived section stays collapsed by default when the active Session is elsewhere` and `the Archived section opens when the Landing Session ARRIVES after mount (the boot order)` in `src/components/SpacesList.test.tsx`. So nothing here should be read as "the run changed no behaviour". Every number below was re-run in this sitting and none is carried over. New for §7 — `grep -rn "useActiveSpaceCwd()" src/App.tsx src/components/ChatStream.tsx` gives **2** (the two production consumers and no third), `grep -rn "activeSpacePath=" src/App.tsx` gives **0** (the board's prop is gone) and `grep -c "useSessions((s) => s.activeSpacePath)" src/components/TasksBoard.tsx` gives **1**, `grep -rn "the board is only reachable while a Session IS active" src/` gives **0**, `grep -n "stored/paused banner" src/store/sessions.ts` gives **0**, `grep -n "disabled={activeSpacePath === null}" src/components/TasksBoard.tsx` gives **2** (so `New task` and `Configure` now gate on NO Space open rather than on no active Session), and `npx vitest run src/components/SessionConfigBlock.test.tsx src/components/StageEditor.test.tsx` gives **49 passed** with `pnpm build` green. Carried claims re-checked — `grep -rn "on_enter ==" src-tauri/src src` still gives **exactly 1** hit and it is `commands/tasks.rs`'s "compact" arm, `grep -rn "UPDATE stages SET on_enter = " src-tauri/src` still gives **2** hits both inside `storage/db/tests/mod.rs`, `grep -rn "DELETE FROM tasks" src-tauri/src` still gives **2** lines (one test and one prose comment) so §1 stays latent, and `grep -c "tauri::command" src-tauri/src/commands/tasks.rs` still gives **18**. ONE carried claim was FALSE and is corrected in §2 — `grep -rln "TaskStore" src-tauri/src` gives **12 files** now, and this line had been carrying **5**, which went stale twice and was never re-measured. The count is a moving target and this line is the proof — dated, because a bare number here rots inside a week (see the census convention above). The TRUE series, measured at each commit — **5** from `2814d561` itself (2026-11-11) through `256dab26` (2026-11-13), NOT "from before §2 existed" as this line used to say — `2814d561` is the commit that put the symbol into `src-tauri/src` AND wrote §2's bullet, and `git grep -l TaskStore 2814d561^ -- src-tauri/src` gives **0** files, so no pre-`2814d561` reading of 5 was ever possible (what §2 carried before the symbol existed was "0 files", which was TRUE of that tree); `256dab26` is the commit that wrote "the desktop count is 5, not 4" and was TRUE at its own commit, `agent/errors.rs` and `commands/tasks/tests/artifacts.rs` being the two §2's original **4** had missed; **8** at `b19dfe2e` (2026-11-16), which added `text.rs`, `commands/tasks/tests/board.rs` and `storage/db/tests/mod.rs` — a step no amendment of this line ever recorded, so the "5" it carried was already stale within three days; and **12** at `94af00d1` (2026-11-22), where the ADR 0113 subject split retired the single `db.rs` and its `tests/mod.rs` and gained `storage/db/{mod,artifacts,seams,tasks}.rs` plus `storage/db/tests/{seams,tasks}.rs` (2 removed and 6 added, so net +4). Note what the archaeology does NOT support — §2's original **4** was false the day it was written, not merely overtaken — at `2814d561` (2026-11-11), the commit that wrote it, the same grep already gave **5**, which is exactly what §2's own 2026-11-12 correction established, so the honest series is 5 → 8 → 12 and the 4 is a reading that was never true. §2's body carries the same **12** as its current figure and keeps that series as dated evidence of decay rather than as a contradiction. §5's seed sites were re-read rather than executed — `seed_default_stages` runs inside `get_board` before the stage SELECT and again inside `create_task`. Rust read, not executed; `cargo test` and `cargo clippy` deliberately not run here. Kept to one line and free of interior colons so this front-matter parses as strict YAML, which a MINORITY of the files in this directory do not — the durable claim is that RULE (AGENTS.md records it), the count rots, and it is therefore quoted dated rather than bare; re-measured 2026-11-23 as **31 files, 20 parse and 11 do not**, where the "27 files, 18 parse" this line carried from 2026-11-16 had decayed by four inside a week, and the "seven" before that had decayed by two. Re-measured 2026-11-13 for the drop-seeded-discuss-stage run (ADR 0107) — `grep -n "const DEFAULT_STAGES" src-tauri/src/storage/db.rs -A6` gives a `[(&str, &str, Option<&str>); 5]` of backlog / research / approved / doing / done with `research` the ONLY Skill-bearing entry, `grep -rn "seeds_the_six\|seeds_six" src-tauri/src` gives **0** (the six-stage pins are renamed, not merely failing), `grep -rn "UPDATE stages SET on_enter_skill" src-tauri/src/storage/db.rs` gives **2** and they are the ONLY two — the migration's `'research'` backfill and `set_stage_skill`'s parameterised write — so the `discuss` UPDATE and the `discuss` row-insert are gone, and the three gate pins that asserted the insert (`five_stage_database_gains_discuss_before_research_and_both_skills_on_open`, `a_space_that_already_has_a_discuss_row_is_left_alone_by_the_backfill`, `a_space_with_a_hand_renamed_research_slug_gains_no_discuss_row`) give **0** hits and are replaced by `the_on_enter_skill_gate_backfills_research_and_inserts_no_discuss_row`. §3 and §5 were re-read line by line, `docs/decisions/0098-*.md` was checked for a front-matter-only supersession note, and `docs/decisions/ | grep -oE "^[0-9]{4}" | sort | uniq -d` still gives **0086** alone. The §3 and §5 edits in THIS amendment are prose and front-matter only — no test reads `docs/`, so nothing could measure them and the greps above ARE the instrument (the code they describe landed in the two commits before this one).Re-measured 2026-11-14 for §8 (the `next_slugs` un-configure gap folded in from the edit-task-clear-fields run BEFORE that plan doc was deleted, since the report that found it is titled for the `edit_task` question and no one hunting a Stage-graph gap would reach it) — `grep -rn "UPDATE stages SET next_slugs" src-tauri/src --include=*.rs` gives **2** and exactly one is production, `set_stage_next` takes a plain slice so it has no third state, `seed_default_stages` and `create_stage` both omit the column so a NEW row is `NULL`, the strict-move gate comment reads "NULL passes unconditionally" so `None` is legal while `[]` refuses every move, and `set_stage_skill_sets_and_clears_the_skill` is the clear-capable precedent in the same file. §1–§7 were not re-measured in that sitting and none was rewritten by it. `ls docs/decisions/ | grep -oE "^[0-9]{4}" | sort | uniq -d` still gives **0086** alone. §8 is prose and front-matter only — no test reads `docs/`, so the greps above ARE the instrument. Re-measured 2026-11-16 for §2 item 2 (the seam-bypass claim) — `grep -n "THE ONE OWNER" src-tauri/src/storage/db.rs` gives **2** and `grep -n "crate::text::clean_title" src-tauri/src/storage/db.rs` gives **6** lines of which **2** are the call sites inside `Db::create_task` and `Db::edit_task`, `git grep -c "EmptyTitle" -- src-tauri/src/storage/db.rs src-tauri/src/agent/errors.rs` gives **9** and **8**, the two phrases that item 2 was built on gave **2** hits before it was rewritten and **0** after (`git grep -n "the seam bypasses nothing"` gives the rewritten title alone), and `git grep -n "task-board-known-gaps" -- src src-tauri scripts .github` gives **0**, which is why the greps in this clause carry the claim rather than any test. The census in the parenthetical above WAS re-measured in this sitting and is corrected here from 24 files / 15 parse to **27 files, 18 parse and 9 that do not**, under both the `split("---")[1]` method this file's own check uses and a strict front-matter parse, and the two methods name the same 9 (that 27/18/9 is KEPT as the dated reading it is — it is the decay evidence for the rule above; it had itself decayed to 31 files / 20 parse / 11 that do not by 2026-11-23, which is the figure the parenthetical carries now, re-measured under the same two methods and again naming the same files under both). §2 item 2 is prose and front-matter only, no test reads `docs/`, so the greps above ARE the instrument. §1 and §3–§8 were not re-measured in that sitting and none was rewritten by it. Re-measured 2026-11-23 for the new addressing block in §2 (ADR 0117 — a frame's delivery address is never a reply address) — `grep -n "fn a_subagents" src-tauri/tests/worker_e2e.rs` gives **1** and the name it lands on is `a_subagents_task_request_is_answered_in_the_child_and_not_the_parent`, quoted verbatim above; `grep -rn "task_reply_target\|TASK_BOARD_CALL_TIMEOUT\|with_board_deadline" src-tauri/src` gives **19** lines and the per-symbol split in that same order is **5 / 9 / 5**, measured 2026-11-23 at this HEAD by that exact command, and all 19 are in `agent/session/router.rs` which is why the block names the seam's owner rather than a commit hash. THE FIGURE IS DERIVED AND NOT CARRIED — re-run that command rather than quoting this clause, because a comment naming any one of the three symbols moves the count by one and the archaeology here proves that rather than arguing it — **17** at the run's board-seam addressing commit (all four revs below are **PR (#217)**, whose squash is their only `main`-reachable form — the branch-side hashes were re-anchored here per ADR 0125 §2; the series is dated by the commit's role, not by a hash) and TRUE at its own commit, **18** once that PR's board deadline test commit added a match inside a comment while its three-corrections commit failed to re-measure it, and **19** once its reaper-comment commit added a nineteenth by writing a comment that names this `const` itself — so the sentence that closed the previous amendment, "the 18 is the current reading", was falsified by that same round's next commit and is REMOVED rather than re-numbered in place, which is the SECOND decay inside this one run (the first being 17 to 18 above) and the reason this clause is now written as a command to re-run rather than as a number to carry; `docs/decisions/0117-*.md` and `docs/research/board-tool-hang-subagent-task-response-misroute.md` both exist in the tree; and the two `CONTEXT.md` terms the block leans on, **delivery address** and **origin address**, are both present in `CONTEXT.md`. `src-tauri/Cargo.toml` pinned `fulcrum-harness = "0.6.0"` when this was measured on 2026-11-23 (the desktop now pins a later crate — that clause is dated, not current, and nothing else in this stamp was re-verified against it), and the crate extract's `worker/manager/pump.rs` is where `delivery_id` is computed (3 hits), which is the durable spelling of the path the sibling doc `subagent-sessions.md` had to correct from — the pre-extraction desktop `worker/manager` file, which this checkout no longer holds and the crate now splits into `worker/manager/mod.rs` and `worker/manager/pump.rs` (crate-relative spellings; the crate is the one `src-tauri/Cargo.toml` pins). NOTHING in §1–§8 was re-run in this sitting and nothing outside the §2 addressing block was rewritten by it — the daemon's `task-unsupported` paragraph and its hang-until-cancel cost are carried UNCHANGED from the paragraph above and were re-READ only, and the non-discriminating-assertion finding is quoted from `worker_e2e.rs`'s own mutation note (the doc comment above that test records the failing message the mutation produced) rather than from a run in this sitting. The three citations a future reader will look for and that are DELIBERATELY ABSENT are the desktop branch hashes for this run and a desktop PR number, because the squash-merge convention orphans a cited branch hash and no desktop PR for this branch exists yet — hence the test name, ADR 0117 and the engine's `v0.6.0` / fulcrum PR #36 carry the claim instead (AGENTS.md's squash-orphan rule). Re-measured 2026-11-23 for the seam's timing and visibility claims, stated here as CURRENT truth only — this line's own history carried TWO false claims, that the render `timeoutMs` this repo SENDS is 5000 and the `unwrap_or(30_000)` fallback therefore unreachable (both of its citations landed in test code), and that the board deadline is landed BESIDE the arm's `record` sites (it is armed INSIDE the spawned future, which is why it covers less than the sentence implied); both are corrected below and the rest of that archaeology lives in the git log, which does not rot, so it is not repeated here. The naming backstop IS 30 s (`grep -rn "NAME_REQUEST_TIMEOUT" src-tauri/src/agent/session/naming.rs` gives three hits and exactly one is the `const` itself, `Duration::from_secs(30)`). The render path runs 30 000 END TO END — `grep -n "request_render" ~/.cargo/registry/src/*/fulcrum-harness-0.6.0/src/web/tools.rs` gives `requester.request_render(url, 30_000)` at 261 inside `exec_fetch_content` (`mod tests` there begins at 471), `grep -n "timeoutMs" ~/.cargo/registry/src/*/fulcrum-harness-0.6.0/src/worker/core.rs` gives `"timeoutMs"` at 196 inside `IpcRenderRequester::request_render` (`mod tests` begins at 990), and the desktop reads that frame back with an identical fallback (`grep -rn "unwrap_or(30_000)" src-tauri/src` gives exactly ONE hit, the `timeout_ms` field of the ONLY production `RenderRequest` construction, `grep -rn "render::RenderRequest {" src-tauri/src` giving exactly ONE hit and it in `session/router.rs`) — so the fallback and the value actually sent are the SAME number, which is what §2's paragraph says. Those four crate figures stay as LINE NUMBERS on purpose, a published crates.io version is immutable and cannot drift. The desktop numbers this line used to carry are replaced by CONTENT instead, and the reason is MEASURED rather than assumed — of the sixteen desktop line numbers the previous amendment carried, fourteen still resolved at this HEAD and TWO were already wrong on the day they were committed, both in `router.rs` (the `mod tests` and the 5000 payload, each sitting four lines BELOW the number cited for it), because the very commit that wrote those two numbers had added lines above them; that is the whole argument, a `file:line` into a moving file can be false the moment you write it, and `docs/agents/test-counts-and-splits.md` carries the rule (never cite `file:line`, it decays as files move). On that rule the 5000s that misled the earlier versions are located by WHAT THEY ARE rather than by a number — in `router.rs` the single 5000 `timeoutMs` payload sits BELOW that file's `mod tests`, which is why it is a test fixture and not production, and in `web/render.rs` BOTH 5000s sit inside `test_render_request_reply_serde`, a serde round-trip of a locally-built `RenderRequest`, the only 5000 in that file outside a test being the `tokio::time::timeout(Duration::from_millis(5000), win_rx)` window. `busy_timeout` is still 5 000 ms (`grep -n "busy_timeout" src-tauri/src/storage/db/mod.rs` → the `pragma_update` inside `set_journal_pragmas`), so the 6× holds. And the unqualified "every path that fails to answer records" stays FALSE — the `WorkerInboundEvent::TaskRequest` arm has exactly FOUR `diagnostics::record` SITES (`grep -c "diagnostics::record(" src-tauri/src/agent/session/router.rs` gives **4** — the trailing paren is what makes it a call site, because the bare symbol greps **6** in that file and the two extra are a doc comment and a test comment, not paths) and all four sit inside the `WorkerInboundEvent::TaskRequest` arm (`sed -n '/WorkerInboundEvent::TaskRequest {/,/WorkerInboundEvent::Exited(code)/p' src-tauri/src/agent/session/router.rs | grep -c "diagnostics::record("` gives the same **4**) and they cover only the four paths the arm's own comment scopes them to, its words being "every path below that fails to answer", namely the unroutable child frame, the missing `WorkerManager`, the `handle_for` miss and a `send_inbound_frame` `Err`; a panic inside the spawned answering task and a `tokio::spawn` on a shutting-down runtime stay SILENT and are covered by NEITHER mechanism, because the deadline is armed INSIDE the spawned future (`tokio::spawn` to `run_task_call` to `spawn_board` to `with_board_deadline`) so a task that panics or never runs never reaches it, while the Dead bound is disarmed for as long as a `tool_call_id` is outstanding, which is exactly a parked child's state. Both this file and `subagent-sessions.md` now carry the arm comment's OWN words "every path below that fails to answer" rather than a paraphrase of them, and name those two as the residual; §2 item 1 carries the same qualification. The directory census above was re-counted in the same sitting as 31 files / 20 parse / 11 that do not, under both the `split`-slice method this file's own check uses and a strict front-matter parse, and the two methods name the SAME 11 files. NOTHING in §1–§8 was RE-RUN in that sitting either — the instruments there are greps and a file census, and no test reads `docs/`. The parent-side negative in the end-to-end pin is NON-DISCRIMINATING and this file had been counting it as a tooth — MEASURED and not reasoned, with `task_reply_target` forced back to the delivery id and a probe placed before the child's tool-row poll giving `parent-row-count=3` and `parent-negative-predicate-holds=true`, i.e. the predicate HOLDS on the broken code (that run then died on the child's tool row, exactly as the mutation note says). One clause was ADDED and no behaviour changed — a timed-out board call may still COMMIT, because the `spawn_blocking` closure keeps the `conn` mutex, and `create_task` is the one non-idempotent verb (`grep -rn "Uuid::new_v4" src-tauri/src/storage/db/tasks.rs` gives exactly ONE hit, the `format!("tsk_{}", ...)` inside `create_task` that mints a fresh id per call), so a retry after a timed-out-but-committed create duplicates the card, while `write_artifact` upserts on `ON CONFLICT(task_id, key)` (`grep -rn "ON CONFLICT(task_id" src-tauri/src/storage/db/artifacts.rs` gives exactly ONE hit, inside `write_artifact`) and `edit_task` / `move_task` are last-writer-wins UPDATEs (`grep -n "UPDATE tasks SET" src-tauri/src/storage/db/tasks.rs` gives exactly TWO statements, one inside each of those two functions). Those four paths are the POST-split files — the stale `storage/db.rs` references elsewhere in this file are pre-existing decay from the ADR 0113 split, in sections this branch never touched, and were left EXACTLY as found on purpose rather than swept up inside a hang-fix PR. Runs in that sitting — `cargo test --lib -- a_board_call an_unanswerable unroutable a_subagents a_main_frame` gives **6 passed**, `cargo test --test worker_e2e` gives **13 passed**, `cargo clippy --all-targets -- -D warnings` gives **0**, `cargo fmt --all -- --check` is clean, `bash scripts/check-file-size.sh` is clean, and TWO more mutations were run to prove the test edits bite — forcing the const to `from_secs(130)` reddens the deadline test on the new `timed out after 30s` phrase (a bare `30s` would have PASSED it, since `grep -c "30s"` on the resulting 130s sentence gives 1), and `on_worker_crash` placed immediately before the `stalled_info` negative reddens THAT assertion, which is the measurement that REFUTES the review finding calling it vacuous (the row is absent on the passing path, true, but the ONLY writer of its `stalled` slice is `handle_crash`, which writes through the entry-or-default helper and CREATES that row for an id never started). Re-measured 2026-11-24 for the auto-advance chain (ADR 0119) — `grep -c "tauri::command" src-tauri/src/commands/tasks.rs` gives **26** (19 at `main`, so seven new commands) and that is the figure the header now carries in place of the stale **eighteen**; `grep -rn "UPDATE stages SET on_enter = " src-tauri/src` still gives **2** hits and both are still tests, but the file they sit in MOVED with the ADR 0113 split, so §3's bullet now names `storage/db/tests/{stages,tasks}.rs` rather than the retired `storage/db/tests/mod.rs` — a count that held while its cited path went stale, which is the same decay class this front matter exists to record; `grep -rn "UPDATE stages SET next_slugs" src-tauri/src --include=*.rs` still gives **2** with exactly one production site, `Db::set_stage_next` still takes a plain `&[String]`, so §8 STAYS OPEN and is amended rather than closed, with the clearable precedent now in-repo three times (`Db::set_stage_prompt_prefix`, `Db::set_auto_guards` on both parameters, `Db::set_stage_skill`); `grep -c "gate(&mut conn, " src-tauri/src/storage/db/mod.rs` gives **17** and `ls docs/decisions/ | grep -oE "^[0-9]{4}" | sort | uniq -d` still gives **0086** alone, where 0119 is new and not a duplicate; `grep -c "from \"shiki\"" src/components/AgentMarkdown.tsx src/components/CodemodeCard.tsx` gives **1** and **1**, which is §9b; and §9a's stall is documented from `store/workflowChain.ts`'s and `store/taskLaunch.ts`'s own shipped headers plus `vite.config.ts`'s 20 s `testTimeout`, which is what makes `returns while the next launch has not resolved` in `src/store/workflowChain.test.ts` reddening-by-timeout the only pin that distinguishes `void` from `await`. §1, §2 and §4–§7 were NOT re-measured in this sitting and none was rewritten by it. Runs — `cargo test --workspace` 1167 passed / 0 failed, `pnpm test` 4769 passed and 1 skipped over 198 files, `bash scripts/check-file-size.sh` green with both ledgers byte-identical, `bash scripts/check-commands.sh` green at 79 registered and 78 consumed. The §3, §8, §9 and header edits are prose and front matter only — no test reads `docs/`, so the greps above ARE the instrument. Re-measured 2026-11-25 for ADR 0102 / issue #183 (the Tool separation run — the seven board verbs became this repo's own Host tools and the crate's `trait TaskStore` was deleted in the published `fulcrum-harness` 0.8.0). §2 was REWRITTEN rather than re-numbered, because its whole vocabulary went false while its facts held. The instruments, all re-run in that sitting — `grep -rln "TaskStore" src-tauri/src` gives **14** files and ALL 14 are PROSE, and with comments stripped the same scan leaves **1** file, `commands/tasks/tests/artifacts.rs`, whose only CODE occurrence is inside the comment-stripper's own fixture string, so `impl TaskStore for Db` is gone from the tree; `grep -c "diagnostics::record(" src-tauri/src/agent/session/router.rs` gives **5** lines of which **4** are call sites (`sed -n "/WorkerInboundEvent::HostToolCall {/,/WorkerInboundEvent::Exited(code)/p"` over the same file gives the same **4**) and all four sit in the `HostToolCall` arm; `tool_specs()` is **19** and `host_tool_specs()` is **7** and `agent/host_tools/tests/surface.rs` pins both plus the composed **26**; the engine repo's daemon refusal type is `host-tool-unsupported` and its two pins are `a_host_tool_call_gets_a_loud_host_tool_unsupported_refusal` and `the_host_tool_refusal_is_never_a_silent_drop`, with `HostToolCleanup` the surviving Drop guard. FOUR test names this file cited are DELETED and are marked as such where they appeared — `run_task_call_creates_edits_and_moves_and_shapes_each_answer`, `run_task_call_refuses_a_bad_artifact_key_and_an_oversized_markdown`, `the_task_store_refuses_a_key_outside_the_grammar_and_writes_nothing`, and `a_task_request_gets_a_loud_task_unsupported_refusal` — and `spawn_board`, `with_board_deadline` and `TASK_BOARD_CALL_TIMEOUT` moved from `router.rs` to `src-tauri/src/agent/host_tools/exec/mod.rs`, answering the desktop's own `HostToolError`. ONE surviving test keeps the dead frame word in its name, `a_subagents_task_request_is_answered_in_the_child_and_not_the_parent`. §1 and §3–§10 were NOT re-measured in that sitting and none was rewritten by it. Runs at that sitting — `cargo test --no-fail-fast` 0 failed, `cargo clippy --all-targets -- -D warnings` 0, `cargo fmt --all -- --check` clean, `pnpm build` 0, `pnpm test` green, `npx vitest run src/lib/toolDetailsRegistry.test.ts` 38 passed, `bash scripts/check-file-size.sh` green. §2 is prose and front matter only — no test reads `docs/`, so the greps above ARE the instrument and the §2 claims are re-READ rather than executed. Re-measured 2026-12-05 for the §2 item 3 amendment (the live-refresh run, recorded as ADR 0134 — `docs/decisions/0134-the-board-repaints-on-a-raised-tick-not-on-a-new-event.md`). The instruments, every one re-run in that sitting at that tree — `grep -rn "\.load(\|void load(" src --include=*.ts --include=*.tsx | grep -v "\.test\."` gives **3** production sites (`TasksBoard`'s mount effect, `WorkflowsCanvas`'s mount effect, `store/workflows.ts`), which refutes the "exactly one call site" this item AND §7 both carried; `grep -rn "useTasks.getState().refresh(" src --include=*.ts --include=*.tsx | grep -v "\.test\."` gives **3** more (`useTaskBoardAutoRefresh`, `SpacesList`, `store/mailLinks.ts`), which is why both sections now print the COMMAND instead of the count; `grep -n "PRODUCER_KEYS.length).toBe" src/lib/toolDetailsRegistry.test.ts` gives `toBe(40)`, so the "grew from 35 to 39" §2 item 3 carried is kept as DATED history of the wave that added the four and not as a current count (`advanceAdvice` is the name that arrived after them); `grep -n "required.*space_path.*title" src-tauri/src/agent/host_tools/specs.rs` gives **1** hit and it is `create_task`'s spec, which is the mechanism behind the cross-Space residual; the pinned crate's `harness/loop/codemode.rs` `emit_live` (lines 1157-1168 of the published `fulcrum-harness` 0.12.1 extract, where a crates.io version is immutable so a line number cannot drift) emits for `self.parent_call_id` with the title `"codemode"`, which is the mechanism behind the script residual; `grep -rn "noteBoardWriteFrame(" src/App.tsx` gives **1** production call site; `grep -rn "useTaskBoardAutoRefresh(" src --include=*.tsx` gives **2** mount points (`TasksBoard`, `WorkflowsCanvas`); `ls docs/decisions/ | grep -oE "^[0-9]{4}" | sort | uniq -d` gives **0086 / 0121 / 0131** and NOT **0133**, so the new ADR is not a NEW duplicate (the three siblings are pre-existing and were deliberately not "fixed", because a gate that always fails gets waved off) — **OVERTOWN BY A CONCURRENT BRANCH, and the ADR was RENUMBERED to 0134**: that gate passed at this tree because it reads the DIRECTORY, and the other claim to 0133 lived on `feature/attention-alert-sound` (**PR (#250)**, card #79), which is not in this working tree and had never been merged here. The gate is sound and this is exactly the case AGENTS.md warns about ("verify against the DIRECTORY" catches untracked neighbours, but it cannot see a number claimed on a SIBLING BRANCH that has not landed). Both claims were real: that branch's ADR commit is dated **21 minutes EARLIER** than this run's, and its card already sits at `done`, so **the later claim yields** and this decision is now `docs/decisions/0134-the-board-repaints-on-a-raised-tick-not-on-a-new-event.md`. 0134 was confirmed free on **every** ref (`origin/main` and all four open feature branches), and the duplicate gate above still prints the SAME three pre-existing siblings — a renumber does not create a fourth. The durable lesson is that the gate is a **tree-local** check, so two branches planned in parallel can each pass it for the same number; before tagging an ADR number on a branch that will not merge for hours, re-check the **remote branch list**, not just the directory. and `grep -c "refresh" docs/features/task-board-known-gaps.md` reads **non-zero** at this tree where the same command read **0** at the base of the run, which is the whole point of the card (RE-MEASURED in the 2026-12-05 review sitting at the tip of this same run — that command now reads **5**, and the other greps in this clause were re-run there too and every one still reproduces — **3** `load` sites, **3** `refresh` sites, `toBe(40)`, **1** `noteBoardWriteFrame(` call site in `src/App.tsx`, **2** `useTaskBoardAutoRefresh(` mounts, and the duplicate-number census **0086 / 0121 / 0131**; the ADR number this clause carried as free was **0133** and it has since been RENUMBERED to **0134** because `feature/attention-alert-sound` (**PR (#250)**) claimed it 21 minutes earlier — see the paragraph above, which records that the directory gate cannot see a sibling branch; the branch hash this sitting first wrote here was REMOVED per ADR 0125, a squash orphans a branch-local anchor). ONE figure OUTSIDE this card's sections was measured and deliberately NOT rewritten — `grep -c '#\[tauri::command\]' src-tauri/src/commands/tasks.rs` gives **28** here and **28** at `main`, where the header paragraph above carries **27** from its 2026-12-01 reading — the header is not a section this run was asked to touch, so the discrepancy is RECORDED here rather than swept inside a docs card, and the header's own advice stands (re-run the bracketed needle, do not carry either figure). Runs in that sitting — `pnpm test` **277 files, 5939 passed, 1 skipped** (RE-MEASURED in the 2026-12-05 review sitting at the tip of this same run, by `pnpm test` itself; the clause carried **5937**, which was true of the tree BEFORE this run's last two commits, both of which added cases to `store/boardWriteSignal.test.ts` — a run total quoted into this file is exactly the figure its own header says decays, so RE-RUN the command and do not carry either number; RE-MEASURED AGAIN in the 2026-12-05 comment-corrections sitting by `TMPDIR=$HOME/.tmp pnpm test` itself, which gives **277 files, 5940 passed, 1 skipped** — one more than the figure this clause carried, and the whole delta is the ONE case that sitting added to `src/store/boardWriteSignal.test.ts` to pin the delete-first ordering in the raise arm against a throwing listener, every other edit in that sitting being comment or prose text that no test can observe)); `pnpm build` exit **0**; `bash scripts/check-file-size.sh` exit **0**; `npx vitest run src/lib/toolDetailsRegistry.test.ts` **39 passed**, which is the proof this run added NO reader of the four `details` keys (an added reader would move the Part-2c exception table and redden it); `npx vitest run src/App.boardWrite.test.tsx` **6 passed** after a COMMENT-ONLY correction to that file's header, which had continued to tell the next reader the read half could not live in that file after the integration made it live there; and the run's own three mechanism files **54 passed** together (RE-MEASURED in that same sitting — `TMPDIR=$HOME/.tmp npx vitest run src/store/boardWriteSignal.test.ts src/App.boardWrite.test.tsx src/components/TasksBoardAutoRefresh.test.tsx` gives **54**, and run one file at a time it splits **33 / 6 / 15**; the clause carried **52**, which was true before the two later commits added the fan-out and the per-Session park cases to `store/boardWriteSignal.test.ts` — re-run that command, do not carry 54 either; RE-MEASURED in the 2026-12-05 comment-corrections sitting, which gives **55** and splits **34 / 6 / 15**, the one added case being that sitting's throwing-listener pin in `src/store/boardWriteSignal.test.ts` — and note what that case pins: `boardWriteSignal.ts`'s raise arm deletes the parked entry BEFORE it fans out, which covers the throwing-listener path and nothing else, since the fan-out is synchronous, so a replayed terminal frame finds the entry gone whichever of the two statements runs first). NO Rust leg was run, because this run touches no Rust file. §1, §3, §4, §5, §8, §9, §10 and the header census were NOT re-measured in that sitting and none was rewritten by it; §6 and §7 were re-READ line by line and ONLY the two paragraphs the card names were rewritten, the rest of both sections carried UNCHANGED. The sibling `docs/features/session-ready-marker.md` was edited in FOUR places (the sentence that pointed at §2 item 3, now saying that item is marked CLOSED; the refresh section's two bullets, where the "No new Tauri event" bullet is KEPT — it remains true and this run adds no event — and gains the mid-turn tick as a second trigger of the same debounce; the fence-consequence paragraph, whose two premises the shipped code refutes; and the `beginTurn` bullet that said the hook re-reads "only on `inTurn`'s falling edge"), plus a note explaining why `boardReadyMarks.test.ts`'s `the falling-edge read after the turn lights the bell the mid-turn claim earned` KEEPS its wording while its body now names both triggers — the title is retained because that doc cites it VERBATIM and a rename would break the citation in the other direction, and the case's subject is the fence, which did not move. That file's own `verified-by` stamp was NOT re-run here. `last-verified` above is left as it is on purpose — this sitting re-verified three sections, not the file, and a stamp that reads as a full-file re-verification would be the falsest kind of tidy. The hazard this front matter names about ITSELF is real and was handled the way AGENTS.md states it — the clause was APPENDED to this same folded scalar rather than restructuring it, and no bare space-then-hash was written into a value (a parenthesised reference is written `(#123)`), then the block was re-parsed strictly to confirm the value still arrives whole. Re-measured 2026-12-05 in the review sitting on this same branch (PR (#249)) after a bot finding showed the §2 item 3 trigger could not resolve a Task Assistant sidecar Session at all — `store/boardWriteSignal.ts` now resolves the Space through `spaceOfWriter`, the three-list walk first and `store/taskAssistant.ts`'s two per-Space maps second, because `list_sessions` retains OUT `db.task_assistant_session_ids()` and the sidecar's allowlist is four of the five board verbs. The instruments from the earlier 2026-12-05 sitting all still reproduce UNCHANGED (three `load` sites, three `refresh` sites, `toBe(40)`, one `noteBoardWriteFrame(` call site, two `useTaskBoardAutoRefresh(` mounts, duplicate-number census 0086 / 0121 / 0131) EXCEPT the mocker census, which this sitting did not move because the new cases live in a file that already mocks nothing — re-run `grep -n "expect(mockers).toHaveLength" src/lib/tauriBarrel.test.ts` rather than carrying its number. §2 item 3's residual list went from FIVE to SIX, the added one being a Mail Session's write, and §7's pointer paragraph was corrected to match. Runs in this sitting — `pnpm test` 277 files and 5944 passed and 1 skipped (four cases added to `src/store/boardWriteSignal.test.ts`, every one of them re-run red against a deleted fallback and against a reversed lookup order), `pnpm build` exit 0, `bash scripts/check-file-size.sh` exit 0 with NO ledger diff, all seven `scripts/*.test.sh` exit 0, and NO Rust leg run because the branch still touches no Rust file. Only §2 item 3 and §7 were touched here, nothing else in §1 to §10 was re-measured.
---

# Task board — known gaps

> ## What changed since this reading
>
> the **Task board is gone**, and so is every gap this file records.
>
> Measured at the tree this stamp was written on: no `TasksBoard.tsx`, no `TaskDetailDialog.tsx`, no `TaskDetailProperties`, and **no `tasks` or `stages` table** — `Db::open` creates `sessions`, `messages`, `native_messages`, `search_provider_keys` and `scratchpad_sessions`, and nothing else. `STAGE_COLUMNS` does not exist. The retired verbs (`list_board`, `get_task`, `create_task`, `edit_task`, `move_task`, `get_artifact`, `write_artifact`) are absent from the advertised surface — `agent/host_tools/tests/surface.rs` pins the composed set at 27 names — though they still RENDER inside an old transcript row, which CONTEXT.md's **Task** entry records.
>
> Kept rather than deleted because eight ADRs cite this file by name (`0090`, `0092`, `0098`, `0099`, `0100`, `0106`, `0107`, `0115`), and ADR 0140's rule is that the archive keeps its slugs. Read it as the gap list a board had, not as an open list.


Accepted, unfixed defects and deliberately-unbuilt scope in the per-Space Task board (the
`tasks` / `stages` / `task_sessions` / `task_artifacts` / `workflow_runs` tables, their **twenty-seven**
IPC commands — re-measured 2026-12-01 by `grep -c '#\[tauri::command\]' src-tauri/src/commands/tasks.rs`
(the BRACKETED needle — see the dated note below the unbracketed one counts prose too), which reads
**27** here and **27** at `main`; the earlier measurements this paragraph used to carry are kept below
as the dated decay record they are, and the 27 is a dated reading too — re-run that command rather than
quoting this number. The historical split the older clause drew still holds: the seven model-facing
verbs, now this repo's own **Host tool**s rather than the
crate's `TaskStore` seam (ADR 0102 / issue #183), and the board surface).
**Re-measured 2026-11-25 and BOTH halves of that evidence are now stale while the headline count is
coincidentally still right — use the bracketed needle.** `grep -c '#\[tauri::command\]'
src-tauri/src/commands/tasks.rs` reads **26** at this tip and **25** at `main`; the one addition since
the measurement above is `set_stage_position` (ADR 0120), and `main` has moved because the
auto-advance branch landed on it (19 → 25, i.e. the seven it added less `workflow_run_open`, deleted as
dead IPC — which is why the older clause's "19 at `main`" was true of *its* `main` and is not a number
to carry). **The unbracketed needle the clause above prescribes now reads 27, not 26**, because
`commands/tasks.rs`'s own header comment spells that counting command in prose — the trap
`tauriBoundary.test.ts` records, a doc-comment that reproduces a grep needle makes the grep count prose.
So "twenty-six" stands, and the command that was cited for it must be re-run with the brackets.
**Re-measured 2026-12-01 and "twenty-six" no longer stands: the board's commands are
TWENTY-SEVEN.** `grep -c '#\[tauri::command\]' src-tauri/src/commands/tasks.rs` reads **27** at this
tip and **27** at `main`, so the 27th is NOT this branch's — the bracketed needle read 26 at the
2026-11-25 measurement above and `workflow_advance_advice` landed after it (on `main`, via the
`mark_done` run), which is the third time this one number has moved under this file's own prose.
The unbracketed needle reads **28** here for the reason the clause above names — the file's header
comment spells the counting command in prose — so the bracketed form is the only one to quote, and
**the figure above is a dated reading: re-run that command, do not carry 27.**
They live here because the roadmap family that recorded them
(`docs/roadmap/kanban-task-board-*.md`) is deleted on ship and nothing under `docs/roadmap/`
is recoverable afterwards — no `git checkout`, no stash, no dangling blob. This is the
surviving home. Read it before concluding that a limit or a gap is handled.

The storage decision itself is ADR 0090 (no foreign key to `spaces`, lazy stage seeding), the
frozen checklist boundary is ADR 0093, the model-facing seam is ADR 0092, the Stage-owned launch
Skill is ADR 0098, the transition graph is ADR 0099, the artifact table is ADR 0100, and the
auto-advance chain's rulings — where its bounds are judged, what a tripped bound closes, and why a
`NULL` cost cannot trip its ceiling — are ADR 0119. This file holds only what is still open. Note that
ADRs 0098 and 0099 each close a Consequence with "the board still has no model-facing tools …
desktop-only" — true of THOSE changes, false of the board after #180, and §2 is where that lives now
(ADR 0100 says so explicitly).

## 1. Task `number`s ARE reusable, and ADR 0090 says the opposite

**The most load-bearing item here, and it is latent.** ADR 0090 states that numbers "are
never reused after a delete: reusing `#2` would silently re-point every historical mention of
`T2`", and in the same breath mandates
`COALESCE((SELECT MAX(number) FROM tasks WHERE space_path = ?1), 0) + 1`. Those two statements
cannot both hold. Measured against that expression — create four tasks, delete `#4`, create
again — the next task is `#4`. Deleting a *middle* number instead leaves a permanent gap
(`[1,3]` then yields `4`), so only the highest-position delete reuses, which is exactly the
case a "delete the card I just made" flow produces.

Honouring the invariant needs a per-Space counter table, which is a schema change no approved
constraint authorises, so the shipped SQL is the ADR's own SQL and the claim is the thing that
is wrong.

**Why this is not currently a bug** — verified, not assumed:

- There is **no delete verb for tasks**. `grep -rn "DELETE FROM tasks" src-tauri/src` gives **2**
  lines and only one is code — the other is a prose comment — and the code site simulates a delete to
  pin numbering. **The two paths this bullet used to name are both wrong** (re-measured 2026-12-01:
  the count holds at **2**, the locations moved with the ADR 0113 subject split). The prose comment is
  in `storage/db/mod.rs` — above the `task_artifacts` no-foreign-key note — and the code site is in
  `storage/db/tests/tasks.rs`. `storage/db.rs` no longer exists at all, and `storage/db/tests/mod.rs`
  survives only as the module declarations, so the site is not in it either. That is the decay class
  `docs/agents/test-counts-and-splits.md` warns about: a count survives a split, a path does not.
  Locate this pair by the `DELETE FROM tasks` string, not by a file name.
- `delete_space` runs `DELETE FROM spaces WHERE path = ?1` and nothing else, and the deliberate
  absence of a foreign key (ADR 0090's whole point — closing a Space tab must not cascade a
  board away) means board rows survive it. So no reachable path deletes one task.

A1 pinned the achievable half — `create_task_numbers_are_per_space_and_1_based_and_never_reused`
covers the middle-delete gap — and the boundary is commented at the statement.

**The obligation:** if a task delete is ever added, this becomes live and must be resolved
first. Either amend ADR 0090's claim to "numbers are not renumbered, and a deleted highest
number may be reused" or add the counter table. Do not let a delete command land against the
current SQL — the failure is silent and it re-points every historical `T2` mention.

## 2. The model CAN see and move a card — and the daemon still cannot serve it

**This section used to say the harness tools were never built. That became false on a later branch
and the sentence was rewritten, not deleted — the same discipline §1 asks of ADR 0090. It has since
gone false a SECOND way, in its own vocabulary rather than in its facts, and the same rule applies:
ADR 0102 / issue #183 moved these seven verbs from a crate-owned `TaskStore` seam to a Client-owned
set of **Host tool**s, so the section below now describes the mechanism that exists and marks each
claim whose symbol is dead.**

Seven model-facing verbs now exist, and every one of them reaches the desktop's SQLite through one
door: `list_board` / `get_task` / `create_task` / `edit_task` / `move_task` / `get_artifact` /
`write_artifact` (ADR 0092's five board tools plus ADR 0100's two artifact tools). What changed is
OWNERSHIP, not the model's surface — the same seven names, the same `details` payloads, a different
process answering. ADR 0102 §2.3's rule: a tool whose substance acts on HOST state is a host tool,
the board IS the desktop's SQLite, and the **Worker** has no `Db` (ADR 0025). Measured, not assumed:

- **`grep -rln "TaskStore" src-tauri/src` → 14 files, re-run 2026-11-25 — and the reading is now
  worth LESS than the number, not more: ALL 14 are PROSE.** The symbol exists in **zero** files'
  CODE: stripping comments first (`grep -vcE`-style line stripping over every `.rs` under
  `src-tauri/`) leaves exactly **1** file, `commands/tasks/tests/artifacts.rs`, and that one names
  `TaskStore` inside `the_comment_stripper_removes_prose_and_keeps_code`'s own fixture STRING — the
  stripper's vacuity guard, which is required to keep naming a code shape. So the census that used
  to be this section's load-bearing evidence is now a census of comments, and
  `impl TaskStore for Db` — the half that carried the claim — is **gone from the tree**: ADR 0102's
  F3 deleted `trait TaskStore` from `fulcrum-harness` (published 0.8.0) and D1 replaced the trait
  impl with `src-tauri/src/agent/host_tools/{mod,specs,exec}.rs`. Pin 4 of `tests/fulcrum_seams.rs`
  (the seven-verb round trip through the trait) was deleted with it, and its role moved to
  `agent/host_tools/tests/{shape,mapping,verbs,surface}.rs`. **The series is restated inline above
  rather than carried as a separate archaeology paragraph, because the paragraph this bullet replaced
  was a history of a symbol that now appears in zero files' code — how fast a symbol census rots
  (three true readings in nine days) is the finding, and it is no longer a measurement of anything
  live. Do not re-run this grep expecting a seam.** The series was
  **5** → **8** → **12** → **0 in code**: **5** held from `2814d561` itself — the commit
  that introduced the symbol into `src-tauri/src` AND wrote this bullet, so there is NO window before it
  in which 5 held (`git grep -l TaskStore 2814d561^ -- src-tauri/src` gives **0** files; the symbol did
  not exist there, and what §2 said before it was "0 files", which was TRUE then) — through
  `256dab26` (2026-11-13), the commit that wrote "the desktop count is 5, not 4" and was TRUE at
  its own commit — the two extra files were
  `agent/errors.rs` (a prose comment naming the `TaskStore`
  backstop, from the D2 fix) and `commands/tasks/tests/artifacts.rs`, and `agent/session/router.rs` was
  already in the count; **8** at `b19dfe2e` (2026-11-16), which brought in `text.rs`,
  `commands/tasks/tests/board.rs` and `storage/db/tests/mod.rs`; and **12** at `94af00d1` (2026-11-22),
  where the ADR 0113 subject split retired the single `db.rs` and its `tests/mod.rs` and gained
  `storage/db/{mod,artifacts,seams,tasks}.rs` plus `storage/db/tests/{seams,tasks}.rs` (2 out, 6 in).
  The point the number was always standing in for moved, and it is now carried by a different
  instrument entirely: the seven verbs' ANSWER SHAPES are pinned by
  `agent/host_tools/tests/shape.rs`, which asserts each `details` payload's exact key set, and the
  advertised surface by `agent/host_tools/tests/surface.rs`, which pins the desktop's verb names
  (**nine** since `specstream_search`), their disjointness from `tool_specs()`, and the composed
  **28**. FIGURE REPAIRED 2026-11-30, and it was ALREADY WRONG BEFORE THE BRANCH THAT MADE IT
  WRONGER: this sentence read "seven … 26" from its 2026-11-25 measurement, `mark_done` made it
  eight-and-27 on `main` (measured — `git show main:src-tauri/src/agent/host_tools/tests/surface.rs`
  declares `const HOST_TOOL_NAMES` as `[&str; 8]` and asserts `names.len()` at 27), and
  `specstream_search` moved it again to nine-and-28. Re-run the greps, do not carry either figure.
- **The advertised set is now composed from TWO owners, and both halves are counted on this side.**
  `tool_specs()` in the pinned crate is **19** (F3 deleted the seven; it was 26 in 0.7.0 and 19 in
  0.1.0 — the number came full circle, which is a coincidence and not a check), and this repo
  contributes the other **9** as data (FIGURE REPAIRED 2026-11-30 — this bullet carried **7** from
  its 2026-11-25 measurement, `mark_done` made it **8** on `main`, and `specstream_search` makes it
  **9**; the seven BOARD verbs this section is about are still seven and are the first seven in the
  list): `agent/host_tools/specs.rs` builds nine `ToolSpec`s,
  `host_tool_specs()` hands them to the ONE production `StartEnv` in
  `session/mod.rs::establish_worker_session` via `with_host_tools`, and the ENGINE composes
  `builtins() ++ host_entries_attached(env.host_tools)`. The desktop never injects a Rust object into
  a Worker — the Worker is a second process of the same binary — so the specs cross as JSON and ADR
  0091's "the desktop drives; the crate never pulls" holds verbatim. `surface.rs` pins 19, the nine,
  the disjointness and the composed **28**; the crate pins its own 26-name half
  (`the_composed_advertised_set_is_exactly_the_twenty_six_names`, whose host-bound fixture list is
  the seven board verbs and cannot see a desktop name from inside the crate). **`list_tools` (the
  Settings checkbox list) reads the SAME composed set** since this commit — before it, the seven host
  verbs were advertised to the model and invisible to Settings, and therefore un-disableable through
  `enabled_tools`. That was ADR 0102 §2.3's second read site and it is closed.
- The desktop answers the wire: `router.rs` has a `WorkerInboundEvent::HostToolCall` arm whose body is
  `host_tools::run`, and `run` builds every answer as a **written-out struct literal** rather than by
  returning a `Db` method's value. That is the surviving half of the old qualification rule. It used
  to be spelled `<Db as TaskStore>::verb(…)` and pinned by
  `run_task_call_creates_edits_and_moves_and_shapes_each_answer`, and the hazard it guarded is
  unchanged: **six of the seven verbs have an INHERENT `Db` twin with a thinner shape** (storage's
  `MoveOutcome` is `{ on_enter }` alone where the wire needs `toStage` / `onEnter` / `note`;
  `get_task`'s inherent row has no `artifactKeys`; there is no inherent `list_board` at all). With the
  trait deleted nothing forces the full shape any more, so the guard is now TYPE-level and stronger
  than the old one: an orchestrator mutation that spelled the move arm back to the inherent thin shape
  **does not compile** (`E0609: no field to_stage on MoveOutcome`), and a mutation that does compile —
  rebuilding `details` as the thin `{onEnter}` JSON — reddens both
  `a_move_task_answer_carries_to_stage_on_enter_and_note_all_three` and
  `every_details_payload_key_set_matches_the_frozen_frontend_fixtures`.
- The round trip is proven through a real Worker, not a fake: `worker_e2e.rs`'s
  `task_artifact_round_trips_through_a_real_worker` writes an artifact and reads it back across a
  live pipe, and its doc comment enumerates four mutations that would catch a "fully wired but
  returns nothing" seam — the shape ADR 0091 warns about. **Amended 2026-11-23: this bullet used to
  stand as THE proof of the seam, and it is not — it attaches a MAIN session, where the pump's delivery
  address and the emitting loop's own id are the SAME id, so it cannot see an addressing error at all.
  That is not a criticism of the test, it is why ADR 0117's bug shipped green.** The seam now has a
  SECOND end-to-end proof, on the path the first one never crossed:
  `a_subagents_task_request_is_answered_in_the_child_and_not_the_parent`, same file, dispatching a real
  **Subagent session**. Read the addressing block below before citing either one as "the" proof — the
  two pin different things, and the artifact round trip pins LESS than it looks like it pins.
- `worker_e2e.rs`'s `assert_advertised_tools` replaced the old `read`/`subagent` substring ban with
  **enumerated names** compared against each case's own enabled set. Issue #180 F1 made the
  substring form VACUOUS rather than wrong — a Task description saying "read a board" would have
  made it pass while proving nothing. **Amended 2026-11-25: the crate-side twin of this bullet is
  GONE.** `no_task_tool_description_names_read_or_subagent` was deleted with the crate's seven specs
  (F3), so the ban would have died silently — the seven descriptions are now this repo's text, and a
  substring in one of them would make the Windows-leg `!tools_section.contains("read")` assertion pass
  while proving nothing. `agent/host_tools/tests/surface.rs`'s
  `no_host_tool_spec_names_read_or_subagent` re-establishes it HERE, over the WHOLE spec (name,
  description AND parameters), and `specs.rs`'s header states the constraint on the strings
  themselves — which is why the carried-over 0.7.0 texts say "fetch" / "load" / "show" rather than
  "read", and avoid `thread` / `already` / `spread` / `threshold` too.

**The gap that replaced the gap — the daemon refuses, loudly.** The engine repo's `fulcrum` member
(`fulcrum/src/serve.rs`, `publish = false`, so NOT in the crate this repo pins) answers
`WorkerInboundEvent::HostToolCall` with a **`host-tool-unsupported`** frame naming the `requestId` it
refuses, because the daemon holds no board and cannot produce an `Inbound::HostToolResponse`.
`a_host_tool_call_gets_a_loud_host_tool_unsupported_refusal` and
`the_host_tool_refusal_is_never_a_silent_drop` pin both halves — the refusal must be a relay with a
reason, and must never be the `null` that recreates a hang with no diagnosis. **Amended 2026-11-25:**
this paragraph named the frame `task-unsupported`, the tests
`a_task_request_gets_a_loud_task_unsupported_refusal` /
`the_task_refusal_is_never_a_silent_drop`, and the cleanup guard `TaskRequestCleanup`; F3 deleted all
three names and F2's generic pair replaced them, with `HostToolCleanup` the surviving Drop guard that
empties the parked call's pending entry. The FACTS are unchanged, and so is the reason: **board tools
do not work against the daemon**, the failure mode is deliberate, and the Worker's oneshot stays
unresolved until the turn token cancels the parked call and the cleanup guard empties the pending map.
A human sees a reason on screen instead of a tool that looks frozen; the model still
gets no answer. That hang-until-cancel is the real remaining cost of this section.

**That hang and THIS hang are different bugs that only share a symptom — do not merge them.** The
paragraph above describes a Worker parked because the process it asked **refused** to answer, loudly,
and the refusal is the design. A **Subagent**'s board call hung for the opposite reason: the answer WAS
computed, successfully, and written into the WRONG Worker — a silent misdelivery with no refusal
anywhere on the wire (ADR 0117; `docs/research/board-tool-hang-subagent-task-response-misroute.md`).
Nothing about the daemon's `task-unsupported` refusal was wrong, nothing about it was changed by the
addressing fix, and the daemon **still** refuses with `host-tool-unsupported` (the type was renamed
with the frame pair; the refusal it carries and the hang that follows it are the same two facts) and
**still** hangs until
cancel — the two facts sit beside each other unchanged. The shared symptom (a tool call that never
resolves) is what makes the pair a trap: reading this section and concluding "the hang is the daemon's
loud refusal, already accounted for" would have explained away a desktop bug that had nothing to do with
the daemon. The daemon's cost is a refusal by design; the desktop's was a wrong reply address, and it is
the one the next block records.

**The addressing rule — a Subagent's board call was answered at its PARENT's handle until ADR 0117.**
The engine's pump re-keys a child's frames to the **parent's** session id before handing them to the
desktop, correctly, because a child's UI renders in the parent's scope — that id is the frame's
**delivery address** (`CONTEXT.md`). The desktop's arm used that same id as the address to
**reply to** (it was the `TaskRequest` arm then and it is the `HostToolCall` arm now — the rule
survived the frame rename verbatim), so `handle_for(parent_id)` HIT, handed back the parent's `WorkerHandle`, the parent's
per-Worker pending map had no such `request_id` and ignored the frame exactly as its contract requires,
and the child stayed parked on a `oneshot` with no timeout while the Subagent **Dead bound** is disarmed
for as long as a `tool_call_id` is outstanding — 255m55s of it for one `get_artifact`. The rule ADR 0117
settles is the one `CONTEXT.md` now names with two terms: **delivery address** (the scope a frame renders
in — legal for transcripts, gates and money, never a reply address) and **origin address** (the id the
emitting loop stamps on its own frame, the only legal reply address for a request/answer pair). The arm
now answers at `task_reply_target(delivery_id, is_subagent, origin)`, which returns the frame's **origin**
id and, for a child frame carrying no origin, `None` — unroutable, with an always-on
`diagnostics::record` line naming the `request_id` — rather than falling back to the delivery id. That
wire field is the engine's and it is still there: `sessionId` sat on `Outbound::TaskRequest` when this
was measured (**`fulcrum-harness` 0.6.0** / tag **`v0.6.0`**; fulcrum PR #36 added the field, PR #37
released it) and it sits on `Outbound::HostToolCall` now, because ADR 0102's F2 shipped the generic pair
with the origin field present from the first commit — the desktop's own grounding recorded that a frame
without it would have resurrected this exact hang. The 0.8.0 crate's `protocol.rs` says it out loud on
the field: an answer `MUST be addressed by THIS field and NEVER by` the delivery id.
The two unit pins are
`a_subagents_host_tool_call_is_answered_at_its_origin_and_not_its_delivery_id`
and `a_subagent_frame_with_no_origin_is_never_routed_to_the_delivery_id`, and the end-to-end pin is
`a_subagents_task_request_is_answered_in_the_child_and_not_the_parent` — **the last one keeps the old
frame word in its NAME** (re-measured 2026-11-25: it is the only surviving test of the four that still
does, the other three being renamed with the frame), so grep for it by the tail of the name, not by
`host_tool`.

**The 30 s Supervisor-side deadline is a backstop, not the fix — and it must never be sold as one.**
`TASK_BOARD_CALL_TIMEOUT` (30 s) wraps every board verb through `with_board_deadline`, mapping expiry to
`HostToolError::Io` with the sentence the Worker shows the model byte-for-byte. **Amended 2026-11-25 —
both of this sentence's locations moved with D1:** the `const`, `spawn_board` and `with_board_deadline`
are now in `src-tauri/src/agent/host_tools/exec/mod.rs`, not `router.rs`, they answer the desktop's OWN
`HostToolError` rather than the crate's `TaskStoreError` (which F3 deleted), and the `String` half of
`Inbound::HostToolResponse` carries that `Display` sentence verbatim — the crate can no longer name a
host tool's failure KIND, so the desktop owns the wording outright, which is exactly why the sentences
are pinned here and in `agent/host_tools/tests/verbs.rs` rather than by a crate-side test. Its scope
claim is unchanged and it is unchanged in one direction only: ITS SCOPE IS THE BOARD
VERB ITSELF and nothing else, and the arm's own comment is explicit that a bound on the call and a record
on a miss are "two different mechanisms, not one" — the deadline does NOT share the scope of the arm's
four `diagnostics::record` sites (see the next sentences, which are about those sites and not about this
bound). The honest claim about the sites is the arm's comment's, quoted
verbatim: **every path below that fails to answer** records an always-on `diagnostics` line — the
unroutable child frame, the missing `WorkerManager`, the `handle_for` miss, and a
`send_inbound_frame` `Err`. Two modes
the research doc enumerates stay **silent**, and no `record` site covers them: a panic inside the
spawned answering task (the `JoinHandle` is dropped and tokio swallows it) and a `tokio::spawn` on a
shutting-down runtime (the task never runs). And the deadline does NOT cover them either — it is armed
INSIDE the spawned future (`tokio::spawn` → `host_tools::run` → `spawn_board` → `with_board_deadline`), so
a task that panics, or that never runs at all, never reaches it. Those two modes are therefore covered
by NEITHER mechanism, and the Dead bound does not rescue them either: it is disarmed while a
`tool_call_id` is outstanding, which is exactly the state of a child parked on one. They are the
residual, and they are why the non-goal this section sits under still stands. The counterfactual this
bound actually supports is NARROWER than the one it was first sold on. It turns an UNBOUNDED hang into
a thirty-second confident error for a **wedged `Db`** — the one mode where the verb itself is what is
stuck, and therefore the only mode where the timeout is the thing that answers. Against the misroute it
fires **not at all**, and that is precisely why it **leaves the misroute live** rather than softening
it — which is what ADR 0117 rejects as "the fix": masking, not curing. A misroute IS a downstream
delivery failure: the verb runs and answers, and the answer then goes to the wrong Worker. So it
belongs with the DOWNSTREAM paths and not with the wedge — where the verb completes and the failure is
DOWNSTREAM (the misroute, an unwired `OnceLock`, a `Lagged` ring drop, a stdin `break`) the deadline
never fires at all, because the call it wraps finished — and the research doc measured the exact failing
`get_artifact` at **0.00 s**, so for the misroute the margin is not close. Had it fired, the `Err` it
composed would have travelled to that same wrong handle and been dropped there, a Worker ignoring an
answer whose `request_id` it does not hold (the crate pins that behaviour as deliberate), so even a fired
bound of this shape masks, it does not route. The other three DOWNSTREAM paths are made visible by the
`record` sites (the `OnceLock` and the `send` `Err`) or by the ring's own logging, not by this bound.
**The misroute is made visible by NEITHER** — that is the finding, and it is why the addressing block
above calls the misroute a silent misdelivery with no refusal anywhere on the wire: a wrong-but-successful
send is not a miss, so no `record` site is on that path (the four cover an unroutable frame, a missing
`WorkerManager`, a `handle_for` miss and a send `Err`, and the misroute is none of them — the handle HIT
and the send returned `Ok`). And the four-hour hang this seam is named for ended on something OTHER than a
bound — the crate names settle, process exit or cancel as the only ways such a drive ends, and the research
doc reads 255m55s as a human pressing Stop, which is what a bound that never fires predicts. Three edges
of it are worth knowing before relying on it: the work is NOT cancellable (a `spawn_blocking` closure
keeps the `conn` mutex until SQLite returns), so a model retry during a wedge hits the same deadline and
you see a burst of identical timeouts rather than one; **the same non-cancellability means a call the
model was told had timed out may still COMMIT after the error was returned**, and `create_task` is the
one verb where that is visible, because it mints a fresh
`format!("tsk_{}", uuid::Uuid::new_v4())` per call — a retry after a timed-out-but-committed create
lands a **duplicate card** (`write_artifact` upserts on `ON CONFLICT(task_id, key)` and
`edit_task`/`move_task` are last-writer-wins, so a retry of those is safe); and 30 s is evidence-led —
the same value this repo chose for the naming backstop (`NAME_REQUEST_TIMEOUT`, `session/naming.rs`)
and the value the render path runs on END TO END: the engine's `exec_fetch_content` asks for a render
with `requester.request_render(url, 30_000)` (`fulcrum-harness` 0.6.0 `web/tools.rs`),
`WorkerCore::request_render` stamps that number onto the frame as `"timeoutMs"` (`worker/core.rs`), and
the desktop reads it back with an identical `30_000` fallback for a frame that omits it
(`unwrap_or(30_000)`, `session/router.rs`) — so the fallback and the value actually sent are the same
number, and 30 s is 6× the SQLite `busy_timeout` (5 000 ms, `storage/db/mod.rs`), so it cannot fire on
a healthy board read. Do not reach for a smaller number; it collides with `busy_timeout` and turns an
ordinary lock meeting into a model-visible error.

**The assertion this seam's own test does NOT make, and the trap in it.** This is the finding the next
reader will otherwise re-make, so it is stated plainly. **The artifact row is not a discriminating
assertion for a board misroute.** The router arm runs the verb on the `Db` (`host_tools::run`) **before** it
decides where the answer goes (`handle_for(&reply_target)`), so a misroute **still writes the artifact
row** — the write happens, the poll for it succeeds, and the test that asserts it passes on the broken
code. Only the **tool row**, and the child's turn resolving at all, can see a misroute. This is not
inference, it is what the mutation produced: with `task_reply_target` forced to hand back the delivery id
— the pre-ADR-0117 behaviour, a one-line change — the `spec` row still landed, `wait_for_artifact` still
passed, and `a_subagents_task_request_is_answered_in_the_child_and_not_the_parent` failed instead with:

> no `role: tool` row for `call_child_write` — the tool call never resolved.

The card's own done-when named the artifact round trip as the proof of this seam, and that was **weaker
than assumed** — a test built on it would have passed both before and after the fix, which is to say it
would have been worthless while looking like coverage. The artifact assertion is not wrong (it reddens if
the arm is dropped, or answers a wrong DTO shape); it is **not the addressing assertion**, and the
addressing is pinned by exactly TWO things: the child's own `role: tool` row for `call_child_write`, and
the child closing `completed` rather than **never closing at all**. The Dead bound cannot rescue
that parked child and therefore cannot discriminate it either — it is disarmed for as long as a
`tool_call_id` is outstanding, which is exactly the state a parked board call holds (the paragraph
above, and `subagent-sessions.md` on the same rule), so NO BOUND ever ends that drive and no status is
ever reported on one — the drive stays endable only on settle, process exit or cancel, which is how the
observed 255m55s hang actually ended; the hang is the proof, being roughly 8.5× the crate's 30-minute
`DEFAULT_SUBAGENT_DEAD_BOUND`. What the close assertion sees is the ABSENCE of a close — and it is the
SECOND failure on that path, not the first: the child's `role: tool` row poll is the earlier one (a
two-stage bound — `wait_for_rows` up to 30 s, then `wait_for_tool_row` up to 30 s more, which is the
~60 s the mutation above is measured to redden in), and the test's 90 s
`subagent-closed` await is the later one, the assertion that sees the DRIVE never ending rather than
the tool call never resolving. The test ALSO asserts a
parent-side negative (`call_child_write` appears NOWHERE in the parent's transcript) and that one is
**non-discriminating** — it passes on the broken code, measured rather than reasoned: with
`task_reply_target` forced to the delivery id the predicate still held over the parent's persisted rows
(`parent-row-count=3`, `parent-negative-predicate-holds=true`). Under the misroute the frame reached the
parent's stdin, where `WorkerCore` drops an unmatched `request_id` and persists nothing, and
`TranscriptPersister` keys every write off the frame's own `session_id` and never off the delivery id,
so no child frame could land a row in the parent's transcript either way. It is kept as a cheap
invariant, not counted as a tooth. The general shape,
for a seam where a side effect and a delivery decision sit in that order: **assert on the delivery, not on
the effect** — an effect that precedes the routing cannot discriminate the routing.

**Three second-order truths, each measured, because each reads like it should be false.**

1. **A model `move_task` never fires a compaction and never runs a launch.** `grep -rn "on_enter =="
   src-tauri/src src` returns **exactly one** hit, and it is `commands/tasks.rs`'s `"compact"` arm —
   the human drag. The `HostToolCall` router arm names no `SessionManager` at all, and the executor
   answers `note: None` for every move (`src-tauri/src/agent/host_tools/exec/board.rs`, re-measured 2026-11-25 — one
   `note: None` and it is the move arm's). This is ADR 0092's rule (storage cannot name the
   `SessionManager`) rather than an oversight, but the consequence is worth saying plainly: **a
   model can move a card into a `compact` column and nothing compacts.** The two verbs disagree
   about what a move means, and only the human's drag is the full verb. **Amended 2026-11-23 — still
   true, and no longer the whole story about what the arm is.** "Names no `SessionManager`" describes
   what the arm does NOT do; it says nothing about what it DOES do with the identity it is handed, and
   that is where ADR 0117's defect lived. The arm has since grown a reply-addressing decision
   (`task_reply_target`) and an always-on `diagnostics::record` on **every path below that fails to
   answer** — the arm's own comment's words, and FOUR sites (the two silent modes the addressing block
   above names live
   inside the spawned task, not in the arm's decision tree), so
   it is no longer a thin dispatch worth reasoning about from its omissions alone — read the addressing
   block above rather than inferring the arm's shape from this item.
2. **The seam bypasses nothing that matters, and the title rule was the last thing it
   bypassed.** This item used to claim that the seam bypassed the command layer's refusals and
   named the artifact key grammar as the sharp one. Both halves are false now and the sentence was
   rewritten rather than deleted, the way §2's opener and §5's reversal were. **The artifact half
   closed at `2814d561`** ("D2 fix: enforce key grammar + 256 KB cap in storage backstop (was
   bypassed)"): `Db::write_artifact` owns `MAX_ARTIFACT_MARKDOWN_BYTES` and
   `artifact_key_is_well_formed` and runs both refusals BEFORE the lock, so they hold on both doors
   and **the key grammar IS enforced at storage** — ADR 0100 calls it load-bearing because a key is
   interpolated into the `<task>` launch block, and ADR 0100's amendment now records where the rule
   lives. **This item's own supporting census was false and is corrected here** — it claimed nothing
   in the tree pushes a bad key or an oversize markdown through the seam and that every
   `TaskCall::WriteArtifact` in the tests uses `"spec"`, while a host-tool call through
   `agent/host_tools/tests/verbs.rs`'s
   `an_illegal_artifact_key_and_an_oversized_markdown_are_refused_and_write_nothing` does exactly
   that (`My Spec` and the `[a-z0-9][a-z0-9-]{0,39}` grammar quoted back at the model), and the
   command door keeps its own `an_oversized_markdown_is_refused_naming_limit_and_size` beside it.
   **Amended 2026-11-25 — the two test names this sentence carried were DELETED by D1** (they were
   `run_task_call_refuses_a_bad_artifact_key_and_an_oversized_markdown` in `router.rs` and
   `the_task_store_refuses_a_key_outside_the_grammar_and_writes_nothing` in `fulcrum_seams.rs`, and
   the `TaskCall::WriteArtifact` variant they constructed no longer exists either); the CLAIM they
   carried is still true and is now pinned on the host-tool side, which is the door the sentence
   meant. **The title half closed on
   this branch**: a neutral crate-root leaf module owns `clean_title`, the inherent `Db::create_task`
   / `Db::edit_task` clean-and-refuse before the lock, and `BoardError::EmptyTitle` maps
   variant-to-variant onto `TasksError::EmptyTitle` and onto `HostToolError::Invalid` (the crate's
   `TaskStoreError::Invalid` this sentence used to name is deleted) — one sentence,
   both doors, `require_title` left as a refusal-only pre-flight (ADR 0101's amendment records that
   shape). **The constraint a future reader will get wrong is that `clean_title` is NOT idempotent** —
   `  " Foo "  ` cleans to ` Foo ` once and to `Foo` twice, the trim running before the quote strip
   (pi's chain order) — so exactly one layer may clean and it is storage, pinned by
   `a_title_is_cleaned_once_not_twice`, and a naive `trim().is_empty()` has the **wrong refusal set**:
   it is `false` for `""` and `''` as two-character strings, the two cases
   `require_title_cleans_like_the_session_namer_and_refuses_an_empty_one` names as the reachable ones.
   What stays open is what is NOT argument validation — items 1 and 3 beside this one, `list_board`
   not seeding the stages `get_board` seeds, and `Clear` on `title` staying in the command layer
   because the host-tool edit arm maps `None → FieldPatch::Keep` and no wire value a model can send
   expresses a clear.
3. **"A card the model writes is invisible until the board is remounted." — CLOSED, and the
   headline is kept because it is the claim this item used to make in the present tense.** That
   sentence is now a QUOTATION, not a finding: it became false and the item was amended in place
   rather than deleted, the way §2's opener and items 1 and 2 before it were. **What closed it:**
   `hooks/useTaskBoardAutoRefresh` re-reads a Space's board on **two** triggers through ONE
   per-Space debounce — the **board-write tick** (`store/boardWriteSignal`, raised from the
   post-`apply` observer `App.tsx` hands the batcher when a board verb's TERMINAL frame lands, so
   the repaint is MID-TURN) and the **fall of the in-turn count** (the renderer's own settle,
   widened from "the whole map falls" to ANY decrease) — and it reads through `store/tasks.ts`'s
   `refresh`, the silent half that writes no `loading`. It is mounted by the two surfaces that
   show a board (`TasksBoard`, `WorkflowsCanvas`). Each leg has its own pin: the SETTLE leg
   (`beginTurn` + `turnCompleted`, no remount) is `TasksBoardAutoRefresh.test.tsx`'s
   `a card the model writes appears WITHOUT a remount`; the TICK leg — a board write that repaints
   while two other turns are still open, so no count has fallen — is that file's
   `a board write repaints MID-TURN, while another turn is still open`, and the frame-pair-to-read
   leg is pinned end to end by `App.boardWrite.test.tsx`'s
   `the frame pair on the live seam re-reads the MOUNTED board (the card's done-when, end to end)`.
   The decision, the shape it took and the three it refused are **ADR 0134**.

   **The residuals, each with its mechanism — all six accepted, none of them overlooked.**
   (Six as of the 2026-12-05 review sitting, which ADDED one: the Mail Session below. That sitting
   also added the Task Assistant fallback to `spaceOfWriter`, which is why the sidecar is no longer
   on this list — the board's own assistant now repaints its own board.)

   - **A write into a Space other than the writing Session's own.** `create_task` takes
     `space_path` as a **model-supplied parameter** (`agent/host_tools/specs.rs`, whose
     `create_task` spec reads `"required": ["space_path", "title"]`), while the trigger resolves
     the Space from the **writing Session's** own record — `boardWriteSignal`'s `spaceOfWriter`
     reads `sessionFieldOf(…, sessionId, "cwd")` first and the Task Assistant sidecar maps
     second (see its header), and neither names a destination the model chose. A Session in
     `/w/alpha` that writes into `/w/beta`
     therefore raises `/w/alpha`'s tick, and an open `/w/beta` board does not repaint. This is the
     direct price of the name-only decision: the real destination `spacePath` IS in the result's
     `TaskRow`, and reading `details` is declined (below, and ADR 0134's second rejected
     alternative), so the trigger cannot see it. Accepted, not missed.
   - **A write from a Session whose `inTurn` was never set, and any write whose frames never reach
     the batcher's observer.** The observer is the statement AFTER `apply`, so a batch whose
     `apply` throws drops its frames, and a frame still pending when the page goes away never
     arrives — both documented in `lib/batchSessionUpdates.ts` as left unfixed **ON PURPOSE**, and
     neither is made worse by this branch. The settle edge is the fallback for all three, so what
     these cost is **latency, never a permanently stale board**. The parked-id bound
     (`MAX_PARKED_CALLS`, evict-oldest) rides the same fallback: losing one parked id is one
     latency slip, not a lost write.
   - **A board write made from inside a `codemode` script raises NOTHING at all** — not even for
     the wrong Space. Host entries carry `ScriptAccess::Allowed`, so a script's nested
     `tools.create_task(…)` does resolve (`agent/host_tools/mod.rs`, the script-access section of
     the header; the crate's own table is what gives the seven that value). But the engine's live
     emitter for a nested call — pinned `fulcrum-harness` 0.12.1, `harness/loop/codemode.rs`'s
     `emit_live`, lines 1157-1168 of that immutable crate extract — emits
     `tool_execution_update` for the **parent** call id with the title `"codemode"`, and there is
     no nested `tool_call` frame for the child verb at all. `"codemode"` is not a board verb, so
     nothing parks, and the parent's terminal frame matches no parked id. This is strictly worse
     than the wrong-Space case above: there, a tick fires for the wrong Space; here, none fires.
     The settle edge is the ONLY repaint for a script-driven board write.
   - **A board write by a Subagent raises NOTHING at all** — the same effect as the `codemode`
     case just above, for a DIFFERENT cause, and worse than the cross-Space case, which at least
     raises the wrong Space. A child IS advertised the board verbs: `agent/session/mod.rs`
     states that `subagent_flow` inherits the
     parent's `host_tools` explicitly on a child's envelope, "which is what lets a CHILD be
     advertised a board verb". And its writes DO commit — `create_task`, `edit_task`, `move_task`
     and `write_artifact` take their card from `params` and refuse nobody (`exec/mod.rs`'s
     dispatch threads the frame identity into `mark_done` alone, and `exec/session.rs` is the ONE
     refusal: `mark_done` answers `HostToolError::Invalid` for `is_subagent`). What fails is SPACE
     RESOLUTION. The frame payload names the **child**: the engine stamps
     `"sessionId": self.session_id` in the child's own loop (the pinned crate's
     `harness/loop/emit.rs`, where `self.session_id` is the child's), and `agent/session/router.rs`
     emits that payload VERBATIM to the `TauriSink`; the pump's subagent `delivery_id`
     re-targeting rewrites the ROUTER's argument, not the payload. The frontend then cannot resolve
     a child id at all: `lib/sessionLookup.ts`'s `sessionFieldOf` walks only `sessions` /
     `historySessions` / `archivedSessions`, and `storage/db/sessions.rs`'s `list_sessions` filters
     **`WHERE is_subagent = 0`** in BOTH arms — that filter is the mechanism, a child row is never
     in any list the walk can reach. `store/subagents.ts`'s `SubagentEntry` carries
     `parentSessionId` but **no `cwd`** (`grep -c cwd src/store/subagents.ts` gives **0**), and
     `store/boardWriteSignal.ts` reads `useSessions` and `useTaskAssistant` and never
     `useSubagents`
     (`grep -c "useSubagents" src/store/boardWriteSignal.ts` gives **0**). So `parked` records
     `null` and the terminal frame is the documented silent no-op — nothing raises, for the child's
     own Space or anybody else's. `parentSessionId` IS available on `SubagentEntry` and is
     deliberately NOT consulted here: resolving a child's write through its parent's row is a
     behaviour change and is OUT OF SCOPE for this branch, which is TypeScript-prose-only at this
     point. The settle edge is the only repaint for a Subagent's board write.
   - **A board write by a Mail Session raises NOTHING at all** — the same effect as the two
     cases above, and the residual the Task Assistant fallback DELIBERATELY did not close. A Mail
     Session's id is filtered out of the walk exactly as a sidecar's is, so the walk is silent
     for it too; what differs is the fallback. The Task Assistant got one because
     `store/taskAssistant.ts` keys its sessions **by Space**
     (`activeSessionBySpace` / `sessionsBySpace`, whose `TaskAssistantSessionRecord.spacePath`
     names the owner directly). `store/mail.ts` and `store/mailAi.ts` hold no per-Space map at
     all — `activeMailSessionId` is a single id — and a Mail Session's `cwd` is
     `mail_service.mail_workspace_dir()`, a directory that is not a Space, so reading it would
     raise a tick for a path no board can ever be showing. The board a Mail Session writes is
     named only by the model-supplied `space_path` in the result payload this item declines to
     read, so a third lookup here is the same declined trade as the cross-Space residual above.
     The settle edge is the only repaint for a Mail Session's board write.
   - **The board is unmounted**, which is deliberate and is the cost side of ADR 0090: `get_board`
     **writes** (the lazy stage seeding §5 records), so an unmounted board fires zero reads and the
     next mount reads fresh. `raiseBoardWrite` returns immediately when nothing is subscribed, so a
     closed board does zero tick work either.

   **Two counts this item carried were FALSE and are corrected here, with the instrument beside
   each rather than a number to carry forward.** (i) `load`'s call sites: this item said *exactly
   one* and §7 repeated it; `grep -rn "\.load(\|void load(" src --include=*.ts --include=*.tsx |
   grep -v "\.test\."` gives **three** production sites — `TasksBoard`'s mount effect,
   `WorkflowsCanvas`'s mount effect, and `store/workflows.ts` — and the silent sibling has its own
   three: `grep -rn "useTasks.getState().refresh(" src --include=*.ts --include=*.tsx | grep -v
   "\.test\."` gives `useTaskBoardAutoRefresh`, `SpacesList` and `store/mailLinks.ts`. (ii) The
   frozen producer tuple: this item said it "grew from 35 to 39 names for exactly those four".
   That was true of the wave that added the four and it has since moved — `grep -n
   "PRODUCER_KEYS.length).toBe" src/lib/toolDetailsRegistry.test.ts` gives
   `expect(PRODUCER_KEYS.length).toBe(40)`, `advanceAdvice` being the name that arrived after
   those four. **Re-run those two commands; do not carry either figure.**

   **What did NOT move: the board-write signal subscribes to no tool result, and now the reason
   is the point.** Scoped the way it has to be — the SIGNAL reads no result, and that is not the
   same claim as "nothing in the app reads one". `App.tsx`'s same batched callback also calls
   `store/taskLaunch`'s `consumeAdvanceAdvice`, and `store/advanceAdvice.ts`'s `readAdvanceAdvice`
   reads `rawOutput.details.advanceAdvice` off a `mark_done` settle frame — a tool result, on this
   very seam, for a different job (it launches the next link of a chain; it never repaints a board),
   and it predates this branch. What declined here is reading a result **to paint the board**. The
   sharpening a reader will otherwise collapse: the board subscribes to a **tool NAME**, never to a
   result. The four `details` names the registry tracks for the board verbs (`board`, `task`,
   `moveOutcome`, `artifactMeta` — `board` comes from `list_board`, which is a READ and is not in
   `BOARD_WRITE_TOOLS`, and the fifth write verb `mark_done` emits the fifth name `advanceAdvice`)
   are still registered and still have **no structural consumer**, and the
   registry says so out loud — `artifactMeta`'s row reads "D2 deliberately ships NO reader: the
   artifact chip list comes from the board's `artifactKeys`, not from a tool result", `board`'s
   reads "the board UI renders `get_board`, never a tool result, so the rows are dumped as opaque
   text", and `task`'s records that its producer key is "unread and NOT spanning" because the
   reader union's `task` is a subagent field with the same spelling. The header reads its facts
   from RAW INPUT, not from `details`. And reading them would be WRONG, not merely unbuilt:
   `details.task` is a storage `TaskRow` — `agent/host_tools/tests/shape.rs`'s
   `a_write_answer_reports_the_row_without_artifact_keys` pins that absence as the write answer's
   shape — while the board renders `TaskCardView`, which WRAPS a row and adds `sessions`,
   `costUsd`, `artifactKeys`, `ready`, `readySessions` (the six keys
   `the_task_card_view_wire_keys_are_frozen` pins). A reader painted from a result would be
   decoding a shape that is not the thing on screen, per verb; the name is the only fact present
   on the frame, stable across verbs, and already the authority for "this changes what `get_board`
   returns". So the wire vocabulary is live by decision, the repaint is driven by the name, and §6
   records what the unread payloads still cost.

   This item is prose: **no test reads `docs/`** (`grep -rn "readFileSync(\"docs" src --include=*.test.*`
   gives nothing — the tests that name a `docs/` path name it in a COMMENT), so the commands printed
   above ARE the instrument for every figure in it, and the test names are cited as things a reader can
   run rather than as evidence this file can check.

   **Re-measured 2026-12-05 at the tip of this run** for the review pass that
   added the Subagent residual above and scoped the result paragraph below. The instruments, each
   re-run at THIS tree — `grep -n "is_subagent = 0" src-tauri/src/storage/db/sessions.rs` gives **6**
   and both `list_sessions` arms interpolate it, `grep -c cwd src/store/subagents.ts` gives **0**,
   `grep -c "useSubagents" src/store/boardWriteSignal.ts` gives **0**, `grep -rn "mark_done"
   src-tauri/src/agent/host_tools/exec/mod.rs` shows the frame identity threaded into that verb alone,
   `grep -c "mockedListen).toHaveBeenCalledWith" src/lib/tauri.test.ts` gives **2** (against the **16**
   `listen*` wrappers `grep -c "^export \(async \)\?function listen" src/lib/tauri/events.ts` counts
   there — which is what ADR 0134's Consequences bullet now says instead of "each wrapper"), and
   `grep -rn "to_details(" src-tauri/src/agent/host_tools/exec/ | grep -v tests` gives the **five**
   board-family names on **four** write shapes (`board` from the read `list_board`, `task` from the
   `row_result` helper `create_task` and `edit_task` share). The run totals in the front-matter clause
   were refuted by this tree and are corrected there — two test commits landed AFTER the commit that
   wrote them.

The static-`Vec` constraint ADR 0090 predicted is still exactly what shaped this: a stage slug and
an artifact key are free-form strings validated at the executor/storage boundary, never
JSON-Schema enums. And the per-session **Checklist** is still `manage_todo_list` (ADR 0093) — a
task tool and the checklist are two different surfaces. Script reach is unchanged by ADR 0102 and
its owner moved: `EXCLUDED_FROM_SCRIPT`'s six hard-coded names are now
`ScriptAccess::Excluded` entries in the crate's `LOOP_INTERNAL_SCRIPT` table (re-measured in the
published 0.8.0: `ask`, `sudo_exec`, `manage_todo_list` as `"interactive"` and `subagent`,
`list_agents`, `codemode` as `"recursive"` — still **6**, and `dispatch_subagent` still deliberately
absent because it is an alias), while a host entry carries its own `ScriptAccess` and the seven board
verbs carry `Allowed`. So all seven remain reachable from a `codemode` script — a nested
`tools.create_task(…)` resolves through the engine's registry, which is where the composed set lives —
which is the batch case ADR 0092 bought the `execute_tool` arms for and ADR 0102 §2.4 refused to lose.


## 3. `on_enter: "fresh"` is stored and returned but nothing acts on it

**AMENDED 2026-11-11, not closed.** Issue #179 §10 and ADR 0098 both ruled this section stays TRUE
and gains a pointer rather than a deletion, and it does stay true. What landed beside it is a
DIFFERENT mechanism, and confusing the two is now the likelier error.

`stages.on_enter` is a three-valued string (`none` / `compact` / `fresh`), deliberately a
string union and not a Rust enum so a Space can be retuned without a schema change. `compact`
is implemented — `move_task` reads the destination's value inside its own lock and reports a
`boostNote`. **`fresh` is still inert**: the value round-trips to the frontend and nothing
schedules a new Session for it. Measured at this HEAD, `grep -rn "on_enter ==" src-tauri/src src`
returns **exactly one** hit and it is the `"compact"` arm in `commands/tasks.rs` — there is no
`fresh` arm anywhere, and the crate never learns the word — `move_task_names_the_stage_and_note_but_not_on_enter`
refuses to narrate `on_enter` at all (it passes `"fresh"` through as opaque data) and
`move_outcome_stays_free_of_compaction` forbids `MoveOutcome` from even naming `compact`, `session`,
`launch` or `boost`. `fresh` is inert on BOTH sides of the seam.

**The pointer — `stages.on_enter_skill` is the thing that actually starts a Session with a Skill.**
ADR 0098 added it as a SECOND column beside `on_enter`, not a widened `on_enter`, and it is live
end to end: the column exists in `storage/db.rs` (`STAGE_COLUMNS` is 7 entries, `StageRow` carries
`on_enter_skill`, `set_stage_skill` writes it, the migration backfills `research` alone — the
`discuss` backfill went out with the retired Stage, ADR 0107),
and the **workflow settings panel** edits it through a Skill `Select` (`Skill for <slug>` — ADR 0120 moved
this off the deleted dialog's row and onto the panel, the field and the write unchanged), and
`taskPrompt.ts`'s `headOfMode` appends a bare
`$`-prefixed Skill token to the launch head. So the sentence "this column starts a Session that
loads `research`" is now carried entirely by `on_enter_skill`, and `on_enter` carries none of it.

The two fields are ORTHOGONAL, which is why `fresh` was left in place rather than folded in: a
Stage can be `compact` AND carry a Skill. ADR 0098's reason for the split is the render site —
`on_enter`'s value is printed RAW as the column-header chip, so a composite `fresh:research` would
print as a label. Whether to drop `fresh` from the value union is an unmade decision, and removing
a legal value from a stored union is a migration for no gain.

**Two sharpenings this HEAD adds, both measured.**

- **The chip is worse than silent, it advertises, and the chip that was supposed to contradict it
  was never built.** `TasksBoard.tsx` renders the column's `onEnter` raw with the tooltip
  `Entering this stage runs: fresh`. That sentence is false for `fresh`. #179 §7.3 asked for
  `on_enter_skill` to be "rendered the same way (a chip naming the Skill)" in that same header, and
  it is not — `onEnterSkill` appears in `TasksBoard.tsx` only in the launch-destination object and
  the catalog gate, never in the column header, so nothing on the column contradicts the `fresh`
  chip. A `fresh` column does not merely behave like `none`, it claims to run something. §7.3 chose
  the raw render deliberately ("`fresh` continues to advertise itself inertly — consistent with
  §2"), and now that §2 has flipped, that consistency argument no longer holds.
- **Nothing in the app can even SET the value.** `grep -rn "UPDATE stages SET on_enter = "
  src-tauri/src` returns **two** hits and both are inside `storage/db/tests/` pinning the
  `compact` boost (`tests/stage_lifecycle.rs` and `tests/tasks.rs` — the files this bullet used
  to name, `storage/db/tests/mod.rs` and `storage/db/tests/stages.rs`, were both retired by a
  subject split, the first by ADR 0113's mirror and the second by the ADR 0112-forced split of
  the Stage test child, so the count held and the paths did not); no `#[tauri::command]` takes
  `on_enter` as an argument, `create_stage`'s
  `INSERT` lists `on_enter_skill` and not `on_enter`, and neither the `StageEditor` dialog (a name
  kept here because it is what held the field until ADR 0120 deleted it — `src/components/StageEditor.tsx`
  no longer exists; the stage fields live in `workflows/NodeSettingsBody.tsx`, rendered by
  `NodeSettingsPanel.tsx`) nor the
**workflow settings panel** that ADR 0120 replaces it with has any `onEnter` affordance
  at all. The DDL's `DEFAULT 'none'` is therefore the only writer in the shipped app. A `fresh`
  column exists only in a database someone edited by hand — which is why this gap has stayed
  harmless, and why the honest framing is "unimplementable from the UI" rather than "unimplemented".
  (Re-checked 2026-12-01: the panel's only `on_enter` mention is a comment about why a relocation
  must not call `moveTask` per card, and `grep -rn "on_enter" src-tauri/src/commands/tasks.rs` shows
  the word only ever READ — `move_task` reporting the destination's value — never taken as an
  argument. The gap stands.)

  **Amended 2026-11-24 — still exactly true, and no longer merely harmless: it is now load-bearing.**
  The auto-advance chain (ADR 0119 §6) was offered a `Db::move_task` bypass on the stated grounds that
  it would skip the destination's `on_enter` boost, and the refusal rests on this bullet: with no
  production writer, **there is no boost for anyone to skip**, so the bypass would have bought nothing
  and cost a third meaning of "a move" beside §2 item 1's two. The same fact that made this gap inert
  is the reason the chain could take the full verb for free. A future reader who adds a writer for
  `on_enter` therefore does not merely implement `fresh` — they change what the auto-advance chain
  does on every hop, and ADR 0119 §6 has to be re-read at that moment.


## 4. Within-column position persists but is never read back into a stable order guarantee

`reorder_tasks` writes `sort_order` in one transaction, scoped so an id from another stage or
another Space is refused rather than silently relocated. Two edges are accepted:

- **`sort_order` is per-Space, not per-stage.** The verb writes positions only for the ids it
  was given and does not renumber across stages, so a card's stored position is only meaningful
  relative to its own column. That matches how `create_task` assigns it and how the board reads
  it, but it means the column is not globally dense.
- `edit_task` deliberately cannot write `sort_order` at all. That is not an oversight —
  `edit_task` stamps `updated_at` unconditionally and returns one row, so routing a reorder
  through it would move the last-edited clock on cards nobody edited and could half-succeed
  across N calls. `reorder_tasks` exists precisely to avoid that. Do not "simplify" the two
  verbs back into one.

## 5. `create_task` seeds stages too, which is wider than the spec's laziness

Spec §3 puts the default stages in `get_board`. A1 also seeds them in `create_task`,
because a card cannot live in a Space with no columns and `start_task_session` is reachable
without the board ever being opened. Seeding runs under the caller's already-held connection
guard — taking a second lock there is the interleave ADR 0090 forbids. Per-Space laziness is
still pinned (`seeding_one_space_leaves_another_space_unseeded`). This is a deliberate widening
of the spec's letter, recorded so a future reader does not file it as a bug.

**Amended 2026-11-11 — the seed is SIX, not five.** `DEFAULT_STAGES` is now a
`[(&str, &str, Option<&str>); 6]` of `(slug, label, on_enter_skill)` and the order is
backlog / **discuss** / research / approved / doing / done, with `discuss` sitting BEFORE
`research` and carrying `Some("discuss")` (ADR 0098, #179 §3.1). `get_board_seeds_the_six_default_stages_once`
pins the count (since RENAMED — see the 2026-11-13 amendment below; the name is left here because
it is what the six-stage state was pinned by) and `on_enter` stays OUT of the tuple so the DDL's
`DEFAULT 'none'` remains the
single source of that value. The part of this section that is still the gap is the SHAPE, not the
number — a lazy seed that also runs from a write verb is wider than the spec, and the sixth entry
made it worse in a new way: **the lazy seed still cannot fix an existing Space**, because
`seed_default_stages`'s count check only fires at ZERO rows and every pre-#179 install has five.
That is why the Skills arrive through a one-time migration backfill rather than through the seed,
and why the backfill hardcodes a Skill name in Rust — ADR 0098 accepts
that as the smaller evil ("a one-time migration ages out, a live switch keeps asserting"; ADR 0107
falsifies that justification for the name it deleted, and keeps it for `research`, which resolves).
As of 2026-11-13 the backfill carries the `research` Skill ONLY — the `discuss` `UPDATE` and the
`discuss` row-insert were removed — so an upgraded database gains the column and the one Skill that
still exists and NO `discuss` row. A
future reader who touches `DEFAULT_STAGES` and expects the seed to heal an old board is the reader
this paragraph exists for.

**Amended 2026-11-13 — the seed is FIVE again, and this reverses the amendment directly above.**
(This is the drop-seeded-discuss-stage run; the §7 amendment carries the same date and is unrelated.)
The `discuss` **Skill** was deleted from disk and merged into `research` (`~/.agents/skills`
`38341e7`), and because ADR 0098 made a **Stage** row the sole authority for a launch, a Skill that
vanishes is a breaking change against every Stage that names it (ADR 0107, which supersedes 0098 on
exactly this point). So `DEFAULT_STAGES` is back to
`[(&str, &str, Option<&str>); 5]` — backlog / research / approved / doing / done, only `research`
carrying `Some("research")` — pinned by `get_board_seeds_the_five_default_stages_once`, with
`fresh_database_gets_the_three_new_columns_from_schema_and_seeds_five` pinning the fresh-DB shape
and `the_on_enter_skill_gate_backfills_research_and_inserts_no_discuss_row` pinning that the gate
backfills `research` and invents NO `discuss` row. The six-stage amendment above is kept rather
than edited away on purpose: this section has now been corrected in BOTH directions, and the record
of the first correction is what tells a reader the number is unstable rather than trustworthy.
What SURVIVES both amendments is the gap this section is actually about — the lazy seed still cannot
fix an existing Space — and it is now also the REASON legacy `discuss` columns persist: ADR 0107
declines to migrate them (they are user data, `gate()` can only latch on a missing COLUMN, and a
data-only gate would need a mechanism the repo does not have), so a pre-existing board keeps its
`discuss` column until someone deletes it in the **Stage editor**.

**Amended 2026-12-01 (ADR 0124) — the seed is SIX slugs again, and this is the THIRD amendment in
this one section and the SECOND time it reverses the amendment directly above it.** Read that before
the content: 2026-11-11 said six, 2026-11-13 reversed it to five, and this reverses the count again.
A reader who has been counting corrections since the first paragraph is not confused, they are
keeping up correctly — the section's number has genuinely moved three times in seven weeks, which is
the whole reason the amendments are kept rather than tidied into one "correct" figure.

**And this amendment reverses something bigger than the number: it reverses this section's own point.**
Both amendments above rest on the sentence *"the lazy seed still cannot fix an existing Space"*, and
that sentence is now FALSE for one row. `seed_default_stages` grows an `INSERT OR IGNORE` for the
**Archive stage** that runs **outside** its `count == 0` early return, so a Space that already had the
five defaults gains the sixth on its next board read — the first time the lazy seed has ever healed a
board. `stages` is keyed `PRIMARY KEY (space_path, slug)`, which is what makes that insert naturally
idempotent: no once-only flag, no marker column, no `gate()` migration, and a Space that already made
its own column named `archive` keeps its own row untouched.

**The half of this section that SURVIVES, unchanged and still the gap:** the shape objection stands —
`create_task` seeds too, which is wider than spec §3's laziness, because a card cannot live in a Space
with no columns and `start_task_session` is reachable without the board ever being opened. That
widening is untouched by ADR 0124 (the fixture insert rides the same call, so it fires from both
doors — `get_board` and `create_task` — which is what the two callers have always done). And the
*"cannot fix an existing Space"* mechanism still explains everything except the Archive: ADR 0107's
refusal to migrate a leftover `discuss` column rests on `gate()` being able to latch only on a missing
COLUMN, and that is still true — the Archive needed no latch precisely because it is a row the seed
guarantees forever, not a migration that runs once. So the surviving sentence is: **the lazy seed
heals exactly one row, the Archive fixture, and nothing else.**

**Two names the 2026-11-13 amendment cites are now dead, both re-measured 2026-12-01 — and both were
TRUE the day they were written.** `get_board_seeds_the_five_default_stages_once` and
`fresh_database_gets_the_three_new_columns_from_schema_and_seeds_five` both existed in the tree at
`c55f68cf` (2026-11-14), the commit that wrote this amendment; `git grep -c "fn
get_board_seeds_the_five_default_stages_once" c55f68cf -- src-tauri` and the same for the second name
each print **1**. They went stale by RENAME, not by invention:
`12854f94` (2026-11-24) renamed the second to
`fresh_database_gets_every_gated_column_from_schema_and_seeds_five`, and this change renamed both —
to `get_board_seeds_the_five_default_stages_plus_the_archive` and
`fresh_database_gets_every_gated_column_from_schema_and_seeds_six`. **Locate these by
`grep -rn "fn get_board_seeds\|fn fresh_database_gets" src-tauri/src`, never by a remembered string** —
the roster has moved under this section's prose twice in seven weeks and a quoted name is exactly the
thing that rots. (ADR 0124 records the second name as one that "no such test" exists for; that is true
of ITS spelling, `…_from_a_schema_and_seeds_five` — "from **a** schema" — which has never been in
`src-tauri/`, and false of the spelling this section and 0107 actually print. Either way the rule is
the same, and it is the rule `docs/agents/test-counts-and-splits.md` gives: name a test to grep for,
not a line or a memory.)

**What the six are, stated plainly for the next reader who touches this:** `DEFAULT_STAGES` is still
`[(&str, &str, Option<&str>); 5]` — backlog / research / approved / doing / done, `research` the only
Skill-bearing entry, `on_enter` still OUT of the tuple so the DDL's `DEFAULT 'none'` stays the single
source of that value. The sixth slug `archive` is seeded by a sibling function and is deliberately NOT
a sixth tuple entry: a tuple entry is inserted only at ZERO rows, so every existing Space would keep
living without the column, which is the failure ADR 0124 was written to prevent. **A future reader who
"corrects" the tuple to six re-breaks it.**

## 6. A card cannot show its state or attachments; Sessions and cost now can — was #174

The card anatomy (pill'd number, wrapping title, spec chip, artifact key chips, relative time, a
primary-next-step pill, a sessions chip) ships on `number` / `title` / `body` / `specPath` /
`updatedAt` plus the three board-only facts `TaskCardView` carries beside the row. Everything else a
reference-style board would put on a card is missing for one of two distinct reasons, and
conflating them sends the work to the wrong place.

**Reachable, not exposed — CLOSED by #176, kept as the shape of the fix.** This paragraph used to
say no `#[tauri::command]` returned a link row. That is false now and was closed the way it said to
be closed. `get_board` gained ONE extra statement and returns each card as a
`TaskCardView { task, sessions, costUsd, artifactKeys }`, aggregated server-side in Rust, and
`TaskCard` renders a clickable sessions chip through the imported `moneyOf` rule. Two rulings from
that fix are load-bearing and belong here because the roadmap that recorded them is deleted on
ship:

- **The decoration is a WRAPPER, not a field on `TaskRow`.** `get_task` / `create_task` /
  `edit_task` all answer a plain `TaskRow`, and had `TaskRow` grown a `sessions` field those three
  would have to join on every single-row read or answer an empty `sessions` for a card that HAS
  links — the confident, well-formed lie on the wire. `TaskCardView`'s four keys and `TaskRow`'s
  ten are each pinned by `the_task_card_view_wire_keys_are_frozen` in Rust and its TS mirror
  `the task card view wire keys are frozen (mirror of the Rust pin)` in `store/tasks.test.ts`,
  because this repo holds no automated Rust↔TS shape check.
- **Every field is REQUIRED, never optional** — an optional field compiles against every fixture
  and then renders nothing when real data arrives. And `costUsd: null` means "never reported" and
  renders NOTHING while `0` means "a real zero" and renders `$0.00` (ADR 0082); `moneyOf` is that
  rule's only implementation and is imported, never re-spelled.

`#174`'s remaining scope is what the issue itself called out of scope — a per-session list on the
card. The detail dialog does list them (`TaskDetailDialog`'s `the sessions list` describe), so the
card stays a two-line summary by construction.

**Still reachable, still not exposed — the model's write.** §2's third finding was the new member
of this family, and it is now **closed** (see that item's amendment and ADR 0134): a card a harness
tool creates or an artifact a tool writes **reaches the board within one debounce of the write
landing** — the mid-turn tick fires the same silent `refresh` the settle used to be the only route
to — and the residuals are the six §2 item 3 enumerates, each with its mechanism there: the
dropped-batch case that item names, the cross-Space write, the `codemode` script write, the
Subagent write (a child's frames park, but its `sessionId` resolves to no row), the Mail Session
write (no per-Space map to resolve it from), and the unmounted
board, which is ADR 0090's cost side rather than a gap. The data was always reachable; what
was missing was a trigger, and the trigger turned out to be a **name** on a frame rather than a
payload — the four `details` keys in §2 item 3 are still unread, and still deliberately so.

**No data source at all.** "Finished" has no representation — `CloseReasonStr`
(`user | agent-exited | error` — a *close reason*, not a terminal state) is the closest thing and
is not it. "Has a question" is live transcript frames (`InlineGateRow` → `AskQuestionCard`), never
persisted per Session. Attachments exist only as composer-to-model payloads with no table and no
link to a Task. Each needs persistence designed first; a command cannot rescue them.

`specPath` was the same story until now: stored, crossing IPC on `edit_task`, and rendered nowhere.
It has a chip today, and `TaskCard.test.tsx`'s present/absent case is its guard. Note it is no
longer the ONLY chip on the row — the artifact key chips (`TaskCard`'s `the artifact key chips
(issue #180)` describe) sit beside it as `bg-background` spans — so the card's `rounded-full` census
in `slabFloatSeparation.test.ts` counts literals, not chips, and a new chip moves that census by
exactly one. Do not confuse a **Task artifact** with the attachments this section still lacks: an
artifact is markdown a Session wrote, in `task_artifacts`, and it is NOT a file, has no table
linking it to a Task's composer payload, and does not close this gap.

## 7. What the Selected-Space fix settled, and the three things it left on purpose

**Added 2026-11-12 with ADR 0106 (issue #185).** The board used to be handed the ACTIVE
**Session**'s `cwd` under a prop named `activeSpacePath`, so a Space with zero active Sessions —
every Session archived, the last one deleted, a tab clicked that owns no live Session — rendered
"No Space is open" while the **Session list** beside it named that same folder and counted its
archived rows. `TasksBoard` now reads `useSessions((s) => s.activeSpacePath)` itself and takes no
Space prop at all, so the substitution cannot be re-made at a call site.

**Settled.** The board answers for the **Selected Space**: lanes, cards, `New task` and `Configure`
are live for a Space with no Session running in it, and the launch-pill gate and `store/taskLaunch`'s
refusal can no longer say "This Space has no `x` skill to load" about the Space the user selected
while reading the **user-level** catalog under the `__global__` cache key. That second half is the
part most likely to be mistaken for a cosmetic change — the wrong key produced a confident,
well-formed *false claim about the Space*, not merely missing data. The same key change also stops
the catalog cache from being evicted on every session ↔ session-less flip.

Note the knock-on for §2's third item, and then note that this paragraph has been overtaken twice.
What was true of that run: `store/tasks.ts`'s `load` had one call site then (`TasksBoard`'s mount
effect), so the repaint boundary was the value that effect is keyed on, and moving it from a Session
projection to the **Selected Space** moved the boundary with it — a model-written card appeared when
the Selected Space changed, and the board began mounting and loading in states where it used to
early-return. What was ALSO true of that run and is no longer true of this tree: the closing line
here used to read "The gap itself (nothing subscribes to a task tool's result) is unchanged", and it
was correct the day it was written. It has since been overtaken **twice over** — first by the settle
edge (`useTaskBoardAutoRefresh` re-reading on `inTurn`'s fall, so a board repaints without a remount
at all), then by the mid-turn tick (ADR 0134, raised off the live frame seam). `load` now has three
production call sites, not one, and `refresh` has three of its own — re-run the two greps §2 item 3
prints rather than quoting either count. The claim that survives all three readings is the one this
section was actually about: the board answers for the **Selected Space**, and the tick is keyed per
Space for the same reason (ADR 0106).

**Amended 2026-11-13 — this section is not the whole run.** It was written at the docs-and-comments
commit, and behavioural work landed AFTER it, so the sidebar is the part this section says nothing
about while the run changed it. Neither item below reopens anything here — the board still reads the
Selected Space and the three gaps below all still hold (each was re-checked against the tree at this
date). What arrived after: the sidebar's **Archived** section changed its open rule, because the Landing
Session can now be an archived row and `mergeSessionOrder` never carries an archived id, so the Space
group cannot hold the highlight and that section is the only place the row lives
(`SpacesList.test.tsx`'s `the Archived section is OPEN by default when it holds the active Session` and
`the Archived section stays collapsed by default when the active Session is elsewhere`); that first form
seeded the state at mount and turned out to be inert in the shipped app, because `main.tsx` renders
`<App />` with no boot gate and the section mounts on the first frame while boot's `setSpaces` arrives
later — so the open state is now DERIVED, pinned by
`the Archived section opens when the Landing Session ARRIVES after mount (the boot order)`. The same
commit added `App.test.tsx`'s `the board loads for the selected Space when every Session is archived`,
which is the first pin of §7's own claim made through the real `App` tree rather than a hand-handed prop.

**Left, deliberately.** Three things, none of them an oversight:

- **A session-less Space still cannot serve a relative-path External open.** `SpaceCwdProvider` in
  `src/App.tsx` is fed `useActiveSpaceCwd()`, and that is by design: a relative path in a transcript
  is a path in the folder *that transcript was written in*, so re-keying the provider on the Selected
  Space would resolve a Session's paths against a folder that never produced them — a wrong path that
  still opens something, which is worse than `external_open`'s refusal. `useSpaceCwd()` returns `null`
  rather than throwing, and `App.tsx` says so above the provider — "the safe direction, but a dead
  surface". `useActiveSpaceCwd()` has exactly two production consumers today (`App.tsx` and
  `ChatStream.tsx`) and its header states that two is the contract, not a head-count.
- **`SidePane` still renders nothing with no active Session** — no title element at all, an empty
  `SessionCostLine`, no `ChecklistPanel`, and the Model stub in the config block. It is keyed on a
  **Session** and should be, and while the board is up the board's arm of `App`'s view ternary
  replaces the chat column AND the Side pane, so nothing on screen in the reported state.
- **Opening the board for a Space with zero Sessions is a WRITE.** `get_board` seeds stages on read
  (ADR 0090, and §5 above for the shape of that seed), so a read path now creates rows where it used
  to refuse — the intended consequence of "a Space that never opens the board pays nothing", recorded
  because it is surprising and because it widens *who reaches* the seed to a Space that has never had
  a Session in it.

## 8. A configured `next_slugs` can never be UN-configured — the state ADR 0099 argues for is unrecoverable

**Added 2026-11-14 while shipping the `edit_task` clear (PR #189).** That card's research report
found this beside-defect and deliberately left it un-investigated; the report survives, but it is
titled for the `edit_task` question, so nobody looking for a Stage-graph gap would find it. It
belongs here.

**The shape.** `stages.next_slugs` is a nullable TEXT column and ADR 0099 spends real argument on
what `NULL` *means* — "unconfigured, unconstrained", explicitly NOT the same thing as `[]`, which
means "configured, no outgoing transitions". Collapsing the two is what that ADR calls the
silent-green shape it refuses. But **no verb can produce `NULL` once a value has been written**:

- `Db::set_stage_next` is the ONLY statement in production that writes the column
  (`grep -rn "UPDATE stages SET next_slugs" src-tauri/src --include=*.rs` → **2** hits, one in
  `storage/db.rs` and one in `storage/db/tests/mod.rs`), and its `slugs` parameter is a plain slice
  that is always serialised — `[]` becomes the JSON `"[]"`, never `NULL`. Its own doc says so on purpose.
- There is no `clear_stage_next`, no sentinel, no optional parameter. The signature has no third
  state to express.
- A fresh row IS `NULL` — both `seed_default_stages` and `create_stage` leave `next_slugs` out of
  the column list, and the seed's comment says that absence is deliberate (ADR 0099). So `NULL` is
  reachable **once**, on insert, and unreachable **again** after that.

**Why it is not merely theoretical.** `lenient_next_slugs` reads `NULL` as `None` and the strict-move
gate under `spaces.board_strict = 1` passes `None` **unconditionally** (its comment reads "NULL passes
unconditionally") — unconfigured means every destination is legal. So the difference between `NULL`
and `[]` is the difference between "this column can go anywhere" and "nothing may follow this column",
and it is user-visible: a user who configures edges and then wants the column back to unconstrained
cannot get there. They can only get an explicit empty graph, which under `board_strict` refuses every
move — the exact opposite of what they asked for.

**The workaround, and why it is not the fix.** Delete the Stage (`delete_stage`) and re-create it
(`create_stage`), which inserts with `next_slugs` absent and therefore `NULL`. It costs three things
the user did not ask for — `delete_stage` refuses while cards sit in the column without a
`relocate_to`, the recreated column lands at `MAX(sort_order) + 1` so its position is lost, and
`on_enter_skill` must be re-supplied by hand. Reaching an already-defined state by destroying and
rebuilding the row is not a repair.

**This is the same class as the `edit_task` hole PR #189 closed, reached from the other side.** There
the bug was a `COALESCE` patch whose `NULL` meant "leave it alone", so no value could clear a column;
here the bug is a plain-assignment writer that can only ever assign. Different mechanism, different
owner, same shape — *a state the schema admits and the ADR argues for that no verb can reach*. The
fix shape already has a precedent in the same file — `Db::set_stage_skill` takes an `Option` and
clears with a plain assignment, pinned by `set_stage_skill_sets_and_clears_the_skill` — so making
`set_stage_next` accept an optional slice would follow that precedent rather than invent one.

**The fix shape is now in this repo three times over, and `set_stage_next` is the one verb that does not
use it.** **Amended 2026-11-24** — the workflow-graph branch (ADR 0119) added three clearable writers
while it was adding the fields that need clearing, each one deliberately not repeating this defect:
`Db::set_stage_prompt_prefix` takes `Option<&str>` so a prefix typed by mistake is removable (its `None`
is the clear and `Some("")` is a stored value a person typed), `Db::set_auto_guards` takes `Option` on
**both** parameters — its own doc's words are "`Option` on BOTH parameters, so each guard is settable AND
clearable" — and each clear leaves its neighbour alone, and both follow the `Db::set_stage_skill`
precedent this section already named. So `[]`-versus-`NULL` is no longer a shape the codebase
lacks a way to express — it is a shape `set_stage_next` alone declines to express, and
`set_stage_prompt_prefix`'s `Some("")`-is-a-value / `None`-is-the-clear split is the exact third
state the graph needs. **This section is still open.** `Db::set_stage_next` still takes a plain
`&[String]`, and its doc still argues the two-state shape is the point — *"`[]` is a legal,
meaningful configuration: it round-trips as `Some(vec![])`, NOT as NULL"* — and nothing changed it:
a Stage-graph change moves the destination editor's contract as well as storage's (on `main` that was
`StageEditor`'s; since ADR 0120 it is `NodeDestinations` in the **workflow settings panel**), and that scope was
declined on 2026-11-14 for the same reason it stands declined now. What is different today is that
the repair no longer has to invent a signature — it copies one that already ships, three times, in
two sibling files.

**Amended 2026-11-25 — still open, and the obstacle named here changed shape without shrinking the
decision.** Two things this sitting verified rather than assumed. (1) `Db::set_stage_next` is *unchanged*
by the canvas-editor work: it still takes `slugs: &[String]` (re-read in `storage/db/stages.rs`), so the
third state is still unreachable and nothing in ADR 0120 touched it. (2) The sentence above used to name
`StageEditor` as the contract a repair would have to move; that dialog is now **deleted** and the
destination block lives in `NodeDestinations` in the **workflow settings panel**, so the surface a repair
touches is a different file with a different test suite (`NodeDestinations.test.tsx`,
`NodeSettingsBody.test.tsx`) — the obstacle is *renamed*, not removed, and the reason the scope was
declined on 2026-11-14 was never "the dialog is inconvenient", it was that a storage change here drags a
user-visible destination contract with it. Note also that this change made the two states **more**
visible rather than less: the canvas now *draws* the difference (a node whose `nextSlugs` is `[]` shows
"Leads nowhere — the chain stops here" and one with `null` shows the `sortOrder + 1` fallback edge, per
`WorkflowNodes.tsx` and `workflowGraphLayout.ts`), and `NodeDestinations` states both in words — so a user
who configures edges and wants unconstrained back is now looking at a surface that spells the distinction
out and still cannot cross it back. **§8 is not closed and is not softened by ADR 0120.**

**Not fixed by #189, deliberately** — that card's scope was the `tasks` patch verb, and a Stage-graph
change moves the destination editor's contract as well as storage's (on `main` that was `StageEditor`'s;
since ADR 0120 it is `NodeDestinations` in the **workflow settings panel**).

## 9. Three gaps the auto-advance chain created and deliberately left open

**Added 2026-11-24 with ADR 0119** (§9a, §9b); **§9c added with the review of the same branch.** The workflow-graph branch (`stages.auto` / `stages.prompt_prefix`,
the `spaces` guard pair, the `workflow_runs` record, the chain runtime, the Workflows canvas) shipped
green and closed nothing here by accident, but it made one pre-existing defect load-bearing, it carried
a packaging inconsistency forward on purpose, and it added a table that nothing can empty. All three
belong in this file rather than in the plan, which is deleted on ship.

### 9a. A chain whose **Skill** ends its turn on an unanswered `ask` gate stalls forever

`store/workflowChain.ts` fires on the settle edge inside `store/taskLaunch.ts`'s `sendLaunchMessage`,
because that is the one place holding the settle **reason** and the launched column together — a global
settled-watcher cannot work, since `store/tasks.ts`'s `load` had exactly one production call site at the
base of that branch and so the board slice a watcher would read exists only while the board is mounted
(ADR 0119 §5). The cost of that placement is that the edge is `await sendPrompt(...)`, and
**`sendPrompt` resolves only on `agent_settled`**. So:

- the merged `research` Skill ends a turn on an `ask` gate (Path A's Phase 0 asks before dispatching
  anything, Phase 4 is a REQUIRED hard stop, Path B is an `ask` chain at B3/B4/B5), and `ask_flow`
  blocks on a oneshot with **no timeout**;
- that gate renders through `AskQuestionCard`, mounted only by `MessageList` /
  `chat/TranscriptFooter` under `ChatStream`;
- and `App`'s view ternary renders the board or the canvas **instead of** `ChatStream`.

The turn therefore waits on a gate that has no renderer, and the gate cannot appear until the turn ends
to let the view switch. For a chain that means the settle never fires, the next link never launches,
and the card sits in a column whose own label says it is automatic. **Nothing will notice.** There is no
timeout on that oneshot and no bound on the chain's stall, and the `workflow_runs` row the previous step
opened stays OPEN (`finished_at IS NULL`), which matters twice over: the audit trail shows a chain that
never ended, and because `workflow_run_step` UPSERTS onto an open run, that chain's step count and
running cost are still attached to the card for as long as it stays open. The stall lifts only if the
person navigates back to the workspace, where the gate finally renders and an answer ends the turn — the
chain then continues, so this is a stall a Space's own view choice causes and only the person can break.

**This is a PRE-EXISTING defect in `App`'s view ternary, and it is deliberately NOT fixed here.** A
human-launched `research` Session has always had exactly this problem — which is why
`sendLaunchMessage`'s own call is `void` and why the deadlock is a deadlock rather than latency. What
changed is dependence: before the chain, a stuck transcript was the whole damage; afterwards it is a
broken automation. Fixing it means rendering the `ask` gate across views (the `SubagentModals` host is
the precedent for a gate overlay that lives OUTSIDE the ternary, and it exists for the sibling reason —
the else-branch renders nothing while another view is up), which is a separate feature with its own
focus-management and Esc-propagation questions, not something to smuggle into a settle handler.

**The measurable symptom, if this is ever triaged:** a `workflow_runs` row with `finished_at IS NULL`
whose Session's last turn is parked. `stop_reason` is `NULL` on such a row, because nothing ever called
`workflow_run_close` — which is how you can tell "stalled on a gate" from "closed by a bound" without
reading the transcript.

**That row state is good for archaeology and NOT good for triage: three different failures produce it.**
`finished_at IS NULL, stop_reason IS NULL` means only *"no close ever ran"*, and three paths get there:

1. **the stall this section is about** — the `ask` gate has no renderer, `sendPrompt` never resolves, so
   the settle edge never fires and `advanceWorkflowChainOnSettle` is never reached at all;
2. **a process death between the step and the launch** — `advanceWorkflowChainOnSettle` calls
   `workflowRunStep` and only later dispatches the next link through `finishLink`, and the close lives
   in that same JS runtime, so a quit or a window reload in that window leaves the row open with nothing
   left in the process able to stamp it;
3. **a `workflow_run_step` rejection after its own write committed.** `Db::workflow_run_step` spells no
   `transaction()`: the step `UPDATE`/`INSERT` lands first, then the row is read back and the guard read
   runs, still on the same lock. A failure in either of those later halves therefore leaves a committed
   step and no verdict — and the caller's `.catch` in `store/taskLaunch.ts` deliberately does not close
   it either, because *"a verdict this side could not read is a verdict it must not guess"*. Pinned by
   `moves nothing when the step verb itself fails`, which asserts `workflowRunClose` is **not** called.

**And since the boot-time sweep landed, none of the three survives a restart.** `Db::open` now runs one
statement after `execute_batch(SCHEMA)` — `UPDATE workflow_runs SET finished_at = … , stop_reason =
'interrupted' WHERE finished_at IS NULL` — on the argument that nothing can legitimately be mid-chain
across a process launch, so every open row a fresh launch sees is by definition an orphan. That fixes
producer **2** outright: it is self-healing on the next launch, which is exactly the case the runtime
could never reach for itself. It does **not** fix producers 1 or 3, and it costs the symptom its
durability — the sweep rewrites their rows to `stop_reason = 'interrupted'` too, indistinguishably. So
after a restart the trail reads *"interrupted"* for a stall that was really the `ask` gate, and the only
way to tell the two apart is still the one §9a names: read the Session's transcript and see whether its
last turn is parked. **What the sweep genuinely buys is the money fix, not the diagnosis:** because
`workflow_run_step` UPSERTs onto an open run, a row left open by any of the three handed its `steps` and
`cost_usd` to the NEXT chain that card started, so a person who set a 20-step / $10 bound silently got a
shorter, partly-spent one. Closing the orphans closes that leak. `'interrupted'` is a `stop_reason`
spelling only Rust writes — it is deliberately **not** a `ChainStop` variant, because it is not a bound
and a verdict must never claim one — pinned by
`a_run_left_open_by_a_restart_is_closed_when_the_database_reopens` and its companion
`a_run_that_was_closed_normally_survives_a_reopen_untouched`.

### 9b. `shiki` is in `devDependencies` while two production components runtime-import it

`src/components/AgentMarkdown.tsx` and `src/components/CodemodeCard.tsx` each open with
`import { createHighlighter, type Highlighter } from "shiki";` — a **runtime** edge into the shipped
bundle, from a package the manifest files under `devDependencies`. It works today because this is a
private Tauri app whose bundle is produced by `vite build` from a full install, so nothing in the local
or CI path ever resolves dependencies in production mode; the classification is wrong rather than the
build.

**Filed and NOT fixed by the workflow-graph branch, on purpose.** That branch added
`@xyflow/react` and `@dagrejs/dagre` to `dependencies` where they belong, and `package.json`'s `//deps`
key names `shiki` in the same breath as **the misclassification that is deliberately not the precedent
to copy**. Moving a runtime dependency between the manifest's two sections is a packaging change with
its own blast radius (install-mode behaviour, `pnpm dedupe`, what a `--prod` install resolves), and
landing it inside a feature branch would confuse two theses in one diff. It is a one-line move plus a
lockfile re-resolve, and it should be its own card.

**What a reader should take from this, because it generalises:** the section a package belongs in is
decided by **whether shipped code imports it at runtime**, not by whether the build succeeds. Both
`AgentMarkdown` and `CodemodeCard` are reachable from `ChatStream`, so `shiki` is shipped output;
`@xyflow/react` and `@dagrejs/dagre` are reachable from `App`'s `"workflows"` arm, so they are too. A
green `pnpm build` is not evidence that a classification is correct — it is only evidence that the
dev install was present.

### 9c. `workflow_runs` grows forever and **nothing can delete a row from it**

One row per chain, per card, forever. `grep 'DELETE FROM workflow_runs'` over `src-tauri/src` reads
**zero** hits — not zero in production and one in a test, zero full stop — and `delete_space` is
`DELETE FROM spaces WHERE path = ?1` and nothing else, so closing a Space tab does not collect the rows
its Space wrote either. No verb in `storage/db/retention.rs` names the table. There is **no reaper at
all**, and no bound, and no age after which a row becomes collectable.

**This is deliberate in one direction and unexamined in the other, and the two are easy to conflate.**
The DDL's own comment states the first half verbatim: `workflow_runs` carries no foreign key on
`space_path` or `task_id` because *"closing a Space tab runs `delete_space`, and a run record that
cascaded away with the tab would erase the money a person is trying to audit"* (ADR 0090's rule, applied
one table over). That argument is sound and this file does not contest it — an audit trail that vanishes
when you close a tab is not an audit trail. What it does not settle is the remainder: **declining to
delete on a tab close is not the same decision as declining to ever delete anything**, and the branch
shipped the second while arguing for the first.

**Why this one is worth a card rather than a shrug, given how small the rows are.** Three things make it
different in kind from "a table nobody pruned yet":

- the table's purpose is to be **counted against a bound** — ADR 0119's own Consequences section says
  the fallbacks should be re-sized *"from `workflow_runs` rows, which is the table this branch added so
  that a chain is finally countable"* — so the rows are the intended evidence for a future decision, and
  a table that is queried for a census is a table whose growth is being read rather than ignored;
- `finished_at` exists **precisely so closed rows can be told apart from open ones** (`NULL` is the only
  spelling of "still running", and the partial index `idx_workflow_runs_open` is built on exactly that
  discriminator). Every ingredient a safe reaper needs is already in the schema, including one that makes
  the reaper cheap;
- and the cost of leaving it is asymmetric in the direction that matters for an **audit** table: a
  person who wants their money history cannot afford a deleter that fires too early, so the fix is a
  policy question and not a `DELETE` in a background task.

**`db/retention.rs` is where this decision already lives for the neighbouring tables, and ADR 0118 is the
precedent.** That file owns the transcript bounds for `messages` and `native_messages` —
`prune_closed_subagent_transcripts`, its `_of_parent` sibling, and `vacuum_if_freelist_over` — and it
states its own boundary as plainly as anyone could want: the `sessions` ROW is never touched, because it
is cheap and it carries `cost_usd`. That is exactly the shape a `workflow_runs` ruling wants: *"ONLY this
table, and here is the age, and here is what must survive."* ADR 0118 is the precedent for the thesis
itself — **a growing table needs a retention decision, made from a measured census and written down** —
and its three named censuses are the model for how to size one.

**Filed, not fixed, and not sized here.** No census of this table has been taken (it shipped the day this
entry was written, so there is nothing to measure yet — a claim of a size here would be the invented
number ADR 0116 warns about), so this entry deliberately proposes no threshold. What it asks for is the
decision: an age, an open/closed guard on the delete (`finished_at IS NOT NULL`, never bare), whether a
Space's rows go with it or outlive it, and whether the vacuum rides the same freelist trigger. Until
someone writes it, the honest statement is the one in the heading.

## 10. Four gaps the canvas **editor** created and deliberately left open

**Added 2026-11-25 with ADR 0120** (the canvas becoming an editor: `NodeSettingsPanel` as the sole owner
of the **Stage** fields, `stages.position_x` / `position_y`, drag-to-connect, drag-to-position, **Tidy
up**, and the deletion of the Stage-list editor dialog). This section is appended at the tail of the file
and touches nothing above it — including the `verified-by:` front-matter line, which is a single
~22,000-character line and a known editing hazard; the instrument for everything below is the greps
printed inline, not that line. §9a and §9c are addressed at the end of this section, because the honest
answer for both is "not closed, and here is what this change did to them".

### 10a. **Fan-out** is drawn, and **nothing runs in parallel** — the picture promises more than the runtime does

A **Stage** may hold several entries in `next_slugs` and the canvas draws an edge for each. **Only the
first is ever followed.** `nextStepOf` in `src/lib/workflowGraph.ts` is literally
`nextStepSlugs(columns, from)[0]` and returns that one column, which is the same single answer the card's
launch pill and the detail modal's buttons take — so a column with three destinations starts one chain,
not three.

**This is a schema limit, not an unimplemented toggle, and two constraints enforce it.** `tasks.stage_slug`
is `TEXT NOT NULL` — one value, so a card is in exactly one column and cannot sit in two. And
`workflow_runs` carries `CREATE UNIQUE INDEX IF NOT EXISTS idx_workflow_runs_open ON workflow_runs(task_id)
WHERE finished_at IS NULL`, i.e. **one open run per card**, refused at the INSERT. Read the DDL's own comment
before being tempted: that index is what stops the spend bound **failing open** ("a second open row would
count a chain against a stranger's `steps` and spend"), so relaxing it is not a UI decision.

**What ships instead of silence.** `NodeDestinations` renders one element, `destination-fanout`, and
`fanOutSentence` names the followed head and the unfollowed tail by label: *"Follows <head> only. <others>
are not followed. A card lives in exactly one column, so this is not several parallel runs — the other edges
only say what a drag may land on while Strict workflow is on."* A head whose own slug cannot be resolved gets
its own clause ("no column this read can resolve carries that slug, so the chain follows nothing here"),
because "follows a ghost" is a third answer and not the same as "follows nothing". Pinned by the cases in
`NodeDestinations.test.tsx`'s `the destination list — the fan-out truth`. The unfollowed edges are not
decorative either: under **Strict workflow** they still say what a drag *may* land on.

**AMENDED — "only when the list holds more than one" and "not followed" are both conditional now, and this
section went false with the UI rather than the other way round.** `stages.next_outcomes` gives an edge an
optional NAME, positional to `next_slugs`, and `mark_done` carries an optional outcome: `advise.rs` picks
**the first edge whose label the claim named** and falls back to the head only when nothing matches. Three
consequences for the paragraph above:

- a **named non-head edge is followed**, on a claim that names it, so the tail clause holds only for a
  column whose edges all carry no name — which is every board that predates the column, since it has no
  SQL `DEFAULT` and is never backfilled. `fanOutSentence` prints the old wording for exactly that case and a
  named-edge wording otherwise, and both are pinned;
- the caption now also prints at **one** destination when that single edge is named, because the honest
  sentence there is that the name changes nothing — one edge means a matching claim and a non-matching claim
  both take it;
- two edges to the **same** destination are legal data (`set_stage_next` validates each element names a real
  column, never that the list is a set) and `workflowGraphLayout`'s `edgeIdOf` gained the outcome so they
  render as two wires instead of collapsing into one.

What did NOT move: **exactly one edge fires per claim.** A name selects a door; it does not open two. The
schema limits above, the partial unique index, and §10's parallelism verdict all stand — the named-edge
sentence keeps the anti-fork clause in its own words. Fixed in the same commit as the UI, per the
citation-drift rule `docs/features/session-ready-marker.md` records: a corrected panel beside an uncorrected
ADR is the failure mode, so ADR 0120 §6, `CONTEXT.md`'s **Fan-out** entry and this section moved together.

**What true fork/join would take, so nobody re-derives it.** Either (1) a **card-fork model** —
`tasks.stage_slug` becomes a membership relation, a card sits in N columns, and every surface reading "the
column this card is in" (the launch pill, the board's grouping, `move_task`, the **Task badge**'s frozen
lane) has to decide what N means; this is the shape that actually delivers parallel work — or (2) an
explicit **join node** with "wait for all incoming" semantics, which is smaller in the graph model and
larger in the runtime: it needs a notion of a *pending arrival* per card, which neither `tasks` nor
`workflow_runs` has, and it needs the run record to stop being one-open-row-per-card, which is the unique
index above. **Either way the auto-chain's bounds change meaning**: `spaces.auto_max_steps` and
`auto_ceiling_usd` are per **chain**, and a chain that forks is N chains — a person who set "10 steps" and
gets three live branches did not get the bound they set. That is the part of this that is a decision and not
a verb, and it is why this is filed rather than fixed.

**The residual honesty problem, stated plainly.** A canvas that draws three lines out of a box looks like a
fork. The panel's sentence is the mitigation and it is a *sentence*; a person who never opens that column's
settings never reads it. If this is ever triaged, the options are a distinct edge style for unfollowed
edges, or refusing fan-out at the write until (1) or (2) exists — the second being a scope reduction and a
legitimate one. Do not resolve it by making the copy softer.

### 10b. An edge can now form a **cycle**, and nothing refuses one

`lib/workflowEdgeWrite.ts` is the single owner of the edge write for both surfaces (the panel's `Select` and
the canvas's drag), and it refuses exactly three things: a **self-loop** (`source === target`, backed by
`BoardError::SelfLoop`), an **endpoint the loaded slice cannot name**, and a **destination the list already
holds**. It does **not** refuse `A → B → A`. Measured, not reasoned:

```
grep -rn -i 'cycle' src/lib/workflowEdgeWrite.ts src/store/workflowChain.ts src/lib/workflowGraph.ts
```

returns only `src/store/workflowChain.ts`'s note about **import** cycles (a module-graph concern, unrelated),
and no test in `src/lib/workflowEdgeWrite.test.ts`, `src/lib/workflowGraph.test.ts` or
`src/components/workflows/WorkflowsCanvas.editor.test.tsx` names a cycle.

**Why this is a NEW exposure and not a pre-existing one.** The destination `Select` could always produce a
cycle in principle, but it is a deliberate, labelled, keyboard-reachable act. A **drag** makes an accidental
loop easy: the pointer lands where the eye wants it to land, and a graph drawn left-to-right by depth invites
a line back to the left. `workflowGraphLayout.ts` already says a column "can point at the one two places
before it … or back at the start" and dagre handles it for the *picture* — so nothing on screen marks the loop
as suspicious.

**Why it is not an emergency, and the exact bound on the damage.** A cycle cannot make the auto-chain run
away: the bounds are judged in **Rust** inside `workflow_run_step` (ADR 0119 §2) and a tripped bound closes
the **run** and never reconfigures the column (ADR 0119 §3). So the observable consequence of a loop on an
`auto` chain is a chain that spends up to `spaces.auto_max_steps` / `auto_ceiling_usd` and stops, leaving a
`workflow_runs` row with its `stop_reason` set — visible, bounded, auditable. **Not** an infinite loop.

**Filed, deliberately NOT fixed here, and the fix is a decision.** Refusing a cycle means deciding whether a
*deliberate* loop-back workflow (retry a column, return a card to `research`) is legal. Say "no cycles" and
this repo removes a capability the graph model has advertised since ADR 0099; say "cycles are legal" and the
right change is a warning at the write, not a refusal. Both are defensible; adding a silent refusal without
making that call is not. If a guard is ever added, it belongs in `workflowEdgeWrite.ts` — the one owner — and
not in the canvas handler, or the drag and the panel will disagree.

### 10c. A keyboard-only user can reach every **field** and every **refusal**, but cannot persist a **position**

ADR 0120's case for allowing a drag rested on the destination write having a keyboard equivalent (`NodeDestinations`'
`Select`), and for the **fields** that is true: every field, every destination and every refusal in the panel
is keyboard-reachable, and `nodesFocusable` stays off so each node has exactly one tab stop — its own
`<button>` — with Enter opening its settings.

**The position verb has no such equivalent, and the reason is a specific one.** xyflow's arrow keys move a
selected node **without ever calling `onNodeDragStop`**, so they move it for the view and not for the
database: the snap-back. `WorkflowsCanvas.tsx`'s header states it plainly — *"Dragging is the verb that
persists."* So the pointer has one capability the keyboard does not. **This half is still true and it is the
title of this gap.**

**One pointer-only gesture in this view has since CLOSED, and it is recorded rather than removed.** This
bullet used to state, present tense, that *nothing takes a keyboard user from node mode **back** to workflow
mode, because pane-click is a pointer gesture and the wrapper owning Escape is not in the tab order*. Escape
shipped. `WorkflowsCanvas.tsx`'s `onViewportKeyDown` calls the same `clearSelection` the panel's Close control
calls, and the pin is `WorkflowsCanvas.test.tsx`'s *"Escape inside the viewport clears the selection (the
keyboard's route back)"* — fired on the node, because that is where the focus actually is after Tab-and-Enter.
Three details of the closure are part of the record, because each is a decision someone could undo:

- the handler sits on the viewport `<div>`, **not** on `document`. The panel is that div's sibling, so Escape
  inside a panel field still means what it means everywhere else in the app (dismiss the Skill `Select`'s
  popup, and so on). A document-level listener would close the panel from inside a half-typed rename — a
  discarded draft, on a key pressed to dismiss something else;
- it could not reuse xyflow's own Escape handling, because turning that on means setting `nodesFocusable`
  back to its default, and the focused wrapper is the second tab stop whose arrow keys produce exactly the
  non-persisting move this gap is about;
- the panel's Close control is still passed *only* while a node is selected. Escape made it redundant, not
  wrong: in workflow mode it would be a button that clears an already-empty selection, and a dead control is
  the shape this repo refuses.

So reaching node mode and leaving it are both keyboard operations now. What remains pointer-only is the
**position** verb above and the edge delete below.

**The `WorkflowsCanvas.tsx` header's staleness has since been corrected too.** The paragraph that
disclosed this gap in the present tense — *"THE KEYBOARD GAP, named rather than papered over: nothing here
can take a keyboard user from node mode BACK to workflow mode"* — is amended in place to state the shipped
route and to name what is genuinely left (position, delete), so the disclosure and this section now read the
same way. The change that added `onViewportKeyDown` had amended the handler's doc comment and the JSX
comment and left the header standing, which is the pattern this repo keeps hitting: a fix lands, its local
comments follow, and the long-form disclosure three hundred lines above does not.

**Focus is returned, which is the part a route needs to be a round trip.** `clearSelection` hands focus back
to the `<button>` of the node that opened the panel, on BOTH routes (Escape and the panel's Close), and it
does so BEFORE the re-render it triggers — the panel is a sibling of the viewport, and it is a control inside
the doomed panel that holds focus on the Close route, so focusing after the commit would be undone by the
unmount. Without this, Escape was a route with a cost: the panel unmounts, the focused element goes with it,
`document.activeElement` lands on `<body>` and the next Tab restarts at the top of the document. Pinned by
`WorkflowsCanvas.test.tsx`'s *"Escape returns focus to the node that opened the panel"* and *"the panel's
Close returns focus to the node too"* — the second one is the non-vacuous pair, because it is the route that
starts with focus inside the panel.

**(2) A keyboard edge delete still does not exist:** `deleteKeyCode={null}`, `edgesFocusable={false}`, and an
edge is removed through the panel's destination list rather than by selecting the edge. The destination list is the
mitigation for edges and it is a real one; there is no equivalent mitigation for positions.

**What a fix would look like, so this is not a shrug.** A keyboard nudge that routes through
`setStagePosition` — arrow keys as an explicit verb rather than xyflow's internal move — plus a step size, is
the whole shape of it. It is a small, well-scoped change and it is the reason this is a *filed gap* rather
than a documented limitation of the medium. The route back to workflow mode is the part of the original
ask that has been built, and it took the smaller of the two fixes: one handler on an element that was
already in the tree.

### 10d. **Tidy up** is N independent writes: it is not atomic, and its error line reports at most one of them

`WorkflowsCanvas.tsx`'s `tidyUp` loops over every positioned column and issues
`void setStagePosition(activeSpacePath, slug, null, null).catch(() => {})`. The N-writes-not-one-command
shape is a decision (ADR 0120 §4: `null, null` is the pair's only spelling of "nobody ever moved it", so there
is no bulk verb, and a clear-the-board command would be new IPC for a nicety). What was NOT written down until
now is the failure shape:

- **No rollback and no atomicity.** A rejection partway through leaves the graph **half-tidied** — some columns
  back under dagre, some still hand-arranged — which is precisely the mixed state the layout's
  "if any node lacks a stored pair, dagre runs over the whole graph and the stored nodes are overridden
  afterwards" rule is designed to keep readable. So the failure is legible rather than corrupt, and it is
  recoverable by pressing Tidy up again; but it is not the state the person asked for.
- **The person may see only the LAST failure.** `store/tasks.ts`'s `setStagePosition` sets the shared `error`
  cell on rejection *and rethrows*, and the canvas swallows the rethrow. With N writes in flight, each failure
  overwrites the same `error` cell, so three refused clears produce one sentence naming one slug. The store
  deliberately has ONE error surface (ADR 0120 §5 — a second error surface would be two answers to "what went
  wrong"), and this control leans on it N times.
- **The optimistic paint is per-write, so the cascade is the feedback.** Each answered write re-derives the
  slice, which is why a five-to-ten column board visibly unwinds one column per reply. Accepted as feedback,
  and it is also what makes a mid-way failure visible rather than silent.

**Filed, not fixed.** The cheap improvement is a count in the sentence ("2 of 5 columns could not be cleared")
rather than N competing writes to one error cell; the expensive one is a bulk clear verb, which ADR 0120
already declined for good reason. Nothing here is a correctness defect — no state is unreachable and no money
is at stake — which is why it sits in this file and not in front of the feature.

### What this change did to §9a and §9c (neither closed, both re-read)

**§9a (the `ask`-gate stall) is NOT closed and is now MORE reachable.** The stall's mechanism is
untouched by this branch, and the instrument for that is content, not history — because a branch diff
against `main` says nothing after the squash-merge, so do NOT try to verify this with `git diff main…HEAD`:
`grep -c 'AskQuestionCard' src/App.tsx` reads **zero** (the gate card is mounted only by
`chat/MessageList.tsx`, `chat/TranscriptFooter.tsx` and `SubagentModals.tsx`, and the first two live under
`ChatStream`), and `App`'s content ternary still renders the board or the canvas **instead of**
`ChatStream`. `SubagentModals` — the one host outside the ternary — is itself gated
`sheetMounted={view === "workspace"}`, which is the sibling gap §9a already names. So while the canvas is
up the gate still has no renderer, `sendPrompt` still never resolves, the settle edge still never fires,
and the `workflow_runs` row still stays open with `stop_reason IS NULL`.
What changed is how easily a Space gets into that position. The stall needs a column flagged
**Continue when finished** (the field is still `stages.auto`) whose **Skill** ends its turn on an `ask`; this
branch's whole purpose is to make building an auto-chain a drag-and-click exercise, and it moves the flag's
switch, the destination editor and the guard pair onto the surface where chains are drawn. A faster way to
configure a chain is a faster way to configure a stalled one. **No new mitigation ships here**, and none should
be improvised in a settle handler — §9a's own conclusion stands: fix it by rendering the `ask` gate across
views, which is a separate feature with its own focus-management and Esc-propagation questions.

**§9c (no `workflow_runs` reaper) is UNCHANGED, in both directions, and was re-measured rather than assumed.**
This change adds no writer to `workflow_runs` — it touches `stages` (two columns), the edge write and the
canvas — so it neither grows the table faster nor contributes a deleter:
`grep 'DELETE FROM workflow_runs' src-tauri/src` reads **zero** hits, exactly as §9c states. Two of §9c's own
claims are worth re-confirming against the schema this branch edited, because both live in files it touched
and a stale path is the decay class this file exists to record: the table's DDL is now in
`src-tauri/src/storage/db/mod.rs` (not the retired `storage/db.rs`), and the partial unique index
`idx_workflow_runs_open` is intact — which matters for §10a above, where that index is the reason fan-out
cannot be executed. §9c stays open, unsized, and awaiting the census ADR 0118 models.
