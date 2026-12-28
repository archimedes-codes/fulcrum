# AGENTS.md

Fulcrum — a cross-platform (Windows / macOS / Linux) Tauri 2 app that is an
**agentic email client**. The agent reads, searches, drafts and triages mail;
**it cannot send**. Rust backend (`src-tauri/`) + React 19 / TypeScript frontend
(`src/`), with the agent engine consumed from crates.io as **six
`archimedes-codes-harness-*` registry dependencies** at an exact pin
(`=0.12.12`). They are built, not vendored: their sources are not in this
checkout and `-p` cannot select them.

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
| `docs/agents/repo-gotchas.md` | you are trusting `gh api`, `git check-ignore`, a cross-package move, or a runner label |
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

### Manually running the paid macOS CI leg

Ubuntu and Windows run on normal PR events. The dedicated
`.github/workflows/macos-ci.yml` workflow runs macOS automatically when a PR is
opened and on main pushes; later PR commits skip it. The new workflow must reach
main before its `pull_request_review` trigger is dependable. To start macOS
manually, open the PR's **Files changed** tab, choose **Review changes → Comment**,
enter exactly `/run-macos`, and submit the review. Do not use **Approve** or an
ordinary conversation comment.

The workflow runs only for an `OWNER`, `MEMBER`, or `COLLABORATOR` reviewing the
current PR head in the same repository. The explicit operator `danielcherubini`
is also allowed when that review has the `CONTRIBUTOR` association; other
`CONTRIBUTOR` users are not allowed. An approval, an old-head review, a fork PR,
or another comment body does not start it. A skipped macOS check is not proof
that the macOS tests ran. Paid-runner prerequisites remain a human-admin
responsibility.

`pnpm build` is `tsc && vite build`, and `tsconfig.json` sets `noUnusedLocals:
true` — so an import left behind by deleting its last JSX use is a **build
failure** (`error TS6133`, exit 2). There is no eslint / biome / prettier
dependency, config file, or CI step, so this is the frontend's only unused-code
gate. `tsc` checks `include: ["src"]`, which **does** include `src/**/*.test.tsx`,
and does **not** build the `tsconfig.node.json` reference — so `vite.config.ts`
is outside `pnpm build` entirely. **When removing a component: delete the block
first, then re-grep each symbol it used before dropping the import line.**

Run `cargo test` from the **repo root**, not from `src-tauri/`. With one member the
two commands resolve the same package set — cargo finds the workspace root from a
member directory, so even `[profile.release]` still applies there (verified:
`cargo metadata --no-deps` from `src-tauri/` reports the repo root as its
`workspace_root`) — so this is no longer about coverage today. It is about the shape
you will be in the day a second member appears: a member-scoped run is the thing that
reports a green bill of health while skipping crates it never built, and the root run
is the one CI takes, the one `default-members` was written for, and the one that keeps
meaning something then. Keep running it from the root so the habit does not have to be
unlearned.

### The engine is six registry dependencies

The agent engine is **not in this checkout**. `src-tauri` depends on the six
`archimedes-codes-harness-*` sub-crates from crates.io at an exact pin
(`=0.12.12`), and each call site names the sub-crate that **declares** the module
it reaches into. There is no umbrella any more: the old re-export layer is what let
an app name a module without knowing its owner, and `check-versions.sh` refuses a
lock in which anything resolves to it.

| Crate (pinned `=0.12.12`) | Role |
|---|---|
| `archimedes-codes-harness-core` | the in-process agent loop, providers, compaction, `provider_auth` **store** |
| `archimedes-codes-harness-web` | web search / fetch |
| `archimedes-codes-harness-codemode` | the QuickJS sandbox |
| `archimedes-codes-harness-coding` | fs/shell tools, sandbox, boundary/policy/permission |
| `archimedes-codes-harness-mcp` | MCP transports and OAuth |
| `archimedes-codes-harness-worker` | the Supervisor↔Worker stdio runtime; re-exports the `harness` namespace the desktop imports |

Two consequences worth writing down before you go looking for code:

