# AGENTS.md

This repo is a **seven-crate Cargo workspace** powering both **Archimedes Desktop** (full coding harness, out-of-process
`--worker`) and **Archimedes Mobile** (Android/iOS — Chat and Mail only, running `CoreAgentLoop` **in-process** with no
`--worker` subprocesses):

| Crate | Path | Targets | Owns |
| --- | --- | --- | --- |
| `fulcrum-harness-core` | `crates/fulcrum-harness-core` | Desktop + Mobile | In-process `CoreAgentLoop` / `AgentLoopBuilder`, compaction, `providers` + `provider_auth` (with `KeyHelperRunner` seam), `events`, `persist`, `types`, `ids`, `core_tool` traits/registry/gate, opt-in `ask` & `manage_todo_list` |
| `fulcrum-harness-web` | `crates/fulcrum-harness-web` | Desktop + Mobile | `web_search`, `fetch_content`, `get_search_content`, search providers, SSRF-safe fetch, extractors (`pdf` feature default-on) |
| `fulcrum-harness-coding` | `crates/fulcrum-harness-coding` | Desktop only | Fs/shell tools, sandbox, `boundary`, `policy`, `permission`, `trust`, `childproc`, `hostenv`, `key_helper_runner`, `interactive` (`sudo_run`), `skills`/`agents`, `harness::{prompt, tool_specs}` |
| `fulcrum-harness-codemode` | `crates/fulcrum-harness-codemode` | Desktop only | `rquickjs` sandbox + decoupled `CodemodeHost` bridge (isolates the QuickJS C build and allocator guard) |
| `fulcrum-harness-mcp` | `crates/fulcrum-harness-mcp` | Desktop only | MCP stdio/HTTP transports, OAuth 2.1, `McpManager`, `mcp` tool, `fake_mcp_stdio_core` fixture |
| `fulcrum-harness-worker` | `crates/fulcrum-harness-worker` | Desktop only | Stdio JSONL Supervisor↔Worker protocol, `WorkerManager`, `subagent`, full desktop `AgentLoop`, `fake_worker_core` fixture |
| `fulcrum-harness` | `.` (workspace root) | Desktop only | Umbrella re-export crate preserving 100% source compatibility for Archimedes Desktop, plus `provider_auth` wrapper auto-installing `ChildprocKeyHelperRunner` |

Extracted from [`archimedes-codes/archimedes`](https://github.com/archimedes-codes/archimedes) (the desktop app, renamed
from `archimedes-codes/desktop`). It is a library family and knows nothing about windows, trays, or the UI that renders it.

## The two rules that define this workspace

