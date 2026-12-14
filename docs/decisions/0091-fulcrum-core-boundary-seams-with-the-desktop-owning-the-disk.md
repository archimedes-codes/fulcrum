---
status: accepted
date: 2026-11-04
superseded-by:
---

# fulcrum-core's boundary: seams over moves, with the desktop owning the disk

T5 lifted the agent harness out of the desktop binary into `crates/fulcrum-core` — the crate
`fulcrum-daemon` (T9) will link it, and a daemon has no `tauri`, no `settings.json` and no
`storage::Db`. The crate therefore may not name a desktop module, in either direction of
convenience. This ADR records how the boundary was drawn, because the interesting part is not
what moved: it is the four kinds of thing that could not, and what each became instead.

**The rule. A module moves only if the crate needs it; a thing the crate needs but cannot hold
becomes a seam; a thing that holds a desktop type splits in two.** A plan's file list is an
estimate — the closure is what compiles. Three claims in T5's own plan turned out to be wrong
against the tree, and each was caught by measuring before implementing rather than by the
compiler afterwards (see *Corrections* below).

## What the crate may not reach, and what each became

Four desktop surfaces are unreachable from the crate. Each got the same treatment: the *shape*
crosses, the *substance* stays.

1. **The store (`storage::Db`).** `DbError` wraps `rusqlite::Error`, so it cannot cross. The
   crate declares `StoreError { Io, Json }` (`crates/fulcrum-core/src/seams.rs:90`) and the
   desktop maps `DbError::Sqlite(_) → StoreError::Io` at the boundary. `trait Store` and
   `NoopStore` live in the crate (`crates/fulcrum-core/src/harness/store.rs:61,101`);
   `SessionStore(Arc<Db>)` and its `impl Store` stay desktop
   (`src-tauri/src/agent/harness/store.rs:76,78`) and re-export the crate types, so every
   pre-existing desktop spelling still resolves. `worker/store.rs`'s `impl Store for IpcStore`
   is desktop for the same reason and will move with the worker in T8.

2. **Settings on disk.** `Settings` and `FontSettings` moved into the crate as plain DTOs
   (`crates/fulcrum-core/src/config_types.rs:265,216`) — all sixteen fields are `std`/`serde` or
   already-crate types. **`load_settings` did not move, and no crate file may read
   `settings.json`.** The type lives in both places; the file lives in one. Changes flow one way,
   by push: the desktop reads disk, then hands the harness a `DesktopConfig`
   (`crates/fulcrum-core/src/worker_types.rs:242-246` — `file_policy`, `web`, `mcp_servers`,
   `agent_overrides`, `providers`) through `AgentLoop::set_desktop_config`
   (`src-tauri/src/agent/worker/core.rs:363`). **The desktop drives; the crate never pulls.**
   This is what lets `harness/launch.rs:108,431` take a `Settings` in production without the crate
   owning a config file.

3. **Opening a browser (`open.rs`, which is `tauri`).** `trait OpenRequester` is held by the MCP
   manager and injected at construction (`crates/fulcrum-core/src/mcp/mod.rs`). S3 made one
   mistake worth keeping as a lesson: it wired `crate::open::desktop_open_requester()` *inside*
   `AgentLoop::new`, which compiled only because `harness` was still desktop — the right seam, on
   the wrong side of the boundary. S5a corrected it: `AgentLoop::new` takes the
   `Arc<dyn OpenRequester>` (`crates/fulcrum-core/src/harness/loop.rs:699`), stores it, and
   `set_desktop_config` re-uses the stored one rather than building a default.

4. **Sessions and subagent dispatch.** `trait FulcrumPersistence` and `trait Dispatcher`
   (`seams.rs`) are the surfaces; `fulcrum:src/persist.rs` holds an `Arc<dyn FulcrumPersistence>`, not an
   `Arc<Db>`, and `fulcrum:src/subagent.rs` dispatches through `Dispatcher`, not `WorkerManager`. Both
   implementations stay desktop through T8.

## Re-export, not duplicate

