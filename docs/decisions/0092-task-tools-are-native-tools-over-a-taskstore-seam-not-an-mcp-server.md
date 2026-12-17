---
status: accepted
date: 2026-11-09
superseded-by: 0102-the-tool-registry-is-the-engines-sole-dispatch-authority-and-host-tools-arrive-as-data.md
---

# Task tools are native tools over a `TaskStore` seam, not an MCP server, and they are `execute_tool` arms so codemode can reach them

> ## Superseded by the coding-workspace deletion
>
> `TaskStore` is gone — the trait declaration and `impl TaskStore for Db` are deleted, and the remaining mentions are comments recording their removal. Its architectural ruling (a native tool over a seam, not an MCP server) is the reason the eight host tools are host tools today.
>
> Stamped rather than deleted: this ADR's slug is cited, and ADR 0140's rule is that the
> archive is condensed in place with every slug preserved. Its `status:` stays `accepted` —
> the decision was never reversed, the SYSTEM it decided about is gone.

Giving the harness access to the **Task board** has two obvious routes: five native tools,
or an MCP server. We chose native tools over a fifth seam (`trait TaskStore` in the crate's
seams module, `fulcrum:src/seams.rs`), following ADR 0091's rule — *a thing the crate needs but
cannot hold becomes a seam* — since Tasks are DB-backed and `DbError` wraps `rusqlite::Error` so
they cannot cross the boundary. **That seam is DELETED, and the ruling it carried with it is what
survives**: ADR 0102's F3 removed `trait TaskStore`, `TaskCall`, `TaskCaller`, `TaskStoreError` and
`ToolCtx::task_store`, and the seven verbs now live in this repo as **Host tools**. The file the
seam was to go in — `fulcrum:src/seams.rs` — is still at the crate root of the pin and still holds
live seams (`StoreError`, `FulcrumPersistence`, `Dispatcher`); it just no longer holds `TaskStore`.
See *Partially superseded by ADR 0102* below.

**The seam crosses a process boundary, not just a package one, so it needs TWO
implementations.** `AgentLoop` — and with it `execute_tool`, the would-be caller — runs in the
**Worker process**, which has no `Db`: its `Store` is `IpcStore`, whose read half errors with
*"worker store is write-only — resume is rehydrated via the start envelope"*. The **Supervisor**
is the sole SQLite writer (ADR 0025). So `impl TaskStore for storage::Db` is correct but lives
Supervisor-side, and the Worker gets `IpcTaskStore`, mirroring the `Store` split exactly.

`manage_todo_list` is the tempting precedent and it is a **trap**: it works over write-only IPC
because it never needs a value back — it pushes `todos_update` and the Supervisor persists.
`get_task` and `list_board` must return rows, and no `Outbound` variant returns data (they are
`Event` / `TranscriptInsert` / `TranscriptReplace` / `DisplayUpsert` / `ContextUsage`, all
one-way). The read round trip is precedented by `Inbound::InteractiveResponse` /
`PermissionResponse` resolving a oneshot the Worker parked before emitting its request, and the
two rules that path documents — register the oneshot **before** emitting, and a `Drop` cleanup
guard for when the `dispatch_tool` turn-cancel arm drops the parked future — are mandatory here
for the same reasons.

**Why MCP was rejected, on a measured fact rather than a preference.** MCP servers are
discovered from `settings.json`'s `mcpServers` map, `~/.pi/agent/mcp.json`, and
`<cwd>/.pi/mcp.json` — an **app-global and project-level** configuration. A **Task board** is
per-**Space**, so a per-Space MCP server would require the desktop to synthesize a server
entry per Space and to tell each child which Space it belongs to. Natively, `ToolCtx.cwd`
*is* the Space path already, and `AgentLoop` holds `self.session_id` — so both identities
arrive free. Native tools also inherit the **Permission prompt**, the `enabled_tools` filter,
and `list_tools()` (so all five are disableable in Settings) for free; an MCP server is
invisible to all three.

**Why `execute_tool` arms and not loop-internal.** `manage_todo_list` is the in-repo
precedent for a stateful tool and it is loop-internal — dispatched in `dispatch_tool`'s own
`match`, not in `execute_tool`. That shape has `session_id` in scope for free, but the
codemode bridge calls `execute_tool` directly (`loop/codemode.rs:1067`), so loop-internal
tools are physically unreachable from a script; that is exactly why `manage_todo_list` sits
in `EXCLUDED_FROM_SCRIPT`. Task tools are neither interactive nor recursive, so they do not
belong on that list, and the batch case is real: `roadmap` turning an approved backlog into N
**Tasks** is one script with a loop under placement 2, and N separate tool calls under
placement 1.

## Considered options