1. **No code path from any crate to a desktop module.** Not a convention — `tests/boundary_pins.rs` walks every `.rs`
   file and `Cargo.toml` across all 7 crates and fails on a single reference to `tauri::`, `tauri_plugin_*`,
   `rusqlite::`, `archimedes_lib::`, `crate::config::` (outside `fulcrum-harness-web`'s own `pub mod config`),
   `crate::storage::`, or `crate::agent::`. Comment lines are stripped first, and it does **not** skip `#[cfg(test)]`.
   What the engine needs from a host arrives as a trait (`seams::{Dispatcher, FulcrumPersistence, StoreError}`,
   `provider_auth::ProviderSource`, `provider_auth::KeyHelperRunner`, `harness::Store`, `web::RenderRequester`,
   `mcp::OpenRequester`).
2. **Mobile crates stay pure.** `tests/boundary_pins.rs` asserts that `fulcrum-harness-core` and `fulcrum-harness-web`
   declare ZERO `libc`, `rquickjs`, `walkdir`, `tokio/process`, `tokio/io-std`, or desktop workspace crate dependencies,
   and that their transitive `Cargo.lock` closure excludes QuickJS, `walkdir`, and all desktop crates.

## Validation bar

The toolchain is pinned in `rust-toolchain.toml`; plain `cargo` uses it, and CI installs from that file rather than
naming a version. Do not float it — a newer rustc adds lints, and a lint CI sees that a local toolchain cannot
reproduce reddens `main`.

```bash
cargo test --locked
cargo test -p fulcrum-harness-core -p fulcrum-harness-web --locked
cargo check -p fulcrum-harness-web --no-default-features --locked
cargo clippy --all-targets -- -D warnings
cargo fmt --all -- --check
cargo check --target x86_64-pc-windows-gnu --all-targets   # the only local Windows proof available
bash scripts/check-rquickjs-allocator.sh                   # + --self-test to prove it has teeth
bash scripts/check-no-stray-processes.sh                   # + --self-test: leak guards ask per-pid, never whole-table
bash scripts/check-versions.sh                             # + --self-test: checks all 7 manifests, intra-workspace deps, Cargo.lock, and --tag
bash scripts/check-lock-yanked.sh                          # + --self-test: cargo trusts a lock it already has and never re-validates it
```

All four guards run in CI: `check-no-stray-processes.sh` runs in `ci.yml` after the test step and is **enforced on
unix only; the Windows leg is advisory** — it reports every live match and kills nothing, because no bash-accessible
mechanism there reads another process's environment to attribute it to this run. `check-versions.sh` runs in `ci.yml`'s
`scripts` job (one OS, no cargo — it is pure text tooling) and without `--tag`; the tag half of its agreement is
enforced by `release.yml`, the only place a tag exists. See *Releasing* for what that guard is for.
`check-lock-yanked.sh` runs in `ci.yml`'s `lint-test` matrix, after `cargo test --locked`, behind a `cargo fetch` —
see **`--locked` is not a yank guard** below. In every workflow the `--self-test` step runs BEFORE the live check, so a
guard that has lost the ability to fail reddens the run instead of printing a green nobody earned.

No `cargo build --all-targets` line, and that is not an oversight: `--all-targets` on the clippy and Windows checks
already builds the whole graph, and CI deliberately has **no** build step before its test step (see the
`fixture_bins` bullet below — a build step there would hide the deletion of the file the fixture tests depend on).

CI runs the full bar on **ubuntu, windows and macos**. A platform that has never been compiled is an untested
platform: this crate carries deliberate `#[cfg(unix)]` / `#[cfg(target_os = "linux")]` process hygiene, and two
real Windows-only bugs were previously caught only by the CI leg.

## Things that will bite you

**`tests/fixture_bins.rs` is part of the build contract in each fixture-owning crate, not a test that happens to be
here.** Cargo writes a package's binaries to the top of `target/debug/` only when it builds an integration-test target
for that package, and lib unit tests get no `CARGO_BIN_EXE_*` so they spawn fixtures by path. Each fixture-owning crate
carries its own `tests/fixture_bins.rs`:
- `crates/fulcrum-harness-mcp/tests/fixture_bins.rs` materialises `fake_mcp_stdio_core`
- `crates/fulcrum-harness-worker/tests/fixture_bins.rs` materialises `fake_worker_core`

Delete either file and its crate's path-resolving tests fail with `ENOENT` on any cold `target/`. That is the trap's
only witness, so **do not "fix" it by adding a `cargo build --all-targets` step before `cargo test` in CI**: a prior
build step materialises the bins regardless and hides the deletion. `ci.yml` forbids the step. A bare `cargo test` from
a cold `target/` builds both fixture binaries and passes cleanly.

**The two fixture bins are `fake_worker_core` (in `fulcrum-harness-worker`) and `fake_mcp_stdio_core` (in
`fulcrum-harness-mcp`).** Their bodies live as `#[doc(hidden)]` lib modules re-exported together under
`fulcrum_harness::fixtures::{worker, mcp_stdio}` so Archimedes Desktop's unsuffixed `fake_worker` / `fake_mcp_stdio`
bins keep sharing the same bodies.

**Why the `_core` suffix, and why it stays.** The desktop builds the same bodies under the *unsuffixed* names. While
this package was a workspace member of the desktop, both members' bins landed in ONE shared `target/debug/`, and two
members declaring a bin of the same name collide on the output filename — cargo only *warns* and **the last writer
silently wins**, so a suite can spawn the other package's fixture and never notice. That is why the names differ. The
desktop now consumes this crate as a registry dependency (a version-only `fulcrum-harness =
"X.Y.Z"` in its `src-tauri/Cargo.toml`, resolved from crates.io — measured: its `Cargo.lock`
carries `source = "registry+https://github.com/rust-lang/crates.io-index"` plus a checksum),
and **a dependency's bins are not built by the dependent**, so the
collision cannot happen from the desktop's checkout anymore. **The suffix is still load-bearing, because re-adding this
package to the desktop's `members` — a normal move for local engine work — re-arms the collision silently.** Renaming
these bins to drop the suffix is the way to reintroduce a bug that produced wrong test results with a green suite.

**`Path::is_file()` does not append `EXE_SUFFIX`; `CreateProcessW` does.** A fixture path built without the suffix
spawns fine and fails an existence check. `test_support::fixture_bin()` owns the suffix; `target_debug_dir()` names a
*directory* and must not append it.

**`env!("CARGO_MANIFEST_DIR")` depth changes between layouts** — this package is the workspace root here and was a
member inside the desktop. Never write a level-counting `.parent()` path. `target_debug_dir()` resolves from
`current_exe()` for exactly this reason.

**A source-scanning guard does not distinguish code from prose about code.** `production_region`'s own doc comment
once contained `Command::new(` and would have tripped the census's own "one `Command` constructor" invariant when the
helper moved into a non-`tests/` module. `boundary_pins` obfuscates its own needles for the same reason.

**Two scanners, not three.** `boundary_pins::strip_comments` (drops comments, whole file) and
`lint_scan::production_region` (truncates at the first item-position `#[cfg(test)]`) are **not interchangeable** —
`harness/loop.rs` carries a `#[cfg(test)]` on a `use` at line 54, so its production region is 53 lines and contains
neither `McpManager::new` site. Picking the wrong one silently changes what is policed.

**A renamed package does not move the census's root label — and if you move only half of it, the census fails loudly.**
`source_roots()` labels the engine's tree with the constant `"fulcrum-harness/"` (was `"fulcrum-core/"`), and
`assert_root_floors` pairs a tally with its floor **by that label**, so a half-moved label is caught, not tolerated.
Measured both ways: reverting only `crate_floor()`'s label fails two tests with `the census tallied
\`fulcrum-harness/\` against \`fulcrum-core/\`'s floor`; renaming both labels but leaving the per-file path constants
(`SELF`, `SUDO_EXEC`, …) on the old root fails four, because `production_region` panics on a path that names no file.
The census's claim that a stale prefix is RED rather than "0 sites, all clear" survived the rename unchanged. The label
is a label, not a derived path — `CARGO_PKG_NAME` feeds only `member_entry_names_us`, which matches `members` entries,
and those are directory paths, so the rename could not have quietly re-pointed a walk root.

**When this repo has `[workspace]` members beside the root package, `default-members` is load-bearing.** Because a
workspace root that is *also* a `[package]` makes cargo resolve `workspace_default_members` to the root package
**alone**, bare `cargo test`, `cargo clippy --all-targets -- -D warnings`, and `cargo tree -e features` (the allocator
guard) will silently skip every workspace member unless `default-members` explicitly lists `"."` and every member.
Unlike `members` (where `"."` is implicit and forbidden by `childproc`'s census matcher), `default-members` has no
implicit root entry. Keep `default-members` in lockstep with `members` whenever workspace members exist.

## The census (`childproc`)

Lives in `crates/fulcrum-harness-coding/src/childproc.rs`. A scan over production source across **all 7 workspace
crates** enforcing the child-process invariants: exactly one `Command` constructor (Invariant A), one owner of
`creation_flags` (Invariant B), closed stdin on Tool children and never on Runtime children (Invariant C), crash-log
hook hygiene (Invariant D), no `.raw_arg(` outside `childproc` (Invariant E), and process-group kills only in
`childproc` / `SudoGroupGuard::drop` (Invariant F).

It is **layout-aware** with three variants decided by two independent witnesses (manifest `[workspace]` vs filesystem
`src-tauri/src` walk):
- `Layout::FulcrumWorkspace { workspace_root }` (this repo): walks `fulcrum-harness-coding/src` + root `src/` + every
  `crates/*/src/` member declared in `[workspace] members`, asserting per-root vacuity floors (`coding`, `mcp`,
  `worker`, and `>= 1` file in every other member including mobile `core`/`web`).
- `Layout::DesktopWorkspace { workspace_root }`: ancestor `[workspace]` naming `src-tauri` — additionally polices
  `archimedes/` (`src-tauri/src`).
- `Layout::SinglePackage`: standalone crates.io archive of `fulcrum-harness-coding` — polices its own `src/` and
  asserts `desktop_tree_above().is_none()`.

A pin that passes on the broken thing is worse than no pin. When you change one, prove it with a mutation that still
compiles — hoist a value into a local, don't delete it — and report if you cannot.

### Workspace layout (`Layout A` + `default-members`)

The umbrella `fulcrum-harness` `[package]` stays at the workspace root beside `[workspace]`, with the 6 sub-crates
under `crates/fulcrum-harness-*`. Keep `"."` **out** of `[workspace] members` (cargo pulls the root package in
implicitly) and keep `"."` plus all 6 sub-crates **in** `default-members` so bare `cargo test`, `cargo clippy
--all-targets -- -D warnings`, and `cargo tree -e features` (`check-rquickjs-allocator.sh`) reach every member.

## Release profile

`[profile.release]` is copied from the desktop workspace root because cargo reads profiles from the workspace root
only; a standalone build silently gets defaults without it. `panic = "unwind"` is the ADR 0025 consequence — a Worker
panic stays in the Worker — and must never become `abort`.

## `--locked` is not a yank guard, and a release shipped four yanked versions proving it

`v0.12.9` published with `serde`, `serde_core` and `serde_derive` at `1.0.229` and
`pin-project-lite` at `0.2.17` in its `Cargo.lock` — all four yanked. This is not a new
failure: the tree had already fixed exactly it once, in `64355eb` ("chore: un-yank the
release lock"), and **PR #56 reverted it without meaning to**. Its branch was cut from
`5d4e6d1`, which already contained `64355eb`, so the branch had the fix and then moved
all four back down in its own lock edits.

**Nothing in the repo could see it, and the obvious hardening does not help.** Measured
against the exact `Cargo.lock` that shipped `0.12.9` (the yanked versions with their
correct checksums, verbatim from `a8646e7`) on a clean tree:

| Command | Result |
| --- | --- |
| `cargo check --locked` | **exit 0 — misses it** |
| `cargo metadata --locked` | **exit 0 — misses it** |
| `cargo package --list` | **exit 0 — misses it**, no yank line in stderr at all |
| `cargo update --offline --workspace` | **exit 0 — misses it**, rewrites 9 lines |
| `cargo publish -p fulcrum-harness --dry-run` | reports all four, **exit 0** |

The reason is one sentence: **cargo trusts a lock it already has and never re-resolves
it.** `--locked` asserts the lock still matches the *manifests* — it does not validate a
single third-party entry. And the yanked state is not reachable by ordinary means: cargo
itself refuses to resolve to a yanked version (`cargo update --precise 1.0.229` prints
"version 1.0.229 is yanked" and exits 1), so it can only arrive by a hand-edit or a bad
merge — after which every build path trusts the recorded checksum and ships it. The one
path that reports it is `cargo publish`, as a warning on stderr, on the exact command
that published.

So `cargo test --locked` was added to `ci.yml`, and it is worth having for what it *does*
catch — measured, planting a manifest version the lock does not carry makes
`cargo check --locked` exit 101 where a bare `cargo check` exits 0 having silently
rewritten the file. **It is not the yank guard and the two are not interchangeable.**

`scripts/check-lock-yanked.sh` is that guard. It reads cargo's own **sparse index cache**
(`$CARGO_HOME/registry/index/index.crates.io-*/.cache/<2>/<2>/<name>`, the layout keyed
by name length: `1/<n>`, `2/<n>`, `3/<first>/<n>`, else `<n[:2]>/<n[2:4]>/<n>`) rather
than the crates.io HTTP API, and both choices are load-bearing: the API is a network
dependency in a gate whose job is to run anywhere, and it makes the verdict a function of
when it ran (a version yanked today passes a run from yesterday). The cache is offline
and is the data cargo resolves against — measured, all 291 third-party locked packages
are answerable from it. Its blob is `\0`-separated JSON with cargo's ETag framing, so the
parse is per-record and keyed on each record's own `vers`: every crate in this graph has
*some* yanked version in its history, and a whole-file `grep '"yanked":true'` cannot
attribute a flag to a version.

**A cache miss is a refusal (exit 2), never a pass.** The cache only holds what cargo has
fetched, so a cold `CARGO_HOME` or a brand-new dependency has no record — reporting that
as clean would be the vacuous-green class this repo refuses everywhere else. Hence the
`cargo fetch` in front of the CI step: it makes the refusal impossible for the reason
that matters while keeping the guard honest for everyone else.

**⚠ "Is this a registry package?" is answered by `source`, never by the name.** The
first version of this guard skipped workspace members by comparing each lock block's
`name` against the manifests' `[package] name`s. That is a name-keyed skip over a
namespace where two different packages can share a name, and it fails in a way this
repo's own layout makes reachable: a member named after a crates.io package it also
depends on makes the skip swallow the member's *registry* entry too. Measured with a
fixture: the guard exited **2** — "the lock yielded no third-party packages to check" —
over a lock that was perfectly checkable, and would have kept refusing forever.

The lock already carries the real discriminator and no manifest is needed to read it.
Measured on this checkout: both workspace member blocks have **no** `source` line, and
all **291** third-party blocks have one. Keying `locked_packages` on `source` deleted
the manifest read, the derived member list, and the collision at once — and a renamed
dependency turns out not to be a case at all, because cargo normalises the rename away
and writes the lock entry under the REAL package name (measured: `real-serde =
{ package = "serde" }` produces `name = "serde"` in the lock).

The `--self-test` pins the collision as a case, and the pin was proven by reverting the
fix: with the name-based skip restored the case reddens (6 failures), with `source`
keyed it passes. A vacuity floor firing is the *safe* direction here — it refused rather
than passed — but "refuses forever over a checkable lock" is still a bug, and it is the
kind that gets an `--allow-*` flag invented for it later.

Verified by mutation, on the real cache and not only on fixtures: against the shipped
`0.12.9` lock the guard exits **1** naming all four; against today's lock it exits **0**
over 291 packages. The `--self-test` plants a fixture index in the real blob shape and
covers the clean pin, the yanked pin, the unanswered version, an empty lock, a missing
lock, a missing `--index-dir`, the member-name/registry-crate collision, and the 2- and
3-character cache-path branches. Ten cases.

**A guard added to the `lint-test` matrix runs on macOS, and that is bash 3.2.** Two
portability bugs shipped in the first version of this script and only CI found them,
because the author's shell was bash 5.3:


- `mapfile` (and `readarray`) are **bash 4+**; `macos-latest`'s `/bin/bash` is **3.2**,
  and the step's `bash scripts/…` resolves to exactly that. Rewritten as a
  while-read into a newline-joined string plus `grep -qxF`.
- `${name,,}` is **bash 4+** too. Replaced with `tr '[:upper:]' '[:lower:]'`.
- `sed -i 's/…/' FILE` is **GNU-only**. BSD sed reads `-i`'s next argument as the
  *backup suffix*, so the expression becomes the script and sed dies with
  `sed: invalid command code f`. The portable form is `sed 's/…/' F >F.tmp && mv
  F.tmp F`.

No other guard in this repo uses a bash-4 feature, which is why none of them hit this.
`check-versions.sh` DID carry three `sed -i` calls — plus a GNU-only `0,/re/` range and
an empty `s//` reuse — that would have failed the same way, invisible only because its
job is single-OS (`ci.yml`'s `scripts` job, one runner). They now go through a
`rewrite_file` helper built on `awk > tmp && mv`, and the resulting fixture trees are
byte-identical to what the `sed` calls produced (`diff -r`, not merely "the self-test
still passes"). So moving that job into the matrix is no longer a trap.

## Releasing

**The version lives in `Cargo.toml` (and any workspace member manifests) plus `Cargo.lock`.** In a multi-member
workspace, path dependencies resolve by PATH and never by version, so two members that disagree still compile and pass
every test. Even in a single-package layout, `Cargo.lock` and the release tag can drift from `Cargo.toml`. The engine
sends `env!("CARGO_PKG_VERSION")` as its `User-Agent` (`src/harness/provider/transport.rs:19`) and as MCP
`clientInfo.version` (`src/mcp/http.rs:125`), so a bump changes bytes on the wire. No test asserts the literal value —
every read goes through the macro — which is what makes a bump test-safe; a future test that hardcodes a version
number would be the first thing to break on the next bump, and that is the wrong shape of pin.

`bash scripts/check-versions.sh` is the tie. It enumerates the root `[package]` and any `[workspace] members` from the
root manifest rather than hardcoding paths, and zero version-bearing members is a refusal (exit 2), not a pass. Both
readers are `[package]`-section-aware, because `[workspace.dependencies.<name>]` puts a line-start `version` in the
same file and a naive first-match grep can report a dependency's version as the crate's own; `--self-test` plants that
decoy so the regression is caught rather than tolerated. It also checks `Cargo.lock`, whose drift cargo self-heals on
the next build but which would fail a `--locked` build on the release commit itself.

**`v0.1.0` is the first release of this repo, and the numbering restarts from the desktop's.**
The manifests carried `0.11.0` because that was the desktop's version at extraction, and one
annotated tag `v0.11.0` was pushed at `e44f382` as a pre-T9 bisect boundary. Both are
superseded: the desktop app is at `0.11.x` and this engine is not, and continuing to inherit
the desktop's number would make the two repos' `0.11.0` mean different trees. `v0.11.0` is
deleted from the remote so there is one version line, not two that sort in the wrong order.
The tag message's own words already said it was "a legibility marker, not a semver contract",
so nothing pinned by it breaks: the desktop's `src-tauri/Cargo.toml` pins by `rev`, and a rev
pin is unaffected by a tag being deleted or renumbered.

**The version is now load-bearing in a way it was not, and that is the point.** The desktop
consumes the crate by **version**: `archimedes/src-tauri/Cargo.toml` carries a plain
`fulcrum-harness = "X.Y.Z"` with no `rev` and no `tag`, and its `Cargo.lock` resolves that
from the crates.io index. So a published version is not a nicety and a bump is not
documentation — a BREAKING release that is not published leaves the desktop on the old
number and structurally unable to take the change, because a version requirement can only
match a published version. (The older prose in this file and in the README describes the
desktop as pinned by `rev = "40-hex-chars"`; *that* is the stale half. It was true when the
extraction landed and the move to a registry pin superseded it. The `tag` + `version` form
below is a THIRD option that the rename made unsafe, not the present state of the consumer.
Deliberately no number is written here: the consumer's pin moves on every release and a
number in this file would be a second, unfalsifiable copy of it.)

The `tag` + `version` form is what cargo honours only when the tagged manifest carries that
version, which makes the tag and the manifests one contract — and that is why
`check-versions.sh --tag vX.Y.Z` is the first step of `release.yml` and not a nicety: a tag
outrunning the files produces a pin nothing can install.

**`--tag` is weaker than that sentence implies, and `v0.1.0` proves it.** The flag parses the
version out of the tag's *name* and compares it to the agreed manifest version; it never reads
the tagged commit's manifest. So it cannot see a tag whose tree declares a **different package
name**. Measured today: `bash scripts/check-versions.sh --tag v0.1.0` prints
`versions match: 0.1.0` and exits **0**, while `v0.1.0` points at `ae1fe97` — an ancestor of
PR #17, whose `Cargo.toml` still says `name = "fulcrum-core"`. A consumer using the intended
pin form fails at resolution instead: `fulcrum-harness = { git = "…", tag = "v0.1.0",
version = "0.1.0" }` gives `error: no matching package named \`fulcrum-harness\` found`.
Loud, and correct to be loud, but the guard that claims to prevent it passes. Do not treat a
green `--tag` as proof that a tag is installable; it proves a version *number* agrees. The fix
for a pre-rename tag is a **new tag on a post-rename commit**, never a repoint of a released
one — repointing is exactly what the ancestry gate exists to forbid.

**What `release.yml` publishes: a GitHub release and its notes, and nothing else.** There is
no build stage and no artifact upload, deliberately — no consumer installs a binary today (the
desktop takes the engine as a **crates.io source dependency**, not an executable), and an
unsigned tarball that looks like a supported install channel is worse than none. `cargo publish` is also not part of
the workflow, but the engine **is** on crates.io now: `fulcrum-harness` 0.1.0 was published by
hand from `b52ce68`, and that name is burned permanently — crates.io supports neither rename nor
delete, the same property that made `fulcrum-core` unusable. Note the bare forms are NOT free — `fulcrum` is a
profiler crate and `fulcrum-core` is a seven-crate "Fulcrum AI agent framework" family — which
is what the rename moved off; see *The name* in the README. Publish all 7 crates in strict topological DAG order (waiting for crates.io index propagation between layers):

```bash
cargo publish -p fulcrum-harness-core
cargo publish -p fulcrum-harness-web
cargo publish -p fulcrum-harness-codemode
cargo publish -p fulcrum-harness-coding
cargo publish -p fulcrum-harness-mcp
cargo publish -p fulcrum-harness-worker
cargo publish -p fulcrum-harness
```

`bash scripts/check-versions.sh` enforces that all 7 `[package] version` fields, every intra-workspace `fulcrum-harness-* = { version = "...", path = ... }` dependency line, `Cargo.lock`, and (on release) `--tag vX.Y.Z` all carry the exact same version before publishing.

**Verifying a publish: extract the `.crate` OUTSIDE any repo, or you get a false failure.** The five
census tests named in *The census* above are layout-aware, and `cargo publish --dry-run` only
*compiles* the package — it never runs its tests. Extracting `target/package/fulcrum-harness-*.crate`
into `target/package/` and running `cargo test` there gives **1410 passed / 5 failed**, all five
`childproc::tests::production_*` / `the_two_layout_witnesses_agree`, panicking that the manifest graph
says "workspace MEMBER" while `…/src-tauri/src` is not a directory — because the packaged copy sits
*under the real repo*, so `declaring_workspace_root`'s ancestor walk finds this repo's own
`[workspace]` manifest. The identical tree extracted to a path with no ancestor workspace gives
**1415 passed / 0 failed**. The artifact was never broken; the test location was. A pin that fails on
a fine thing teaches the same lesson as one that passes on a broken thing: measure the consumer's
condition, not the nearest convenient directory.

Two other publish facts worth not rediscovering: `--dry-run` never reaches crates.io's **server-side**
checks, so an invalid `categories` slug uploads-fails while the dry-run is clean (check slugs against
`https://crates.io/api/v1/categories` — `development-tools::testing` and `web-programming::http-clients`
do NOT exist; the engine's four were checked), and cargo **strips `[workspace]` and prunes the lock**
when packaging. The workflow's two jobs are to refuse a version the tree does not carry, and to
create the release. Its `workflow_dispatch` mode rehearses the gate on a branch and creates
nothing — and it prints that it created nothing, so a green rehearsal is never mistaken for a
shipped release.

Two provenance gates run before a release object can exist, both cheap and both about a tag
nobody intended to ship: the tag must be **annotated** (`git cat-file -t` answers `tag`, not
`commit` — this asserts the skill's `git tag -a` rule instead of trusting it), and the tagged
commit must be **reachable from `origin/main`**, so a release is a commit the merge bar already
proved. Not "check the tagged commit's CI status": that gate reddens forever the day someone
adds a workflow that does not run on tag pushes, where the ancestry check gets the same
guarantee without depending on the workflow list staying still.

**Skill-executable step** (the `release` skill reads this file at Step 1 and applies release
instructions at Step 5, so this is written to be executed, not just read): after the skill's
automated bump, run `bash scripts/check-versions.sh` from the repo root and require it to
print `versions match: X.Y.Z` before tagging. The bump commit covers **the manifest(s) and
`Cargo.lock`** — `cargo check` refreshes the lock, and committing it in the same commit is
what the guard then proves. The values stay bare `X.Y.Z`, no `v` prefix (the tag carries the
`v`; the check rejects a `v`-prefixed manifest version because the two are not
interchangeable).

**Skill-executable final step — write the release notes.** `release.yml` puts GitHub's
*generated* notes on the release (`--generate-notes`, at creation, for the tag being created),
so what remains — and what no workflow can do — is notes a person would read. The generated
list is squash-merged PR subjects with `by @user` suffixes: accurate, and not the release text.
Group by what a consumer would notice (New / Fixed / Changed), drop internal-only entries
(`docs`, `chore`, CI, test-only), keep the PR links for what stays, and open with the one
change worth upgrading for. `gh release edit vX.Y.Z --notes-file /tmp/notes.md`.

The desktop's copy of this ceremony ends with an updater manifest (`latest.json`) and a
signature-completeness gate. **Neither exists here and no step for them should be copied
over**: there is no Tauri bundle, no `.sig`, and no `tauri-plugin-updater` client reading a
manifest. `release.yml`'s last step flips the draft and nothing follows it.