Desktop paths must keep resolving or the move is a rewrite of 193 call sites. Every moved module
is re-exported at its old path — the module *and* its named symbols (`src-tauri/src/agent/mod.rs`,
`harness/mod.rs`). Where a module only partly moves, the desktop keeps a real file of that name
holding the unmovable half and re-exporting the movable one: `harness/trust.rs` keeps
`SqliteTrustSource(Arc<Db>)` and re-exports `TrustSource` + `StaticTrustSource`;
`agent/provider_auth/mod.rs` keeps everything except `headers`, which is re-exported from the
crate as `provider_headers`. **`pub(crate)` does not survive a package boundary** — items the
staying desktop still names were raised to `pub` (nine in S1, one in S5a).

## Type closure is what actually sets the scope

`StartEnv` embeds `Model` and `ModelCatalog`, so the wire types could not move without the catalog
and provider types — modules the plan had filed under a later sub-step. `LaunchConfig` had to be
extracted from `subagent.rs` in S3 because `interactive` needed it and `subagent.rs` could not move
until S5. `Settings` needed `FontSettings`. **A sub-step's file list is a guess about the closure;
the closure is the constraint.**

## The one behaviour change, named

`DbError::Sqlite(_) → StoreError::Io` lengthens an error string. A SQLite failure reaching
`session/mod.rs:1473`'s `.map_err(|e| SessionError::Io(e.to_string()))` now reads
`"io error: sqlite error: …"` where it read `"sqlite error: …"`. Error paths only, and only a
corrupt or unreadable database. `tests` pin both halves — the string as it was and as it now is
(`src-tauri/src/agent/harness/store.rs:347`) — so the deviation is a fact on the record rather
than a rumour. The desktop's own `DbError` is unchanged for every desktop-only caller.

## The boundary is tested, and the test is tested

`crates/fulcrum-core/src/boundary_pins.rs` (`#[cfg(test)]`, so the module that names the forbidden
identifiers does not ship into the binary) asserts the crate reads no desktop settings file, names
no `tauri`/`rusqlite`/`fulcrum_lib`, declares none of them as a dependency, and — the S5b
addition — that **no `crate::config::`, `crate::storage::` or `crate::open::` path survives in the
crate at all**, by checking every `crate::X::` against the modules `lib.rs` actually declares.

**An identifier list is not a boundary proof.** The original six needles matched
`load_settings`, `settings.json`, `rusqlite` and friends; `crate::config::Settings` matched none of
them and crossed unnoticed. Two integrity tests exist because of how easily these scans go
vacuous-green: `the_needles_are_the_identifiers_they_stand_for` and
`the_path_needles_are_the_paths_they_stand_for` assert each assembled needle equals the identifier
built from its raw characters and that the scan fires on planted code;
`path_prose_is_stripped_but_code_is_not` pins that stripping comments does not strip code. Measured
bugs they caught: a `needle()` that joined its parts with a separator, so **every** needle matched
nothing and all three scans passed a planted `settings.json` read; and a boundary census that read
`use foo::{A, B}` as one hit attributed to `A`, reporting a clean boundary while `Settings` sat in
the second position. **Expand brace groups, and read the line, not the count.**

## Corrections, kept because they are the useful part

- The plan filed all of `provider_auth` under the crate. The crate needs exactly one item from it
  (`headers::expand_map`), so `budget`/`refresh`/`cli_sso`/`gcloud`/`key_helper`/`litellm_oauth`/
  `oidc`/`store` stayed desktop — and two seams already specified for them (a refresh trait, a
  `ProviderSource`) were cancelled unread. **Enumerate the crossing edges, then write the seams.**
- `permission.rs` was in S2's scope, never moved, and **nothing noticed for three sub-steps**,
  because the crate never referenced it. A missed move that no consumer needs is invisible to every
  gate; only "what does the *next* move still reach?" finds it.
- Two `harness` structures were called "pure" and are not: `trait Store` (all six methods return
  `Result<_, DbError>`) and `trust.rs` (holds `Arc<Db>`). Both would have failed at compile time
  after the move.

## The crate is `fulcrum-harness`, published to crates.io; the boundary is untouched

