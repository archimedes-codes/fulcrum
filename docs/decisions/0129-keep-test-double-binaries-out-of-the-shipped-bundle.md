---
status: accepted
date: 2026-12-03
superseded-by:
---

# Keep test-double binaries out of the shipped bundle with a default-on `required-features` gate

## Context

`tauri build` bundles **every** Cargo bin target of the app package. In the pinned
`tauri-cli` the list is built by `interface/rust.rs`'s `get_binaries`, which reads the
manifest's `[[bin]]` entries and then **also scans `src-tauri/src/bin/`**, adding anything
it finds; the macOS bundler copies every returned entry into
`Fulcrum.app/Contents/MacOS`, the deb into `/usr/bin`, the NSIS installer likewise.

This repo keeps two test doubles in `src-tauri/src/bin/`: `fake_mcp_stdio.rs` (an MCP
server fixture) and `fake_worker.rs` (the Worker protocol fixture, ADR 0025). Neither is
reached by any non-test code path — `fake_worker`'s consumers are `env!("CARGO_BIN_EXE_…")`
in seven integration targets, and `fake_mcp_stdio`'s only desktop consumer is a
`#[cfg(test)]` path in `commands/settings.rs`. Both were nevertheless installed on every
user's machine:

```
$ dpkg-deb -c Fulcrum_0.16.0_amd64.deb | grep usr/bin
-rwxr-xr-x  410288  usr/bin/fake_mcp_stdio
-rwxr-xr-x 31831568 usr/bin/archimedes
-rwxr-xr-x  906960  usr/bin/fake_worker
```

Two facts made this survive every release up to and including v0.16.0. Nothing asserted
the bundle's contents, and the build was **green** — cargo happily produces those binaries,
so no step had any reason to notice. The defect surfaced only as a side effect of adding
the macOS universal row: `--target universal-apple-darwin` makes `tauri-cli` `lipo`-merge
**only the main binary** (`interface/rust/desktop.rs:166-197`), so the fixture bins are
never written to the universal out-dir that `binary_path()` resolves them under, and the
build fails with `failed to copy binary from …/target/universal-apple-darwin/release/fake_mcp_stdio`.
Linux and Windows passed because a single-triple build writes all three binaries where the
bundler looks. **A latent packaging defect was therefore hiding behind a passing build on
two of three platforms, and the first configuration that could not hide it looked like a
macOS-signing bug.**

## Decision

Gate both fixtures behind a **default-on** feature, declared on an **explicit `[[bin]]`
entry**:

```toml
[[bin]]
name = "fake_mcp_stdio"
path = "src/bin/fake_mcp_stdio.rs"
required-features = ["test-doubles"]

[[bin]]
name = "fake_worker"
path = "src/bin/fake_worker.rs"
required-features = ["test-doubles"]

[features]
default = ["test-doubles"]
test-doubles = []
```

`tauri build` then excludes both; `cargo test` is unchanged. Two guards hold the shape:
`scripts/check-bundle-fixtures.sh` (manifest, platform-independent, in CI's fast
`Shell scripts` job) and the `release.yml` step *Assert no test double is in the bundle*
(artifact, opens the `.deb` and walks the `.app`).

## Why the shape is this specific, and not obvious

The gate works through an asymmetry in `tauri-cli` that is easy to break by "tidying":

- **`default = ["test-doubles"]` does not defeat the exclusion during a build.**
  `get_binaries` checks `required_features_enabled(&options.features)` — the **literal**
  `--features` flag list, never cargo's resolved set. The only code that expands `default`
  into that list is `rust.rs`'s `dev_options`, and its two call sites are `dev` and
  `mobile_dev`, **not** `build`. So `tauri build` passes no `--features` at all,
  `options.features` is empty, and both bins land in `disabled_bins`. Meanwhile cargo's
  own resolution *does* honour `default`, so the developer-facing `cargo test` still
  builds both fixtures. **The two consumers read different feature sets, and the fix
  depends on that divergence.**
- **The `[[bin]]` blocks are load-bearing, not documentation.** `get_binaries` re-adds a
  scanned `src/bin/` file unless the name also appears in `disabled_bins`, and that vector
  is populated **only while iterating the manifest's `[[bin]]` list** (`matches_src_bin`).
  A fixture dropped into `src/bin/` with no declaration is auto-discovered and therefore
  always bundled, whatever it looks like it needs. This is the regression most likely to
  recur — someone adds a third fixture beside two gated examples and the gate silently
  does nothing — so the manifest guard exists specifically to refuse it.
- **`tauri build` still *compiles* both fixtures.** Default features are on for the
  compile step; only the bundler's list excludes them. Verified end-to-end on this branch:
  `target/release/` contains `archimedes`, `fake_mcp_stdio` and `fake_worker`, while the
  deb it produced contains only `usr/bin/archimedes`. So the change costs a little build
  time and buys a clean artifact; it is not a dead-code elimination.

