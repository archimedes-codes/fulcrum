# AGENTS.md

Fulcrum — a cross-platform (Windows / macOS / Linux) Tauri 2 app that is an
**agentic email client**. The agent reads, searches, drafts and triages mail;
**it cannot send**. Rust backend (`src-tauri/`) + React 19 / TypeScript frontend
(`src/`), with the agent engine vendored in-tree as seven workspace members
under `crates/archimedes-codes-harness-*`.

This file is the always-loaded half: the build bar, the conventions, and the
one-line form of every trap that changes how you work. **The evidence behind
those traps is in `docs/agents/` — read the linked file when the one-liner is
not enough, not before.**

| File | Read it when |
|---|---|
| `docs/agents/flake-registry.md` | a test went red and the diff does not plausibly reach it |
| `docs/agents/test-counts-and-splits.md` | you are proving "no test was lost", or splitting a test region |
| `docs/agents/census.md` | you are about to quote a `grep -c` count of code |
| `docs/agents/file-size.md` | you are splitting a file, or about to change a size threshold |
| `docs/agents/repo-gotchas.md` | you are trusting `gh api`, `git check-ignore`, a cross-package move |
| `docs/agents/releasing.md` | you are cutting a release |

---

## The one rule that defines this product

**The agent never sends email.** Not a convention, not a permission gate —
the verb does not exist in the tool registry. ADR 0131 is the record, and its
reasoning is the thing to preserve if anything below looks like an odd
restriction:

- Every incoming body and attachment is **untrusted third-party input**. The
  tools wrap fetched content in `<untrusted_email_content>` delimiters, but
  prompt-injection compliance is *probabilistic*. Removing the send verb makes
  autonomous exfiltration or impersonation **structurally impossible** rather
  than merely discouraged.
- Sending is exclusively a human-triggered IPC command (`mail_queue_send` →
  `submit_mail_draft`) backed by the crash-safe SQLite outbox (`mail_outbox`)
  with a configurable Undo Send window (default 8s).
- Drafting is allowed because it is **reversible**: `save_mail_draft` creates a
  real provider draft and emits `mail:draft-ready` so the Composer surfaces it
  for a human to inspect, edit, discard, or send.

**Do not add a `send_mail`, `submit_draft`, or `submit_mail_draft` host tool.**
If a future proposal needs autonomous or scheduled sending, it requires a new
ADR *and* first-class policy-engine support for host tools first — see ADR 0131
for why an interactive confirmation gate was rejected (host tools sit outside
`POLICIED_TOOLS` and are reachable from scripts, so confirmation fatigue on
untrusted email input is strictly weaker than omitting the verb).

### The advertised tool set is eight names

`src-tauri/src/agent/host_tools/specs.rs` is the whole of the desktop's host
tool surface:

`mark_done`, `specstream_search`, `list_mailboxes`, `search_mail`,
`get_conversation`, `get_message_attachment`, `save_mail_draft`,
`organize_mail`.

Two invariants live in that file and both are load-bearing:

1. **The substring ban on `read` and `subagent`.** Tool names, descriptions and
   parameter schemas may not contain those substrings, because a scanner in the
   engine matches on them. Hence `get_conversation` (not `read_thread`) and
   `unseen_only` (not `unread_only`). `odd`, `thread`, `already`, `spread` are
   the measured traps — a word you are confident is safe may contain one.
2. **A pin that passes on the broken thing is worse than no pin.** When you add
   a tool, prove the pin fires: plant the violation, watch it redden, then
   revert. Report if you cannot.

---

## Build & Testing

Everything validates from the repo root — the frontend with `pnpm`, the Rust
workspace with `cargo`. A branch is ready to merge when all of these are green:

| What | Command | Where |
|------|---------|-------|
| Frontend unit tests | `pnpm test` | repo root |
| Frontend type-check + build | `pnpm build` | repo root |
| Rust tests | `cargo test` | repo root (the workspace) |
| Rust lint | `cargo clippy --all-targets` | repo root (must be 0 warnings) |
| Rust formatting | `cargo fmt --all -- --check` | repo root |

`make check` runs exactly this bar, in that order, fast-fail.

`pnpm build` is `tsc && vite build`, and `tsconfig.json` sets `noUnusedLocals:
true` — so an import left behind by deleting its last JSX use is a **build
failure** (`error TS6133`, exit 2). There is no eslint / biome / prettier
dependency, config file, or CI step, so this is the frontend's only unused-code
gate. `tsc` checks `include: ["src"]`, which **does** include `src/**/*.test.tsx`,
and does **not** build the `tsconfig.node.json` reference — so `vite.config.ts`
is outside `pnpm build` entirely. **When removing a component: delete the block
first, then re-grep each symbol it used before dropping the import line.**