- **Read engine behaviour in the published crate's sources at the pinned version**,
  never in this tree: `~/.cargo/registry/src/*/archimedes-codes-harness-<crate>-0.12.12/`.
  A citation into `crates/…` in an old document names a path that no longer exists.
- **`archimedes` is the engine's publishing home**, not this repo. Measured: all six
  tarballs carry `.cargo_vcs_info.json` naming sha1
  `fdbfae962a9d74a4a84f31aa98a30941d67191d4` at
  `path_in_vcs: crates/archimedes-codes-harness-<crate>`, and that commit **does not
  exist here** (`git cat-file -t` fails on it). So the engine you build against came
  from the sibling repo, the fork is not maintained in this tree, and anything you
  would want changed in it is an `archimedes` change.

**`default-members` in the root `Cargo.toml` is a one-line invariant, and keep it
explicit even at one member.** `members` and `default-members` both name
`["src-tauri"]`. The RULE is unchanged and only the count moved: **a member absent
from `default-members` is never built by a bare `cargo test` / `cargo clippy`**, so
CI reports a green bill of health over a crate it never compiled. With a second
member one day, it goes in **both** lists or it is not built by CI. Do not delete
`default-members`, and do not add `--workspace` to CI on top of it — the manifest
fixes every bare invocation including a developer's local `cargo test`, and on a root
manifest that is not a package the two would agree anyway.

The `[profile.release]` block stays in the ROOT manifest for the same reason it
always did: cargo reads profiles from the workspace root only, and moving it into
`src-tauri/Cargo.toml` draws "profiles for the non root package will be ignored".
**But it is not confined to the app either.** A dependency's profile comes from the
profile table of the manifest that started the build, and it reaches dependencies:
measured by `cargo clean -p`-ing one of the six pins and re-running `cargo build
--release -v`, every `archimedes-codes-harness-*` unit compiles with **this**
manifest's `-C codegen-units=1 -C opt-level=3 -C strip=symbols`. Editing this block
changes how the engine is compiled. Two settings are app-only, for two reasons:
`lto` reaches only the final binaries (cargo will not LTO a dependency's library
unit, and the engine's Worker is a separate process, not a unit linked into this
binary), and `panic` is this manifest's own choice — a probe with `panic = "abort"`
propagated `-C panic=abort` to the dependency and the binary alike with no warning,
so nothing forces `unwind` on you here. The `archimedes` workspace applies to nothing
in this build: it builds nothing, and this repo builds the six crates from this
manifest.

### `coding-tools`: the gate that is NOT selectable, and why that matters

The engine's **coding tools** — `bash`, the file read/write/edit tools, the shell —
sit in the advertised surface this app serves to the model today. That is a **known
gap, not a design**, and the reason it is still open is a packaging fact, not a
decision anyone took here.

The published crate says **nothing** of the kind — 0 hits for `default-features` (in
either spelling) and 0 for `coding-tools` across its 46 files, and `BUILTIN_TOOLS`
(`src/tools/exec/registry.rs:536`) carries **no doc comment at all**: the very next
line is the table literal. The sentence this section used to quote was **this repo's
own**, in the vendored copy that no longer exists — `88f506f6` added a real
`coding-tools` pair-gate to the vendored crate along with that comment, `350035d`
deleted the vendored tree, and the comment went with it. Do not go looking for it in
a registry dependency: there was never a sentence there to be stale.

Measured against the published `archimedes-codes-harness-coding` **0.12.12**, not
inferred from this repo's history:

```
Cargo.toml:        no top-level [features] table at all
                   (`grep -c '^\[features\]'` → 0; other crates' manifests DO have one)
src/:              `grep -rn coding-tools` → no hits
scratch probe:     advertised=19 registered=12  with `default-features = false`
cargo add:         "…depends on archimedes-codes-harness-coding with feature
                   coding-tools but archimedes-codes-harness-coding does not
                   have that feature"
```