The package this ADR is named after was renamed `fulcrum-core` → `fulcrum-harness` in its own repo
(fulcrum#17, commit `12488ee`) and published to crates.io as **`fulcrum-harness` 0.1.0** on
2026-11-08, from fulcrum commit `b52ce68`. `src-tauri/Cargo.toml` now pins that release
(`fulcrum-harness = "0.1.0"`) instead of the `v0.1.0` git tag — not by preference but because the
tag cannot carry the new name: it peels to `ae1fe97`, whose manifest still declares
`name = "fulcrum-core"`, so a tag pin of the renamed package fails resolution outright. The tag is
never re-pointed; the return path to tag + version is a NEW fulcrum tag on a post-rename commit.
`src-tauri/Cargo.toml`'s PIN FORM block carries the measurements.

**What still stands, which is all of it.** The ruling is unchanged in every particular: *a thing the
crate needs but cannot hold becomes a seam, and a thing that holds a desktop type splits in two*.
The rename moved **no code across the boundary** — not one trait, one impl, or one `pub use`. The
`pub use fulcrum_harness::…` re-export seam this ADR specifies is the same seam with a new prefix
(11 files under `src-tauri/src`, 12 counting `tests/fulcrum_seams.rs` — the same counts this ADR's
own instrument printed before the rename). The desktop still owns the disk, `rusqlite` is still
absent from the crate's graph, and `FulcrumPersistence` — a trait NAME, not a crate name — is
spelled exactly as it was.

**Reading the `crates/fulcrum-core/src/<file>.rs:<line>` citations in the body.** They are where the
code lived when the decision was made, and they are deliberately left alone. That is not tidiness
but precedent: fulcrum's own rename commit changed only the name and **preserved all 22 of its
`crates/fulcrum-core/src/…` historical citations**, so the published crate still carries them too.
The current address form for a crate file is `fulcrum/src/<path>.rs` in
`https://github.com/archimedes-codes/fulcrum`, published as `fulcrum-harness`. Every path this ADR
names still resolves at that form — spot-checked against the published `0.1.0` artifact.

The ADR **file is not renamed**, and its title is not retconned. Nothing references it by path (all
18 in-tree references cite "ADR 0091" by number), and the name is now a historical label in the same
way the commit hashes it cites are.

## Two *location* claims in the body are false of the tree, and both are corrected here rather than in place

**Two *location* claims in the body are false of the tree, and both are corrected below rather than
in place.** What stands unchanged, and unchanged in full: the rule (*a module moves only if the crate needs it; a thing
the crate needs but cannot hold becomes a seam; a thing that holds a desktop type splits in two*), all four unreachable
desktop surfaces and the treatment each got, the re-export-not-duplicate ruling, the type-closure ruling, the one named
behaviour change and its two pinned halves, the boundary-pin design and both integrity tests, and every bullet of
*Corrections* except the one location claim below — including its closing question, which is the part that was never
about a file. `status` is unchanged, this ADR is not superseded, and the 2026-11-09 correction above is untouched.

**The first claim this correction exists to retire, quoted:** the *Corrections* bullet **"− `permission.rs` was in S2's
scope, never moved, and nothing noticed for three sub-steps, because the crate never referenced it."** The *moral* is
intact and is the reason the bullet is worth keeping: a move nobody's closure needs is invisible to every gate, and only
asking "what does the *next* move still reach?" finds it. The *location* claim is not. `permission.rs` is not in this
checkout at all — `find src-tauri/src src -name 'permission*.rs'` prints **nothing** — and it is not missing, it
**moved**: the file sits at the crate root as `fulcrum:src/permission.rs`, and the deletion that took it out of the
desktop is the removal of the agent-side permission.rs that used to sit under `src-tauri/src`, in PR **#158** (*"Move the
engine into fulcrum-core: harness, tools, mcp, providers, worker (Fulcrum T1–T8)"*), whose squash is `main`-reachable.
So "never moved" was true of S2,
which is what the sentence was about, and false of the tree a reader has now. The bullet is left standing exactly as
written above because it is a true record of what was knowable on 2026-11-04; the correction is this
paragraph. Note
what is **not** being corrected: "nothing noticed for three sub-steps" was accurate — the move happened at T1–T8, which
is precisely *after* those three sub-steps, so the bullet's own evidence is what dates the miss.

**The second claim, quoted:** Consequences 2's **"through `AgentLoop::set_desktop_config`
(src-tauri/src/agent/worker/core.rs:363)"**. Two things are wrong in it and they are wrong differently. The **path** is
dead for the ordinary reason — that file was deleted by the same PR #158 move, and the crate's own copy is
`fulcrum:src/worker/core.rs`. The **call site** is the worse half: `set_desktop_config` was never called from a desktop
file at all, at this rev or at the rev the citation was written — `git grep -c 'set_desktop_config' eb8ac18b^ --
src-tauri/src` returns **zero files**, where `eb8ac18b` is #158's squash, so the rev immediately before the move holds
no such call either. Today the desktop's `src-tauri/src` contains exactly **one** occurrence and it is a doc comment in
`src-tauri/src/open.rs`, not a call. What the desktop actually does — and this is the sentence's *claim*, which is why
this is a correction and not a path swap — is push the five fields through **`StartEnv::with_desktop_config`**, called
from `src-tauri/src/agent/session/mod.rs`; the sole production caller of `AgentLoop::set_desktop_config` is **crate-side**,
in `fulcrum:src/worker/core.rs`, which reads them back off that `StartEnv`. The push-not-pull direction the bullet was
making is therefore **unchanged and still exactly right** — the desktop still drives and the crate still never pulls;
what moves is which function the desktop drives *with*, and on which side of the boundary the harness-side call sits.

**The `crates/fulcrum-core/src/…` citations stay, and stay for the reason the 2026-11-09 correction above already gives.**
They are re-measured as still resolving nowhere in this checkout — `crates/` does not exist here — and they are still
deliberately left alone, not overlooked: that section records that fulcrum's own rename commit preserved all 22 of them,
names `fulcrum/src/<path>.rs` in `https://github.com/archimedes-codes/fulcrum` as the current address form, and states
that reading. ADR 0092's 2026-11-09 correction independently reaches the same ruling for the same tokens ("The
`crates/fulcrum-core/...` addresses in this ADR's body are where code lived at decision time and are left as written, per
ADR 0091's amendment"). The instrument ADR 0125's 2026-12-03 amendment describes does flag four of this file's tokens as
desktop-shaped-and-absent, and **three of those four are this decided class** — the `crates/fulcrum-core/src/…` tokens in
Consequences 2, Consequences 3 and "The boundary is tested". The **fourth** is Consequences 2's
src-tauri/src/agent/worker/core.rs:363, and it is left standing for the *other* reason: it is shipped text whose
location claim this correction retires above, so a retired claim is bridged here
rather than deleted from the body — the ADR 0016 / ADR 0082 accounting this file's own two earlier corrections use. That
is a known, bounded disagreement between a mechanical gate and a documented decision, recorded here rather than resolved
by silently rewriting the decision. What the 2026-12-03 correction *did* move, in place, was Consequences 4's two bare tokens — the `agent/`-rooted `persist.rs` and
`subagent.rs` — to `fulcrum:src/persist.rs` and `fulcrum:src/subagent.rs`: both files exist only in the crate now, and the
sentence already spoke of the crate's traits, so the address was the only thing out of date. **Retired spellings are not
set in backticks anywhere in this correction** (which is why the quoted clause above loses the backticks the shipped text
had around its path token): in this corpus a backticked source path is an anchor a reader is meant to be able to open,
and a dead one reads as trustworthy precisely because it looks like one — the defect ADR 0125's 2026-12-03 amendment is
whole about. The quoted words are verbatim; only that markup is dropped. The `harness/trust.rs` bullet is **not** touched by anything here — `SqliteTrustSource(Arc<Db>)` and
the `pub use` of `TrustSource` + `StaticTrustSource` were re-checked against `src-tauri/src/agent/harness/trust.rs` at
this HEAD and are live desktop code, which is the whole reason that file is not a moved path.
- Condensed to one current statement under ADR 0140 (2026-12-11); its amendment stack is absorbed here.