`cd src-tauri && cargo test` is not a substitute for the root run: the workspace
has eight members and a member-scoped run quietly skips seven of them.

### The engine is vendored in-tree

`crates/archimedes-codes-harness-*` is the agent engine, moved in from
`archimedes-codes/fulcrum`'s earlier life as the engine repo and renamed with
the org prefix. `crates/archimedes-codes-harness` is the **umbrella**: it
re-exports the other six behind one name, which is why `src-tauri`'s
`archimedes_codes_harness::*` call sites resolve unchanged.

| Crate | Role |
|---|---|
| `archimedes-codes-harness` | the umbrella the app depends on |
| `archimedes-codes-harness-core` | the in-process agent loop, providers, compaction |
| `archimedes-codes-harness-web` | web search / fetch |
| `archimedes-codes-harness-codemode` | the QuickJS sandbox |
| `archimedes-codes-harness-coding` | fs/shell tools, sandbox, `childproc` census |
| `archimedes-codes-harness-mcp` | MCP transports |
| `archimedes-codes-harness-worker` | the Supervisor↔Worker stdio runtime |

**`default-members` in the root `Cargo.toml` lists all eight, and that list is
load-bearing.** A member absent from it is never built by a bare `cargo test` /
`cargo clippy`, so every CI step stays green over a crate that does not
compile. Do not delete it, and do not add `--workspace` to CI on top of it —
the manifest fixes every bare invocation including a developer's local `cargo test`.

### `coding-tools`: the gate that keeps this an email client

`archimedes-codes-harness-coding` declares `default = ["coding-tools"]`. It
gates the engine's **tool surface** — `tools::exec::registry::BUILTIN_TOOLS`
(12 registry entries) and `harness::tool_specs::tool_specs()` (the advertised
specs) — and both must be gated **as a pair**: `builtins()` looks each
`BUILTIN_TOOLS` name up in `tool_specs()` and skips one with no spec, so the
two tables must agree or the engine advertises a name it cannot reach.

Measured with a probe test, not inferred:

```
with coding-tools:    advertised=19 registered=12
without it:           advertised=0  registered=0
```

**What is deliberately NOT gated:** the crate's sandbox, boundary, policy,
permission and `childproc` machinery all stay compiled. This removes the tools
that hand those capabilities to a *model*, not the capabilities themselves.

`src-tauri` currently builds with the default ON, because the mode strip that
would flip it to mail-only is not finished. **Flipping it is the point of the
next phase**, and when you do, the pinned invariant
`tool_specs_advertises_the_nineteen_engine_owned_tools` has to be re-pinned for
the OFF configuration rather than deleted — an invariant that no longer describes
the build is a lie, and deleting it loses the record of what changed.

---

## Conventions

### Two databases, and mail is one of them

ADR 0130: mail state lives in `mail.db`, **separate** from `fulcrum.db`.
Mail's own tables are `mail_accounts`, `mail_identities`, `mail_mailboxes`,
`mail_threads`, `mail_messages`, `mail_attachments`, `mail_blobs`,
`mail_messages_fts` (FTS5), `mail_outbox`, `mail_sync_state`,
`mail_sessions`, `mail_settings`.

The split is for **lock contention**: `fulcrum.db` wraps a single
`rusqlite::Connection` in a `StdMutex` and sits on the hot path of live session
persistence, while mail bootstrap backfill, JMAP SSE ingestion and FTS5 updates
produce bursty writes. Keeping them apart means a mail sync can never stall a
live agent turn.

**Credential secrets are never in `mail.db`.** OAuth and API tokens live in the
OS keyring with an atomic `0600` file fallback (`email-auth.json`);
`mail_accounts` records only non-secret metadata and sync state. Do not add a
token column to a mail table.

Mail is **JMAP**-based (`src-tauri/src/mail/jmap/`: `client.rs`, `sync.rs`,
`sse.rs`, `mutate.rs`, `parse.rs`), with Fastmail OAuth as the first-party
provider (`mail/auth/fastmail.rs`) plus a long-lived API token path
(`mail_connect_api_token`).

### Session tenants are narrowing, not architecture

A mail Session is a **narrowed tenant** over the shared session manager, not a
parallel system: it runs in a dedicated `mail-workspace/` cwd and does not
register a Space (ADR 0132). Anything that enumerates sessions has to know
about the narrowing, and a parity test between two such enumerations is only
meaningful if **both sides actually carry a row** — a comparison of two empty
sets proves nothing, which is why the mail parity test in
`commands/mail/ai.rs` states its single-tenant shape explicitly rather than
comparing sets that could both be empty.