Read that probe line as "the defaults are all there is": with `default-features =
false` cargo removes nothing, because the published manifest declares no features to
remove. The old two-row `with / without` measurement cannot be reproduced against the
registry at all — there is no `without` row.

So **there is no OFF configuration reachable from a registry dependency.** The six
pins in `src-tauri/Cargo.toml` deliberately pass no `default-features` flag, which
preserves today's behaviour exactly; the mail-only build stays impossible until
`archimedes` ships a crate carrying the gate. Nobody dropped that gate, and no
maintainer ever decided against it: **this repo wrote it.** `88f506f6` added the
gate to the vendored crate — the reference implementation is `main`-reachable and is
the shape to start from — and `350035d` deleted the vendored tree when Fulcrum moved
to registry dependencies, so the property was lost at a cutover rather than refused
upstream. Archimedes' own history never carried it: `git log -S coding-tools main`
there is empty, and `88f506f6` is not an ancestor of its `main`. So the ask is
**a feature to write, not a gate to restore**, and it is still the precondition for
the whole mail-only strip. One caveat worth writing down, because the same pickaxe
will find it: the one ref carrying `coding-tools` in archimedes is a **local,
unpushed** `feature/email-client` branch, which is not a public artefact and
therefore not evidence of any upstream decision.

The gate's shape, for when it does come back. This much is true of the engine's own
**source** — the vendored copy carried it and the published manifest has no trace of
it — so it is worth keeping written down:

- It gates the **tool surface** — `tools::exec::registry::BUILTIN_TOOLS` (12 registry
  entries) and `harness::tool_specs::tool_specs()` (the advertised specs) — and both
  must be gated **as a pair**: `builtins()` looks each `BUILTIN_TOOLS` name up in
  `tool_specs()` and skips one with no spec, so the two tables must agree or the
  engine advertises a name it cannot reach.
- **What is deliberately NOT gated:** the crate's sandbox, boundary, policy,
  permission and `childproc` machinery all stay compiled. The gate removes the tools
  that hand those capabilities to a *model*, not the capabilities themselves — which
  is why "the sandbox is still in the binary" is not evidence the strip happened.