- **An MCP server** — rejected on the per-Space configuration fact above, plus a second
  child process per session. **NOT superseded:** the per-Space configuration argument and the
  second-child-process cost stand untouched, and ADR 0102 says so explicitly. A **Host tool** is
  not an MCP tool and `CONTEXT.md`'s Host-tool `_Avoid_` list forbids the conflation.
- **Land the E.6 executor-trait inversion first**, so the desktop supplies executors and any
  future feature gets the same door. Fixes the root limitation, but the crate author
  explicitly declined it because it touches the hot dispatch path; a bigger sell for a
  smaller feature.
  **⚠ Read this bullet WITH THE AMENDMENT ATTACHED RATHER THAN AS A LIVE REFUSAL.** ADR 0102
  re-opens E.6 deliberately, and it says this ADR's reasoning was sound for the premise it weighed.
  The premise has since changed: engine optionality — the possibility that Fulcrum runs
  a harness that is not fulcrum — was never weighed, and an engine that hard-codes its own tool
  names cannot be handed a surface. The cost this bullet named is **accepted** in ADR 0102: a `dyn`
  call on the dispatch path, one virtual call per tool invocation against a body that does file I/O
  or a network round trip. The rejection is an input to a re-opened decision, not a dead end.
- **Client-only v1, tools later.** Ships the visualisation without the engine change, but
  contradicts the point — the model cannot move its own card, so the loop stays open.

## Consequences

- **The change spans two repos, and the dependency is a PUBLISHED CRATE so the sequence ends in a PUBLISH, not a tag.** `fulcrum-core` was a tag-pinned git dependency and was renamed `fulcrum-harness` (fulcrum#17, `12488ee`) and published to crates.io as `fulcrum-harness` 0.1.0 (2026-11-08, from `b52ce68`); `src-tauri/Cargo.toml` now pins that release. The sequence, corrected: **desktop PR (usable by a human alone) → fulcrum PR → publish a new `fulcrum-harness` version → bump the version in `src-tauri/Cargo.toml` → wire the seam.** The tag step is **temporarily** a publish step, not abandoned: `v0.1.0` cannot carry the new name — it peels to `ae1fe97`, whose manifest still declares `name = "fulcrum-core"`, so a tag pin of the renamed package hard-fails resolution with `no matching package named fulcrum-harness found`. Tag + version returns with a NEW fulcrum tag on a post-rename commit, and the sequencing rule from fulcrum#20 still binds: the desktop's dual-match widen must **release before** any tag bump that carries the rename. Never re-point `v0.1.0` — it is cited as history in both repos and the ancestry gate forbids moving it. Note also that a green `check-versions.sh --tag` is not proof of a usable tag: fulcrum's `162bf48` records it printing "versions match", exit 0, over this un-installable tag.

  **`cargo test -p fulcrum-harness` still fails here, in the same words.** Measured after the rename, exit 101: ``package `fulcrum-harness` cannot be tested because it requires dev-dependencies and is not a member of the workspace`` — the identical sentence `cargo test -p fulcrum-core` printed as a git dep, because a registry dep whose published manifest carries dev-dependency stanzas lands in the same arm. So `AGENTS.md`'s guidance survives with only the name changed. (Do not confuse it with ``package ID specification `fulcrum-harness` did not match any packages``, which is what that command prints *before* the rename, when no such package exists yet.) The engine tests run in a `fulcrum` clone.
- **Four registration sites are mandatory, and the censuses are the proof.** `tool_specs()`,
  `execute_tool`'s match, `exec_param_keys()` (required because these are arms, not
  loop-internal), and `src/lib/toolDetailsRegistry.ts`. `every_tool_spec_is_in_the_param_key_table`
  and `every_loop_internal_tool_is_covered_by_a_param_key_census` close the union, so a
  half-registered tool is a red test rather than a silent gap.
- **`EXCLUDED_FROM_SCRIPT` stays at six entries, which keeps a literal passing.**
  `loop/tests/codemode.rs` asserts `tool_specs().len() - 6`; the `len()` is runtime and only
  the `6` is a literal. Adding five callable tools and zero exclusions leaves that test
  untouched. The loop-internal placement would have had to become `- 9` *and* rename the
  test's own message about "the six excluded tools".
- **Task tool descriptions must not contain `read` or `subagent`.**
  `src-tauri/tests/worker_e2e.rs` asserts `!tools_section.contains("read") &&
  !tools_section.contains("subagent")` over the whole rendered `<tools>` section. Same ban
  ADR 0079-era prose already carries for the `codemode` description, now extended to five new
  tools — and a trip reddens the Windows CI leg only, so it will not reproduce locally.
- **`POLICIED_TOOLS` is deliberately untouched.** It lists only the seven path/shell tools; a
  Task row is not a filesystem access, so the **Boundary** and the **Beyond-boundary policy**
  have nothing to judge.