## Evidence

- New `.deb` (this branch, `tauri build --bundles deb`): `usr/bin/archimedes` only.
- Control `.deb` (released v0.16.0): all three, so the release step's assertion has teeth
  and is not vacuously green.
- `cargo test`: 1413 passed, 0 failed. All seven `CARGO_BIN_EXE_fake_worker` integration
  targets pass (`harness_dispatch_native`, `harness_loop_subagents_db`,
  `harness_subagent_dispatch`, `harness_subagent_worker`, `ipc`, `worker_stderr`,
  `worker_stdin`), as does `commands::settings::tests::test_mcp_server_a_valid_stdio_entry_reports_the_tool_count`,
  which spawns `target/debug/fake_mcp_stdio` by path.
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` (0 warnings),
  `pnpm build`, and every `scripts/*.test.sh` harness exit 0.
- No test was lost: the branch changes **zero `.rs` files**, and **no `#[cfg(feature = …)]`
  attribute exists anywhere in this crate's sources or tests** — the single textual match
  for `cfg(feature` in `src-tauri/` is a `///` doc comment in `commands/key_focus.rs`
  describing the upstream `unstable` feature, not an attribute — so adding a feature cannot
  add or remove a test name. This is a structural argument, preferred here to a count diff
  over identical sources.

## Consequences

- `cargo test --no-default-features` now **fails loudly** — the seven integration targets
  panic with `fixture binary missing at …`. Nothing in this repo runs that command (no
  `--no-default-features` appears in any workflow, the Makefile, or any script). It fails
  at runtime rather than compile time because `env!("CARGO_BIN_EXE_…")` resolves the path
  whether or not the binary is built; measured on a scratch crate with a cold `target/`.
  A silent pass was the worse alternative.
- `tauri build --features test-doubles` deliberately puts them back. That is the opt-in
  spelling for anyone who needs a bundle containing the fixtures.
- The universal macOS build from ADR 0128 works without a lipo shim for the fixtures,
  because there is nothing left to copy.
- Already-installed copies of the two fixtures on user machines from v0.16.0 and earlier
  are **not** removed by the update: the updater replaces the app bundle, and the deb's
  `/usr/bin/fake_*` files are not tracked for deletion by a newer package version of the
  same name. A user who wants them gone deletes them by hand.

## Alternatives rejected

- **`lipo`-merge the fixture bins into the universal out-dir** (a `beforeBundleCommand`).
  Ships today and makes macOS match Linux and Windows, but it *preserves* the defect — the
  installer keeps installing a mock MCP server and a mock worker into the user's PATH. It
  was the tempting fix because it is ten lines and unblocks the release; it is the wrong
  fix because it treats the symptom that exposed a real packaging bug.
- **Move the fixtures to a sibling workspace crate.** `CARGO_BIN_EXE_<name>` is
  **package-local** — a test in a dependent crate cannot resolve it — which is the already
  recorded reason `bin/fake_worker.rs` lives in this package (its own module header, and
  `tests/harness_dispatch_native.rs`). Moving them breaks all seven integration targets.
- **Delete the fixtures from the bundle post-hoc** in `beforeBundleCommand`. Rejected
  before it was written down: the hook runs *before* bundling, so it cannot remove anything
  from an artifact that does not exist yet, and making it delete `src/bin/` files would
  destroy the sources the tests need.
- **`[[bin]] required-features` with the feature *off* by default.** This is the shape that
  first looks cleaner and is actually worse: every developer command and every CI step
  would need `--features test-doubles`, and forgetting it silently skips seven integration
  targets rather than failing. Default-on keeps `cargo test` correct by default and pushes
  the failure into the one command nobody runs.

## Guards, and what each one cannot see

`scripts/check-bundle-fixtures.sh` reads the **manifest**, so it certifies the declaration
and is platform-independent; if a future `tauri-cli` changes how `get_binaries` derives its
list, the guard stays green while the artifact regresses. The `release.yml` step reads the
**bytes** — it opens the `.deb` with `dpkg-deb -c` and walks the macOS `.app` — but cannot
open the Windows `.exe` or the `.rpm` without `7z`/`rpm2cpio`, which are not guaranteed on
the runner. Neither is a substitute for the other. A loose-file `find` alone would have been
worse than either: on Linux and Windows the binaries live *inside* the installer, so such a
find certifies a broken build.

While this was being written the manifest guard itself was wrong twice, and both failures
are recorded in its comments because both are the permanently-green class: a `[[bin]]`
header also matches the "next table" rule in its own awk, so only the **last** block was
ever returned and the guard called a correct manifest a shipping bug; and the main-binary
check incremented a `failures` counter that no exit path read, so it printed `error:` and
exited 0. Both were caught by `--self-test`, which is why the guard ships with one.
