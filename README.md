# The engine that runs an Archimedes agent session.
![](https://img.shields.io/badge/rust-1.99-pin?style=flat-square)
![](https://img.shields.io/badge/license-MIT-blue?style=flat-square)

`fulcrum-harness` is a seven-crate Rust workspace powering both **Archimedes Desktop**
(full coding harness with out-of-process `--worker` supervision) and **Archimedes Mobile**
(Android/iOS Chat & Mail running `CoreAgentLoop` **in-process** with zero subprocess,
filesystem-coding, MCP, or QuickJS dependencies).

It was extracted from
[`archimedes-codes/archimedes`](https://github.com/archimedes-codes/archimedes)
(the desktop app, renamed from `archimedes-codes/desktop` after this extraction). The
umbrella `fulcrum-harness` `[package]` stays at the **repo root** beside `[workspace]`,
re-exporting the full desktop surface for 100% source compatibility, while the six
focused sub-crates live under `crates/fulcrum-harness-*`.

## Why it is a separate crate

The desktop is a Tauri app, and the engine spent its whole life inside it. That
was never a boundary the code respected — until it was made one deliberately.

The rule now enforced by tests, not convention: **`fulcrum-harness` has no code path
to a desktop module.** Nine boundary pins assert it, and the main one walks every
`.rs` file in the crate and fails on a single reference to `tauri::`,
`rusqlite::`, `crate::config::`, `crate::storage::`, or `archimedes_lib::`
(comment lines are stripped first, so the pin reads code, not prose). What the
engine cannot do itself arrives as a trait the desktop implements:

- **`ProviderSource`** (`provider_auth/budget.rs`) — the engine asks for provider
  configuration and per-session budget; it never opens the settings file or the
  credential store.
- **`FulcrumPersistence`** and **`Dispatcher`** (`seams.rs`) — durable state and
  subagent dispatch, handed back to whoever owns them.
- **`Store`** (`harness/store.rs`) — the frame/row persistence the engine needs, as
  a trait, so the storage layer stays where it lives.

Filesystem and process effects are *inside* this crate (`fs_backend`, `childproc`),
not a seam — they are the engine's own job. `rusqlite` is not a dependency of this
crate, and a pin fails the build if it ever is.

## Build

The toolchain is pinned in [`rust-toolchain.toml`](rust-toolchain.toml) — plain
`cargo` uses it, and CI installs from the same file rather than naming a version.

```bash
cargo test          # the engine's suite needs no build step first
```

> [!IMPORTANT]
> **`tests/fixture_bins.rs` is part of the build contract, not a test that happens
> to be here.** Cargo writes a package's binaries to `target/debug/<name>` — rather
> than only `target/debug/deps/<name>-<hash>` — when it builds an integration-test
> target, and `tests/fixture_bins.rs` is that target for this package. A lib's unit
> tests get no `CARGO_BIN_EXE_*`, so a great many tests resolve the two fixture
> binaries *by path* through `test_support::fixture_bin()` / `target_debug_dir()`,
> and the file's existence is what puts those binaries where they look.
>
> **A bare `cargo test` passes from a cold target dir — do not build first.**
> Deleting `tests/fixture_bins.rs` is what makes this trap loud: without it, the
> path-resolving fixture tests fail with `ENOENT` on a cold `target/` dir.
>
> So CI has no `cargo build --all-targets` step before the tests, deliberately, and
> adding one is the way to make this trap silent: a build step materialises the bins
> regardless, so the suite would stay green after the file was deleted. The failure
> is meant to be loud. See the note in `.github/workflows/ci.yml`.

## The fixture binaries

The engine spawns two out-of-process test fixtures, and both are built from this
package:

| Binary | Speaks | Used for |
| --- | --- | --- |
| `fake_worker_core` | the Worker protocol (`hello`/`ready`, frames, `close` → exit 0, a `prompt` of `__crash__` → exit 137) | worker/supervisor lifecycle tests |
| `fake_mcp_stdio_core` | JSON-RPC over stdio, three canned tools | MCP client tests |

Their bodies live in `src/fixtures/` as ordinary library code, and each binary is
a three-line `main` over one of them. The desktop package builds its own copies
under the unsuffixed names `fake_worker` / `fake_mcp_stdio`, because
`CARGO_BIN_EXE_<name>` is package-local and the desktop's integration tests
resolve them by that name.

> [!WARNING]
> Those two packages must not declare a bin of the **same name**. Cargo only
> *warns* about the output-filename collision in a shared `target/debug/`, and the
> last writer silently wins — so a test suite can end up spawning the other
> package's fixture. That is why the crate's names carry `_core`.

## Tests

`cargo test` runs the engine's lib tests plus the integration targets (`tests/fixture_bins.rs`
and `tests/worker_log_summary.rs`). Two of the engine's guards are worth knowing about
before you trip them:

- **`boundary_pins`** — the dependency-direction pins described above. It does not
  skip `#[cfg(test)]` code, because a test-only import is still an edge. It walks
  `{CARGO_MANIFEST_DIR}/src` and reads `{CARGO_MANIFEST_DIR}/Cargo.toml`.
- **`childproc`'s source census** — a scan over the crate's production source that
  enforces the child-process invariants (one `Command` constructor, no raw command
  lines, process-group kills in one place). It is layout-aware: it works both as a
  workspace member and as a standalone package, and it **fails loudly** rather than
  quietly policing less when it cannot resolve a root. Being layout-aware, it is the
  reason this repo's layout is fixed — `AGENTS.md` has the finding.

## The name (and why it changed)

This package was `fulcrum-core` through T5–T9 and is `fulcrum-harness` from the
rename onward. The family prefix is `fulcrum-harness-` and the suffix after it names
each sub-crate.

**Why the old name had to go — this half is measured.** `fulcrum-core` is taken on
crates.io, and not by a squatted empty crate: `fulcrum-core`, `fulcrum-assets`,
`fulcrum-guard`, `fulcrum-memory`, `fulcrum-messaging`, `fulcrum-providers`,
`fulcrum-tools` — seven crates described as *"Fulcrum AI agent framework — … module"*,
all published 2026-02-25, one version each, ~28 downloads. crates.io is
first-come-first-served, crate deletion is not possible, and the squatting clause in
its Terms of Use reaches only names held *"without any genuine functionality"*, so
neither taking it nor waiting it out is available. `-core` had also stopped describing
the member, which owns the worker, the provider auth flows and the MCP client.

**Why this name, and not a brand prefix — recorded because it was re-litigated once
already.** Leaving `fulcrum-core` was forced (it is taken, see above). Choosing
`fulcrum-harness` was not: it was free, **and so was the whole family under it** — all
14 probes (`fulcrum-harness-{tools,providers,memory,guard,assets,messaging,core,engine,worker,sandbox,auth,web,mcp,codemode}`)
came back unclaimed, against 6 of 6 TAKEN at the bare `fulcrum-{…}` level. The squat
bites only at the bare name. So the prefix below was a genuine free choice, and these
are the measurements behind making it:

- **A `fulcrum-codes-` prefix (matching the `archimedes-codes` org) was tried and
  reverted.** It rested on owning the `fulcrum.codes` domain, and that domain is **not
  available to register** — per the project owner's registrar check; it could not be
  verified independently from this box, since `.codes` is absent from the IANA RDAP
  bootstrap and port 43 is blocked here.
- **`-codes` has no precedent as a crate suffix**: 0 crates among the top-100 registry
  results for "codes", against `-core` 52, `-engine` 18, `-harness` 15. The only crate
  actually named `codes` is a CBC-XOR cipher, so `fulcrum-codes-tools` reads as a
  character-encoding toolkit.
- The API Guidelines' one explicit suffix rule — no `-rs`/`-rust`, *"Every crate is
  Rust!"* — targets suffixes that restate what the registry already knows. Publisher
  identity is exactly that: crates.io carries it in `owners` and shows it on the crate
  page. `fulcrum-harness` says what it does; a publisher prefix says who shipped it.
- The org analogy inverts. `archimedes.codes` → `archimedes-codes` → repo
  `archimedes-codes/fulcrum`, and the **artifact** there is `fulcrum` — the org name
  does not propagate into artifacts in the existing setup. Followed strictly it yields
  `fulcrum`, which is the profiler crate.
- The mechanism that would actually give a publisher-enforced family is **RFC 3243
  namespaces** (`fulcrum::harness`). Accepted in 2022, still unimplemented as of the
  2026 project goals ("needs contributor"), and it needs the root name — which is taken.

`fulcrum-harness` and the `fulcrum-harness-*` family were all free when this was first
written. **`fulcrum-harness` 0.1.0 is now published on crates.io, so that name is
burned permanently** — crates.io has no rename and no delete, which is the very
property that made `fulcrum-core` unusable. The rest of the `fulcrum-harness-*` family
is still unclaimed.

`CONTEXT.md` defines **Agent harness** as the model loop + tool registry + persistence +
provider integration, and lists **Agent** under *Avoid* for it — "a harness *runs* the
agent; it is not the agent".

**The name is on the wire, so this was not a cosmetic change.** `env!("CARGO_PKG_NAME")`
is not read anywhere in the tree, but `env!("CARGO_PKG_VERSION")` — which the rename
left alone — is the engine's `User-Agent` and MCP `clientInfo.version`.
`scripts/check-versions.sh` enumerates members from the root manifest rather than naming
them, so it follows package/workspace changes automatically.

**What a consumer must do, measured against a scratch two-repo tree:**

| Situation | Result |
| --- | --- |
| Existing pin left alone (`fulcrum-core = { tag = "v0.1.0" }`) | **Keeps working.** A tag's manifest is frozen at that commit, so the rename on `main` cannot reach it. `cargo tree -i fulcrum-core` still prints the `git+…?tag=v0.1.0#<sha>` source. |
| Dep line renamed, tag NOT bumped | **Hard error**, `no matching package named \`fulcrum-harness\` found` — the tag's manifest still declares `fulcrum-core`. Loud, not silent. |
| Stale local `[patch]` naming `fulcrum-core` | **Hard error**, `patch location … does not contain packages matching \`fulcrum-core\``. This is the one that bites locally rather than in CI, because the live `.cargo/config.toml` is gitignored — fix the key in `<consumer>/.cargo/config.toml` too. |

## Consuming it

Two channels exist now, and they are not interchangeable:

```toml
# crates.io — the published release
fulcrum-harness = "0.1.0"

# or git, pinned to a commit
fulcrum-harness = { git = "https://github.com/archimedes-codes/fulcrum", rev = "<pinned-rev>" }
```

The registry route is verified end to end, not assumed: a scratch crate depending on
`fulcrum-harness = "0.1.0"` resolved from the sparse index, compiled, and ran
(`SessionId::mint()`), and docs.rs renders the rustdoc.

**And it is the route the real consumer takes.** Archimedes Desktop pins
`fulcrum-harness` by **version** in `src-tauri/Cargo.toml` — no `rev`, no `tag` — and its
`Cargo.lock` resolves the crate from `registry+https://github.com/rust-lang/crates.io-index`
with a checksum. So the crate's version number is a live dependency edge, not a label: a
BREAKING release that is never published is a change the desktop cannot take at any version.
(Older prose in this file and in `AGENTS.md` says the desktop compiles the engine from
source as a **git** dependency pinned by `rev`. That was the state at extraction and it is
superseded — the consumer's manifest is the authority, and it says crates.io.) The
consequence for a release is that the bump and the publish are one obligation, not two:
`cargo publish -p fulcrum-harness` is what makes `0.8.0` reachable, and the desktop's pin
moves with it.

**A pre-rename git pin keeps working only if you leave the dep line alone.** Measured
against two scratch consumers at `rev = "ae1fe97"`, which predates PR #17:

| Dep line | Result |
| --- | --- |
| `fulcrum-core = { git = "…", rev = "ae1fe97" }` | **Works** — `Checking fulcrum-core v0.1.0 (…?rev=ae1fe97#ae1fe970)` |
| `fulcrum-harness = { git = "…", rev = "ae1fe97" }` | **Fails** — `error: no matching package named \`fulcrum-harness\` found` |

A rev freezes the manifest at that commit, so the *name in your dep line* has to match
the name that commit declares. Renaming the dep line and keeping an old rev is the
combination that breaks.

**Do not use `tag = "v0.1.0"` with a `version` field.** The plan to move the desktop
from `rev` to `tag` + `version` runs into the rename: `v0.1.0` points at `ae1fe97`, an
**ancestor** of PR #17, whose manifest still declares `name = "fulcrum-core"`. Measured
against a scratch consumer:

```
fulcrum-harness = { git = "…", tag = "v0.1.0", version = "0.1.0" }
error: no matching package named `fulcrum-harness` found
```

Loud, not silent — but it will bite the first person who tries the intended pin form.
The fix is a **new tag on a post-rename commit**, not a repoint of `v0.1.0`; moving a
released tag is exactly what the ancestry gate in `release.yml` exists to prevent.

`scripts/check-versions.sh --tag v0.1.0` does **not** catch this. It compares the tag's
*name* against the agreed manifest version and never reads the tagged commit's
manifest, so it printed `versions match: 0.1.0` (exit 0) over a tag whose tree names a
different crate. Same vacuous-pass family as `-p`'s subtree form and a blind census
root: the guard proves the thing it can see, which here is a string in a ref name.

For working on the engine and its consumer at the same time, put a `[patch]` in the
**consumer's** `.cargo/config.toml` (not here — a patch on the dependency's own side
does nothing for its consumers):

```toml
# <consumer>/.cargo/config.toml
[patch."https://github.com/archimedes-codes/fulcrum"]
fulcrum-harness = { path = "../fulcrum" }
```

## Layout

The workspace root is the umbrella `fulcrum-harness` package (re-exporting the full
desktop surface), with six focused sub-crates under `crates/`:

```
Cargo.toml                           workspace + umbrella `fulcrum-harness` package
src/
  lib.rs                             umbrella re-exports for Archimedes Desktop
  provider_auth.rs                   desktop facade auto-installing ChildprocKeyHelperRunner
tests/
  boundary_pins.rs                   workspace-wide desktop-edge & mobile-purity pins
  desktop_compat.rs                  compile-time & smoke pin for Archimedes Desktop API surface
crates/
  fulcrum-harness-core/              [Desktop + Mobile] CoreAgentLoop, providers, provider_auth,
                                     compaction, events, persist, types, ids, core_tool, ask/todo
  fulcrum-harness-web/               [Desktop + Mobile] web_search, fetch_content, get_search_content,
                                     SSRF-safe fetch, extractors (`pdf` feature default-on)
  fulcrum-harness-coding/            [Desktop] fs/shell tools, sandbox, boundary, policy, permission,
                                     childproc census, hostenv, interactive/sudo_run, skills/agents,
                                     harness/{prompt, tool_specs}
  fulcrum-harness-codemode/          [Desktop] rquickjs sandbox + CodemodeHost bridge
  fulcrum-harness-mcp/               [Desktop] MCP stdio/HTTP transports, OAuth 2.1, McpManager,
                                     fake_mcp_stdio_core + tests/fixture_bins.rs
  fulcrum-harness-worker/            [Desktop] stdio JSONL Supervisor↔Worker runtime, subagent,
                                     desktop AgentLoop, fake_worker_core + tests/fixture_bins.rs
```

### Consuming on Mobile (Android / iOS)

Mobile apps depend directly on `fulcrum-harness-core` (and optionally
`fulcrum-harness-web`, with `default-features = false` if PDF extraction is not needed):

```toml
fulcrum-harness-core = "0.12.12"
fulcrum-harness-web = { version = "0.12.12", default-features = false }
```

Use `fulcrum_harness_core::AgentLoop::builder(...)` to register app-provided host tools
(Mail/Chat), optional `web_tools(...)`, and optional `.with_ask(...)` /
`.with_manage_todo_list(...)`, then drive `loop_.run()` in-process.