- **This is a protocol change, not only a seam.** Two new wire variants (a Worker→Supervisor
  task request on `Outbound`, its response on `Inbound`) plus `IpcTaskStore` and the Supervisor
  router branch that answers it. That is the bulk of the `fulcrum` half, and it is why the tools
  cannot be described as "just add five match arms". It also means the seam must be proved on
  both sides: the crate-side `IpcTaskStore` framing and the desktop-side `Db` impl are separate
  proofs, and an instantiation pin alone says nothing about the round trip — the same
  instantiation-vs-behaviour distinction ADR 0091 records for the other seams.
- **A task tool call can now be cancelled mid-flight, so cancellation is a real state.** The
  parked read must race the turn token (as `todo_apply` does) and clean up its pending-map entry
  on `Drop`. A Stop that leaves the entry behind is a leak; a Stop that leaves the Worker parked
  forever is a hang. Neither was possible for the write-only tools this was first modelled on.

## Partially superseded by [ADR 0102](0102-the-tool-registry-is-the-engines-sole-dispatch-authority-and-host-tools-arrive-as-data.md) — three rulings die, three survive verbatim

ADR 0102 / issue #183 landed and reversed some of this ADR's rulings while keeping others.
The `superseded-by:` field above names the whole ADR because the front matter has no partial form;
**this section is the partial in words**, and it is the tally a reader should carry. Three rulings
below are **superseded** and three are **NOT superseded**; the tally is stated exactly once here, so
read it in this order rather than assembling it from layers:

**(1) Superseded — "they are `execute_tool` arms", and the `trait TaskStore` seam itself.** The seven
verbs are no longer `execute_tool` arms and no `trait TaskStore` exists: ADR 0102's F3 deleted the
trait, `TaskCall`, `TaskCaller`, `TaskStoreError`, `ToolCtx::task_store`, the seven `tool_specs()`
entries and `Outbound::TaskRequest` / `Inbound::TaskResponse` from `fulcrum-harness`, published as
**0.8.0**. The seven specs and executors now live in this repo, in `agent/host_tools/`, and reach the
model as DATA on `StartEnv.host_tools`; the engine composes them into its **Tool registry** and frames each
call over the vocabulary-free `Outbound::HostToolCall` / `Inbound::HostToolResponse` pair.

**(2) Superseded — the E.6 rejection in *Considered options*.** This ADR rejected "land the E.6
executor-trait inversion first" on the grounds that both `execute_tool` call sites sat in the same
crate, so a trait there bought nothing. That reasoning was sound for the premise it weighed and ADR
0102 says so explicitly. The premise has since changed — engine optionality, i.e. the possibility
that Fulcrum runs a harness that is not fulcrum, was never weighed — and an engine that
hard-codes its own tool names cannot be handed a surface. E.6 is therefore re-opened deliberately and
the cost this ADR named (a `dyn` call on the dispatch path, one virtual call per tool invocation
against a body that does file I/O or a network round trip) is accepted there. **Read the
rejected-option bullet with that amendment attached rather than as a live refusal** — and it is
attached to that bullet above, so a reader meeting the bullet meets the amendment with it.

**(3) Superseded — "the crate owns the advertised list".** Several places here treat `tool_specs()` as
the single owner of what the model is told. `tool_specs()` is now the ENGINE's 19-name table and the
desktop contributes the other seven; the advertised set is the composition, and `CONTEXT.md`'s
**Tool registry**, **Engine tool** and **Host tool** entries carry the vocabulary.

**(4) NOT superseded — the MCP-server rejection.** The per-Space configuration argument and the
second-child-process cost stand untouched. A **Host tool** is not an MCP tool and `CONTEXT.md`'s
Host-tool `_Avoid_` list forbids the conflation. This is the load-bearing half of the file: the
ruling this ADR exists for is the one ADR 0102 did not touch.

**(5) NOT superseded — `impl TaskStore for Db` ran Supervisor-side because the Worker has no `Db`, and the
model's board answers must be computed by the Supervisor.** That is the whole reason ADR 0102 could
move the verbs at all: they were already half-client. The ruling survives in its substance and only
its mechanism changed — the Supervisor still computes every board answer (ADR 0025's sole-writer rule
is untouched), it simply receives a generic frame naming a tool instead of a task-shaped one, and it
answers in the desktop's own `HostToolError` `Display` sentence rather than in a crate error family.