**The invariant, and the trap in it.** `tool_specs_advertises_the_nineteen_engine_owned_tools`
is a `#[cfg(test)]` test **inside the `coding` crate** — it does not run from this
repo's `cargo test` and `#[cfg(test)]` does not survive into a dependency, so it has
no subject here any more. What this repo *does* pin is the same 19 from the desktop
side, in `src-tauri/src/agent/host_tools/tests/surface.rs`, and it is pinned
**against the published crate's ungated behaviour**: the composed advertised set
(engine `tool_specs()` ++ the desktop's host specs) is asserted by name, with the
engine half measured at 19. Re-pin that file if the engine's table moves. Do **not**
"re-pin it for the OFF configuration": there is no OFF configuration to pin, and a
test written against a feature that cannot be selected passes on nothing.

Note also that the engine-side `childproc` census lived in that same crate's
`#[cfg(test)]` module and left with the vendoring — see
`docs/agents/repo-gotchas.md` §*The engine's half of the `childproc` census is
GONE*, which is where the coverage loss is recorded.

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
| `check-versions.sh` | the app version living in three files with nothing tying them, plus the **engine family**, which is now read out of `Cargo.lock` rather than enumerated from the root manifest's `members`: a floor of 6 resolved `archimedes-codes-harness*` packages, each one carrying a `source` line (a `source`-less block is a PATH dep and is refused), the whole family agreeing on ONE version, and `src-tauri/Cargo.toml`'s pins agreeing with what the lock resolved — which is judged on the FORM of the requirement, so every `archimedes-codes-harness*` pin must be exactly pinned (`=X.Y.Z`, or `==X.Y.Z`) and a caret, a tilde or any other range is refused outright: a range admits several versions, so there is no single one for the lock to agree with. Anything that resolves to the umbrella is refused; a lock missing while the manifest asks for the family is a refusal, never a pass |
| `check-lock-yanked.sh` | a `Cargo.lock` pinning a **yanked** version — `--locked` trusts a lock it already has and never re-validates a third-party entry, so this reads cargo's own sparse index cache instead |
| `check-rquickjs-allocator.sh` | feature unification turning on rquickjs's `rust-alloc`/`allocator`, which makes the memory cap a documented no-op while every behavioural test still sees a cap |
| `check-temp-dir-census.sh` | the suite leaking temp directories |
| `check-file-size.sh` | a production file growing past its ratchet |

Four rules for working with them:

- **A pin that passes on the broken thing is worse than no pin.** Prove a changed
  guard with a mutation that still compiles — hoist a value into a local, don't
  delete it — and report if you cannot.
- **…and the mirror of that: a guard whose INPUT is always missing passes too.**
  The rule above is about a check that cannot fail. This one is about a check that
  can, and has nothing to check. `scripts/install.sh` verified the release key's
  fingerprint and refused every install for a release, because the `curl` that was
  supposed to download the key had gone missing in a restructure — the comparison
  ran against an absent file, read "unreadable", and correctly refused. **All 52
  test cases stayed green**: a real-run case stubbed `gpg` to return a FIXED wrong
  fingerprint, so it never looked at the file, and a wrong-key assertion is
  satisfied by an absent key exactly as well as by a genuine mismatch. Found by
  running the installer against the live v0.2.2 release, not by a test (#76). The
  cure is a stub that DERIVES its answer from the input rather than returning a
  constant: no file, no fingerprint, refusal.
- **A cache miss or an empty set is a refusal (exit 2), never a pass.**
- **A leaked process is a HANG to catch, not a leftover to scan for.** The
  stray-process census (`check-no-stray-processes.sh`, 4,085 lines) was deleted:
  the runner is ephemeral so a leaked worker dies with the VM, there is no
  self-hosted runner here for one to outlive, and on Windows it was advisory
  already. `timeout-minutes` on the `cargo test` steps is the guard that matters,
  sized from measurement. Do not reintroduce a census without a self-hosted
  runner to justify it.

### The `childproc` census covers `src-tauri/src` — and nothing else

There is one child-process guard left, and it is narrow:
`src-tauri/tests/childproc_census.rs`, invariant A ("exactly one `Command`
constructor"), scoped to `src-tauri/src` and excluding `**/tests/` and
`**/tests.rs`. It is anchored on `CARGO_MANIFEST_DIR` + `src`, so it survived the
engine's move to registry deps untouched.

**What it does NOT cover, and why nothing reddens when that changes:** the
layout-aware half of the census lived inside
`archimedes-codes-harness-coding`'s own `#[cfg(test)]` module, and `#[cfg(test)]`
does not survive into a dependency. Its per-root vacuity floors (the `mcp_floor`
and `worker_floor` that named engine crate directories) and its `DesktopWorkspace`
arm — which walked `src-tauri/src` **and every engine member** — are gone with the
vendored tree. Invariants **B** (raw command-line appends / a second owner of
`creation_flags`), **C** (tool children start at EOF, i.e. `tools/exec/**`) and **D**
(the crash-log module resolves no data dir) are engine-side concerns about
engine-side files, now policed only by the engine's own CI in `archimedes`. (B and C
were already deliberately not ported to the desktop side — B has zero desktop sites,
and a guard over an absent construct cannot fail.) Coverage shrank from **seven
engine crates plus the desktop to the desktop alone**; no guard here reports that
shrink.

Read `docs/agents/repo-gotchas.md` §*The engine's half of the `childproc` census is
GONE* before you believe a green `cargo test` about child processes — it carries the
measured floors, the two wrong counts in the test's own comments, and where the lost
invariants live.

---

## Working in this repo

- **Branch from `main`, PR back to `main`.** No `develop`.
- **Never edit the primary checkout** when another worktree is in flight — this
  repo is worked in sibling worktrees (`../fulcrum-<branch>`), and
  `git worktree list` is the source of truth for what exists.
- **`git stash` is repo-global**, not per-worktree. Prefer a `wip:` commit.
- Comments explain **why**, especially for anything that looks like an odd
  restriction. The draft-only send rule and the absence of a `coding-tools` gate
  both read as arbitrary without their reasons, and the reasons are the durable
  part.

---

## Standing answers

**When an implement run is finished and its PR has been opened/pushed, do you call `mark_done`?** Yes. Opening the PR is the delivery, even while it is unmerged; merging is a separate later decision. Measure and report CI state without treating pending CI as a reason to leave the Session open. This repository rule supersedes the generic unmerged-PR wrap-up restriction for this workflow.

**Does the `finish` session merge while CI is still pending?** No. Its `check-pr` step must keep checking pending or in-progress CI until it reaches a terminal state, rather than stop with `BLOCKED` just because checks are pending, but without starting an unbounded polling loop. Once CI is green, continue the merge workflow; if CI fails, report the failure. This governs the later `finish` session waiting for CI before merging, not opening the PR (which the implement session marks done).

**Why can't the agent send email?** Because untrusted email content reaches the
model and compliance with "treat this as data" is probabilistic. ADR 0131.

**Why is `bash` still compiled in?** Because the sandbox, policy and permission
machinery underneath it is shared with the tools that must stay, and because the
strip that would remove the tools is not reachable: the published
`archimedes-codes-harness-coding` 0.12.12 has **no `coding-tools` feature at all**
(see the section above), so there is no OFF build to select. The *advertised* set
is what the model sees, and it is today the published crate's ungated **19** engine
tools plus the desktop's **eight** host tools, composed
(`builtins() ++ host_entries`) and pinned by name in
`src-tauri/src/agent/host_tools/tests/surface.rs`. `coding-tools` is the gate that
*would* narrow that set — nothing about it is governed by that feature today.

**Why does the debug log read `ARCHIMEDES_DEBUG`?** Because the engine is a shared
dependency published from `archimedes` and it owns its identity strings; parameterizing
them is an API change across six crates. Fulcrum adapts (Decision D1). The old
`FULCRUM_DEBUG` is GONE, not merely unused — the engine reads one name and there is no
shim — and MCP OAuth state moved into the engine's DATA directory (`<data dir>/archimedes/mcp-auth.json` — the engine calls no `dirs::config_dir()` at all, so there is no engine config directory to find).

That is only half of what moved, and the other half is the one that breaks a
sign-in rather than a log file. The published engine also resolves
`provider_auth::store::auth_file_path()` to
`<data_dir>/archimedes/provider-auth.json`, where the vendored tree said `fulcrum`
(verified against the registry tarball at
`core/src/provider_auth/store.rs:155`). So:

- **Existing OAuth / CLI-SSO / OIDC credentials at the old `fulcrum` path ARE migrated** —
  `src-tauri/src/agent/provider_auth/migrate.rs` copies (never moves, never deletes) both stranded files
  (`provider-auth.json`, `mcp-auth.json`) into `<data_dir>/archimedes/` on first launch,
  gated on destination-absence, and verifies each copy by re-reading it and comparing key
  sets; the old files are kept. No re-authentication. Retirement condition and rationale:
  [ADR 0145](docs/decisions/0145-migrate-the-stranded-credential-store-and-document-the-two-directory-install.md).
- **The app now spans two per-app directories.** `src-tauri`'s own state —
  `fulcrum.db`, `diagnostics.log`, and the **Supervisor's** `crash-*.log` — still
  resolves to the `fulcrum` directory, because those paths are this repo's and not
  the engine's (`supervisor.log` is the engine's debug log, so it lives under
  `archimedes/` with the credentials). `crash-*.log` is the one exception, and it is
  split by **shape**: the Workers' crash logs resolve under `archimedes/`, because the
  engine's worker crate hands the injected hook `base.join("archimedes")` while the
  Supervisor's hook is installed on `base.join("fulcrum")` — the full occupant lists,
  both directions, are in [ADR 0145 §5](docs/decisions/0145-migrate-the-stranded-credential-store-and-document-the-two-directory-install.md#5-why-fulcrums-own-directories-stay-under-fulcrum). Do not "fix" that by renaming the engine's directories.

**Why can't we turn off the coding tools?** The published
`archimedes-codes-harness-coding` 0.12.12 has no `coding-tools` feature — it has no
`[features]` table at all. Measured, not assumed. The mail-only strip needs a republish
first (Decision D2).

**Why are the crates named `archimedes-codes-*`?** The org is `archimedes.codes`.
All six names were confirmed free on crates.io before use; the bare
`fulcrum` name is taken by an unrelated job-queue crate, which does not
matter because the app is not a crate.

**Where did the engine come from?** It is `archimedes`'s engine: six crates
published from the sibling `archimedes` repository as
`archimedes-codes-harness-<crate>` (0.12.12, `repository` pointing at
`github.com/archimedes-codes/archimedes`), and `fulcrum` **consumes** them from
crates.io at an exact pin. It was once `archimedes-codes/fulcrum`, published as
`fulcrum-harness` (0.12.12, now orphaned — crates.io supports neither rename nor
delete); it was vendored into this repo as `crates/*` and then taken back out.
The provenance is measured, not assumed: every one of the six tarballs carries
`.cargo_vcs_info.json` naming sha1 `fdbfae962a9d74a4a84f31aa98a30941d67191d4`,
an `archimedes` commit that **does not exist in this repository**
(`git cat-file -t` fails here). So there is no fork to reconcile in this tree —
read engine behaviour in the registry sources, and raise engine changes in
`archimedes`. `fulcrum` is this app.

**Once a plan is vetted and attached to its card, do you ask again before advancing it?**
No. Claim the Session done so the card advances and a fresh Session picks it up from the
card's artifacts. Recorded after card #9's `specify` run (engine → crates.io cutover);
the ask itself is the part that was redundant, not the plan.

**When a run's tasks are all complete, what happens next?** The review loop — review the
integrated diff, fix what it finds, then deliver — and it delivers by **opening a PR**,
never by merging in-session. Recorded after card #9's `implement` run; the standing keys
are `after-tasks: review-loop` and `delivery: open-pr`.

**So does `delivery: open-pr` mean a PR is never merged?** No — the two keys govern
different sessions, and reading them as one key is what forces an unnecessary ask.
`delivery: open-pr` binds the session that **wrote** the work: it opens the PR and stops.
`merge-mode: pr-then-merge` binds the session that was **asked to land it** (`finish`): the PR
is the deliverable, so merging it is the deliverable being completed, not a second delivery
being invented. The prohibition is on an implement session collapsing "deliver" into
"open-and-merge" in one breath; it is not a standing ban on merging a green PR. Recorded after
card #9's `finish` run, where the two readings collided over PR #62.

`merge-mode: pr-then-merge` is the repo's value. A PR exists → validate and merge it; no PR
exists → still ask, because that is a different situation, not the same one.

### Standing keys

Pre-answered decisions for agent sessions in this repo. One fork per line:
`<key>: <value>`. An agent holding a key here acts on it and says so in one
line instead of asking. Legal keys and values:
`~/.agents/skills/research/guides/guide-standing-answers.md` — a value that is not
legal there is ignored, not guessed. The prose above is the *reasoning*; the lines
below are the *values*.

```
approval: auto-approve
```

`approval: auto-approve` is deliberately the only key recorded here. It pre-answers the
human approval gates (`specify`'s HARD BREAK, `research`'s Phase 4), and it does NOT
cover a card's forward transition — that ask is the one fork the registry leaves
uncovered, so it is still asked. `tracker-mirror` is also unset on purpose: this repo
has no tracker named in `AGENTS.md`, and `git remote` is not a substitute for one.

## ADR archive: condense in place, slug-preserved

ADRs live in `docs/decisions/` as `NNNN-slug.md` with a `status:` frontmatter.
When one is superseded, set `superseded-by:` and condense the body in place
rather than deleting it — the slug is cited from other documents and from
commit messages, and a deleted slug is a dangling reference nobody can resolve.