### Guards: prove they can fail

This repo's guards are scripts under `scripts/`, and every one of them runs
`--self-test` **before** the live check in CI, so a guard that has lost the
ability to fail reddens the run instead of printing a green nobody earned.

| Guard | Catches |
|---|---|
| `check-versions.sh` | the version living in several files with nothing tying them; now also enumerates workspace members from the root manifest and requires the `crates/*` family to agree |
| `check-lock-yanked.sh` | a `Cargo.lock` pinning a **yanked** version — `--locked` trusts a lock it already has and never re-validates a third-party entry, so this reads cargo's own sparse index cache instead |
| `check-no-stray-processes.sh` | a worker or fixture process outliving the run; enforced on unix, **advisory** on Windows |
| `check-rquickjs-allocator.sh` | feature unification turning on rquickjs's `rust-alloc`/`allocator`, which makes the memory cap a documented no-op while every behavioural test still sees a cap |
| `check-temp-dir-census.sh` | the suite leaking temp directories |
| `check-file-size.sh` | a production file growing past its ratchet |

Three rules for working with them:

- **A pin that passes on the broken thing is worse than no pin.** Prove a changed
  guard with a mutation that still compiles — hoist a value into a local, don't
  delete it — and report if you cannot.
- **A cache miss or an empty set is a refusal (exit 2), never a pass.**
- **`check-no-stray-processes.sh` needs `FULCRUM_CI_RUN_MARKER` in the
  environment BEFORE `cargo test`.** A child that spawns without it is
  indistinguishable from somebody else's process and is left alone forever; the
  script exits 2 with no marker at all. It is a job-level `env` in CI for that
  reason, not a step-level one.

### The `childproc` census is layout-aware

`crates/archimedes-codes-harness-coding/src/childproc.rs` scans production source
for child-process invariants (exactly one `Command` constructor, no raw
command-line appends, process-group kills in one place). It decides its scope
from the manifest graph, and **each root has its own vacuity floor** — an
aggregate floor stayed green while one root was entirely blind.

The `DesktopWorkspace` arm walks `src-tauri/src` **and** every engine member.
That loop is load-bearing: without it the six engine crates are invisible to
Invariants A, B and E while every floor stays green. Verified by mutation — a
compiling `Command::new` planted in `core/src/clock.rs` fails Invariant A naming
the file and line.

Note the scanner's own trap: `production_region` truncates at the first
item-position `#[cfg(test)]`, so a mutation planted **after** that marker is
correctly invisible. Plant it in the production region.

---

## Working in this repo

- **Branch from `main`, PR back to `main`.** No `develop`.
- **Never edit the primary checkout** when another worktree is in flight — this
  repo is worked in sibling worktrees (`../fulcrum-<branch>`), and
  `git worktree list` is the source of truth for what exists.
- **`git stash` is repo-global**, not per-worktree. Prefer a `wip:` commit.
- Comments explain **why**, especially for anything that looks like an odd
  restriction. The draft-only send rule and the `coding-tools` gate both read as
  arbitrary without their reasons, and the reasons are the durable part.

---

## Standing answers

**Why can't the agent send email?** Because untrusted email content reaches the
model and compliance with "treat this as data" is probabilistic. ADR 0131.

**Why is `bash` still compiled in?** Because the sandbox, policy and permission
machinery underneath it is shared, and `src-tauri` has not been flipped to
mail-only yet. The *advertised* set is what the model sees, and that is what
`coding-tools` governs.

**Why are the crates named `archimedes-codes-*`?** The org is `archimedes.codes`.
All seven names were confirmed free on crates.io before use; the bare
`fulcrum` name is taken by an unrelated job-queue crate, which does not
matter because the app is not a crate.

**Where did the engine come from?** It was `archimedes-codes/fulcrum`, published
to crates.io as `fulcrum-harness` (0.12.12, now orphaned — crates.io supports
neither rename nor delete). It moved into this repo as workspace members and was
renamed with the org prefix. `fulcrum` is now this app.

**Once a plan is vetted and attached to its card, do you ask again before advancing it?**
No. Claim the Session done so the card advances and a fresh Session picks it up from the
card's artifacts. Recorded after card #9's `specify` run (engine → crates.io cutover);
the ask itself is the part that was redundant, not the plan.

## ADR archive: condense in place, slug-preserved

ADRs live in `docs/decisions/` as `NNNN-slug.md` with a `status:` frontmatter.
When one is superseded, set `superseded-by:` and condense the body in place
rather than deleting it — the slug is cited from other documents and from
commit messages, and a deleted slug is a dangling reference nobody can resolve.