**(6) NOT superseded — "codemode must be able to reach them".** This is the ruling the partial-supersession section above
was most likely to break by accident, and it is the reason ADR 0102 §2.4 added `ScriptAccess` rather
than letting the name list die with `EXCLUDED_FROM_SCRIPT`: the seven entries carry
`ScriptAccess::Allowed` and the codemode bridge resolves nested calls through the registry, so
`tools.create_task(…)` still reaches the board. ADR 0092 chose `execute_tool` arms *specifically* to
buy that reach; the mechanism is gone and the property is not.

## The forward-looking citation the seams-module sentence granted is WITHDRAWN: the destination was real at `0.1.0` and is not the pin

**One sentence in the 2026-11-09 section is overtaken, and it is corrected here rather than edited.**
What stands unchanged and is not touched by a word: the native-
tools-over-a-seam ruling, the MCP-server rejection and its per-Space/second-child-process argument, the "`impl TaskStore
for Db` ran Supervisor-side because the Worker has no `Db`" finding, "codemode must be able to reach them", the publish-
not-tag sequence correction, the `cargo test -p fulcrum-harness` exit-101 finding, and the whole of the
partial-supersession section above — including its own statement that ADR 0102's F3 deleted the trait. `status` is
unchanged and `superseded-by:` still names ADR 0102.

**The sentence, as it read before the withdrawal, quoted verbatim:** *"− `trait TaskStore` still goes in the crate's seams module. `:11` cites `fulcrum-core/src/seams.rs`; the file is now `fulcrum/src/seams.rs` in `archimedes-codes/fulcrum`, published inside `fulcrum-harness`, and `fulcrum/src/seams.rs` exists in the published `0.1.0` artifact — verified, so the forward-looking citation still has a destination."* Two halves of that sentence were true and one is not. The **file**
half is true and stays true: `fulcrum:src/seams.rs` is at the crate root of the pinned `fulcrum-harness` this repository builds
against (the pin is read from `src-tauri/Cargo.toml`, never quoted here, per ADR 0125's 2026-12-03 rule that an anchor
names the crate and points at the pin for the number), and it still holds live seams — `StoreError`, `FulcrumPersistence`
and `Dispatcher` are all declared in it at the pin. The **trait** half is not: **`TaskStore` is not in that file.**
`grep -n 'TaskStore'` over the pin's `fulcrum:src/seams.rs` returns **zero** lines, and the only four occurrences of the string
anywhere in the pin's `src/` are all *elegies* — `tools/exec/tests/registry.rs` twice, naming the pin's own deleted
`seams::task_store_is_object_safe_and_shareable`, plus `worker/host_tools.rs` and `worker/protocol.rs`, each recording
that "F3 deleted" the task half. `docs/features/task-board-known-gaps.md` records which published release the deletion
landed in, and the partial-supersession section above names it; neither number is restated here, because an anchor names the crate and reads
the number from `src-tauri/Cargo.toml` rather than carrying one.

**So the word that goes is "still", and the word that goes with it is "verified".** The verification was real — at the
`0.1.0` artifact the sentence names, which is the *earliest* published release the local registry holds and many releases
behind the pin this tree consumes (the count is not restated here: the registry lists only the versions this machine has
ever fetched, so it is not a census of the published series, and a number read off it would be exactly the kind of figure
this ADR's own follow-up rows exist to warn about). That is not a sloppy check, it is a check whose subject moved: the
sentence checked *the file* and concluded *the destination*, and a file is not a destination for a trait the file no
longer declares. ADR 0125 §3's corollary —
*"if you cannot quote the evidence, the sentence must lose the claim too"* — is what this paragraph executes, and it is
why the correction is a withdrawn claim rather than the token swap the 0125 carve-out permits: what is wrong is a **claim
about where a symbol lives**, not a path token. The forward-looking citation this sentence granted is withdrawn: a reader
who goes to the pin's `fulcrum:src/seams.rs` looking for `trait TaskStore` finds nothing, and the seam that decision actually
required now lives in this repository, in `agent/host_tools/`, as the partial-supersession section above already says.

**What is NOT corrected, named so nobody over-corrects it.** `StoreError` **is** in the pin's `fulcrum:src/seams.rs` — declared at
its own `pub enum StoreError` and discussed across that file's own doc comments — so the sibling claim ADR 0091 makes
about that file's error type stands, and only the `TaskStore` half of the line above is wrong. `FulcrumPersistence` and
`Dispatcher` likewise stand. And the sentence's `crates/fulcrum-core/...` addressing ruling — *"where code lived at
decision time and are left as written, per ADR 0091's amendment"* — is untouched by anything here; this section
disagrees with that addressing ruling only in the sense that it does not restate it, and it changes no address.
(That quoted clause keeps ADR 0091's own wording, which still says "amendment"; ADR 0091 is folded separately and its
ruling is unchanged by either fold.)

- Condensed to one current statement under ADR 0140 (2026-12-11); its amendment stack is absorbed here.
