---
status: accepted
date: 2026-12-16
superseded-by:
---

# The stranded credential store migrates by a destination-gated copy that keeps the old file, and Fulcrum's own state stays under `fulcrum/` while the engine keeps `<data_dir>/archimedes/`

`350035d` moved this app's engine dependency from the vendored tree to six `=0.12.12`
registry pins (`src-tauri/Cargo.toml:158-163`). That cutover silently moved the OAuth /
CLI-SSO / OIDC credential store's location, because the two trees disagree on one word.
`AGENTS.md` recorded the stranding at cutover and deferred two decisions to this ADR:
migrate the stranded file rather than make users re-authenticate, and rule on whether
Fulcrum's own state should follow the engine's directory name. Both are decided here:
**migrate, eagerly, by copy, gated on destination-absence, keeping the old file; and no —
Fulcrum's own directories stay under `fulcrum/`, the split is documented below, and the
migration module is built to be retired at a named endpoint.** This ADR edits no other
merged body; the one stale path sentence it corrects elsewhere (ADR 0130) is corrected by
a dated addition at that file, not in place.

## 1. What moved, and how it was measured

The published engine resolves `provider_auth::store::auth_file_path()` to
`<data_dir>/archimedes/provider-auth.json` (`archimedes-codes-harness-core-0.12.12`,
`src/provider_auth/store.rs:152-157`); `v0.1.0`'s vendored copy of the same function said
`fulcrum`. The result was verified by method, not assertion — the measurement a future
reader can re-run verbatim:

- `git show v0.1.0:crates/archimedes-codes-harness-core/src/provider_auth/store.rs` diffed
  against the registry tarball's `src/provider_auth/store.rs` yields exactly **`155c155`** —
  `.join("fulcrum")` for `.join("archimedes")` — both files **679 lines**.
- **A second file carries the same one-word delta, and the card did not name it:**
  `crates/archimedes-codes-harness-mcp/src/oauth.rs:114` → `src/oauth.rs:114`, same
  `.join("fulcrum")` → `.join("archimedes")`, both files 2123 lines, whole-file diff **4
  lines** (one changed line pair). The MCP auth store's `mcp-auth.json` is therefore
  stranded at `<data_dir>/fulcrum/mcp-auth.json` for the same cohort, by the same
  cutover.

`v0.1.0` is the **sole tag** in this repo's history (`git tag` returns one line), and at
that tag the engine was consumed by path. So `v0.1.0` → the next release is exactly the
upgrade that strands both files, for precisely the cohort that ever authenticated through
a released build: OAuth, CLI-SSO and OIDC credentials. gcloud ADC is not stranded (it
resolves from the gcloud config tree, and the engine's `config_dir` parameter is
discarded — `core/src/provider_auth/gcloud.rs:375-376`), and key-helper `!command` rows
never read the store. The stranding is not new information — `AGENTS.md`'s standing
answer names the `provider-auth.json` half, and `src-tauri/tests/provider_oauth_flow.rs`
names it verbatim; the `mcp-auth.json` half above is new here. What is new for both is
the decision about what to do with them.

## 2. Why migrate rather than make the user re-authenticate

The document format is **unchanged** across the whole `155c155` delta: `store.rs` differs
in one line between `v0.1.0` and 0.12.12, so `ProviderAuthStore`'s serialized shape is
byte-identical on both sides. A copy of the bytes **is** a valid document at the new path,
and there is **no conversion to defer** — which collapses the eager-vs-lazy debate before
it starts: lazy migration exists to spread a *conversion* cost, and there is none here.
Eager migration costs one file copy at startup and nothing else; it makes the first
launch after upgrading work with the credentials the user already has. Re-authentication
would silently discard working credentials to serve a change the user never made — the
engine's word swap is this repo's internal business, and a user who signs in again should
never have to know it happened.

## 3. Why the gate is destination-absence

The migration fires **only when the new path does not exist.** If
`<data_dir>/archimedes/provider-auth.json` is present, the app does nothing, ever. This
single condition is the entire safety property, and it makes the repo's two divergent
reconciliation precedents moot: `mail/auth/secret_store.rs:292-303` (`prefer_newer`) picks
between coexisting keyring and file credentials **by expiry**, while
`src-tauri/src/config.rs:162-178` folds the retired `subagent_models` key into
`agent_overrides` **wholesale, new side wins** — two in-repo precedents that would answer
"both files exist" differently. With the destination-absence gate the "both exist" branch
never fires: the first successful migration wins, and every later launch is a no-op. No
sentinel, no latch, no second store of migration state — the destination's own existence
is the latch.

## 4. Why copy, and why the old file stays

The move is a **copy, never a rename, never a symlink, never a delete.**

- **`rename` is out three ways.** It fails cross-device (`EXDEV`) — exactly the case a
  user with data on two mounts hits. It destroys the source unconditionally. And it
  leaves a user who downgrades back to `v0.1.0` with nothing to read, which re-authenticates
  them for no gain over the copy.
- **A symlink is disqualified by this repo's own writer.** The engine's `store::save`
  publishes by stage-then-`rename` (`store.rs:460`), and `rename(2)` **replaces the link
  itself, not its target** — so the first credential refresh through the engine would
  silently convert a symlinked `provider-auth.json` into a regular file, orphaning the
  bytes the link pointed at. This is a shipped regression class, observed in VS Code,
  Hermes, openclaw, agent-deck and codegraph; VS Code's own fix was to disable atomic
  writes on symlinked targets. There is also no unprivileged Windows symlink story.
- **The old file stays.** The cost of keeping `<data_dir>/fulcrum/provider-auth.json` is
  a second copy of every token on disk — both under `0600` directories the app already
  creates. The cost of deleting it is a failure mode with no recovery: a failed verify, a
  downgrade, or a rollback leaves the user with no credential document anywhere. A second
  copy is cheap; the only unrecoverable failure this migration could have is the one
  deletion would introduce.

The same rule scopes cleanup forever: the migration may ever touch **the file**, never the
directory — `<data_dir>/fulcrum/` holds the install (point 5's list), and a directory-scoped
operation there would destroy it.

## 5. Why Fulcrum's own directories stay under `fulcrum/`

The tempting "unification" is to make `app_data_dir` resolve `archimedes` as well, or
instead, so one directory holds everything. The measured cost of moving Fulcrum's own
state is every item below **silent**, because every writer `create`s on demand — the
failure mode is a reset, not a crash:

- **`fulcrum.db`'s history** — sessions, transcripts, board rows — would appear lost.
- **`settings.json`** — every setting resets to defaults: providers, API keys, permission
  "always allow" rules, theme.
- **`email-auth.json`** — the mail file-fallback credentials are gone, mitigated only
  where a working OS keyring exists.
- **`mail.db`'s blob rows point into the old directory.** `mail_blobs.file_path` stores
  **absolute** paths (`src-tauri/src/mail/db/blobs.rs:149`), so after a move every row
  names the old `mail-blobs/`. Reads self-heal by re-download, but eviction's
  `remove_file` (`src-tauri/src/mail/blobs.rs:158`, on the paths the eviction query
  returns) silently no-ops on the dead paths forever — up to the 256 MB cache cap leaks
  with no error anywhere.
- **`sessions.cwd` for pre-move mail sessions stops matching the computed tenant key**
  (`src-tauri/src/mail/workspace.rs:81-87`), so the narrowed-tenant cwd backstop stops
  matching and a Mail Session becomes resumable with the **full coding toolset** — a
  silent *widening* of privilege, the worst kind of failure this list could contain.

Mechanically the rename is cheap: **exactly one test reddens** —
`src-tauri/src/agent/session/tests/mod.rs:1014`, the pin asserting
`diagnostics::init(Some(base.join("fulcrum")))` — and **no guard script asserts a
per-app-directory layout** (`scripts/check-test-data-dir.sh` is deliberately name-blind).
Say plainly what that measures: it measures how little the repo's *guards* see, not how
little would be lost. The one-test figure is a fact about coverage, not about cost; the
cost is entirely in the silent-loss direction above, and no test counts silent losses.

The precedent runs the same way: **`6640bc7` already performed this rename in the other
direction** — `archimedes/` → `fulcrum/`, **245 files** (MEASURED: `git show --shortstat
6640bc7`; the commit's own body says 243, a figure its own diff contradicts, so this
line carries the measurement, not the quote), including both of this repo's
`dirs::{config,data}_dir().join(…)` resolutions **and** the vendored engine's `store.rs`
— as an explicit **"new start, no migration"** ("Anyone with an old install starts fresh
and re-syncs their mail from the provider"). The identity split was a deliberate clean
break then; the credential stranding this ADR migrates is the residue that clean break
left, and migrating the residue does not reopen the identity decision.

**The split's actual occupants**, recorded here because the directory split is described
in three documents and the prose gets a member wrong in one of them: **ADR 0130's shipped
Consequences bullet puts both SQLite databases under an `<app_data_dir>/archimedes/`
directory, which no tree contains** — its dated addition of today corrects that path and
points at this list. The list below is authoritative at this HEAD, measured against each
writer's own code:

- **Under `<data_dir>/fulcrum/`** (`lib.rs:836`'s `app_data_dir`, plus the two
  re-resolutions at `lib.rs:465,474` and `mail/auth/secret_store.rs:124`):
  `fulcrum.db`, `mail.db`, `mail-blobs/`, `email-auth.json`, `diagnostics.log`, and
  `crash-*.log` — which today are **supervisor-only**: the Supervisor's hook writes
  `crash-<ts>-supervisor-<pid>.log` here (`lib.rs:465`), while the Workers' hook is
  handed `<data_dir>/archimedes/`
  (`archimedes-codes-harness-worker-0.12.12/src/worker/mod.rs:123`'s
  `hook(base.join("archimedes"))` — the published crate, not `v0.1.0`'s vendored copy,
  whose line said `fulcrum`), so worker-shaped `crash-*.log` files land under
  `archimedes/` instead. (`settings.json` is NOT under this directory — it
  belongs to `<config_dir>/fulcrum/`, `lib.rs:831`; `config.rs:87-88` joins it onto
  `config_dir`, so the data-directory listing above carries the rest. The other
  on-demand creations under `app_data_dir` — `mail-workspace/` (`mail/service.rs:112`)
  and `skill-remotes/` (`lib.rs:259-260`) — exist once those features run; the list above
  is the durable-state set the move would destroy.)
- **Under `<data_dir>/archimedes/`** (the engine's own, every name hardcoded in the
  published crates): `provider-auth.json` (`store.rs:152-157`), `mcp-auth.json`
  (`oauth.rs:111-116`), `supervisor.log` (written by `debuglog.rs:78-123`'s
  `append_to`, which appends and rotates the file; its directory resolved by
  `init_from_env` at `debuglog.rs:42-54`, armed by `lib.rs:476`), and `crash-*.log` —
  the Worker-shaped files, written by the Worker's crash hook, which the published
  crate hands `base.join("archimedes")`
  (`archimedes-codes-harness-worker-0.12.12/src/worker/mod.rs:123`).

One more measured fact that ends the "just move everything to one place" instinct from the
other side: **the engine calls no `dirs::config_dir()` at all** — every `config_dir` hit
in its six crates' `src/` is a doc comment or a discarded parameter (the one surviving
parameter is `gcloud.rs:375-376`, a literal `let _ = config_dir;`) — so there is no
`~/.config/archimedes/` occupant to list. The engine's footprint is exactly the names
above — the three it resolves itself plus the worker crash logs written into the
directory its own crate hands the desktop's hook — under the data directory, and
nothing else. And the `fulcrum/` list carried the same asymmetry in the opposite
direction, which one reader has already measured backwards once — so the measurement is
written out: at `v0.1.0` BOTH crash-log shapes resolved `<data_dir>/fulcrum/`. The
Supervisor's hook takes `base.join("fulcrum")` (`lib.rs:457` at that tag, `lib.rs:465`
today), and `v0.1.0`'s vendored worker hands its hook
`base.join("fulcrum")`
(`v0.1.0:crates/archimedes-codes-harness-worker/src/worker/mod.rs:123`),
so worker-shaped `crash-*.log` files DID live under `fulcrum/` for that release. The
split — supervisor under `fulcrum/`, worker under `archimedes/` — is a **HEAD**
property, and it arrived when the worker moved to the published crate
(`350035d`): `archimedes-codes-harness-worker-0.12.12/src/worker/mod.rs:123` reads
`hook(base.join("archimedes"))` — and the desktop's wiring around it never changed:
`run_worker()`'s closure (`src-tauri/src/lib.rs:432-437`, byte-identical to `v0.1.0`'s
`:423-430`) installs the hook on whatever directory the crate resolves, so the swap of
crates at `350035d` swapped the directory too. The vendored-vs-published conflation is the
exact error being
corrected here: `v0.1.0:crates/archimedes-codes-harness-worker/src/worker/mod.rs` and
`archimedes-codes-harness-worker-0.12.12/src/worker/mod.rs` are different files with
different words, and measuring the published crate and labelling it `v0.1.0` inverts the
history. Both measurements re-run verbatim: `git show
v0.1.0:crates/archimedes-codes-harness-worker/src/worker/mod.rs | sed -n '122,123p'`
prints that line (and `git merge-base --is-ancestor 6640bc7 v0.1.0`
confirms `6640bc7` is an ancestor of `v0.1.0`, so the vendored `fulcrum` word was
already in that tag), while the registry tarball's same path prints
`hook(base.join("archimedes"));`.

## 6. Why the engine is not parameterized instead

The obvious "fix the engine to take an app name" was priced and rejected as a
*substitute*, for three measured reasons:

- **The engine's default was always `archimedes`.** The `fulcrum` spelling never existed
  upstream — `6640bc7` introduced it **only in this repo's vendored tree** (its diff shows
  `.join("archimedes")` → `.join("fulcrum")` inside `crates/…/store.rs`, while the
  published crates kept `archimedes`). So the engine can only **add** a parameter with the
  default unchanged; it can never flip its default to `fulcrum` in this repo's favour, and
  the sibling archimedes app **needs** the default to stay `archimedes`.
- **No single app name reads both directories.** Even with an override set to `fulcrum`, a
  user who has drifted between the two spellings (some credentials under `fulcrum/` from
  the vendored era, some under `archimedes/` from a newer build) has files in both places,
  and the engine's one-name resolver reads one of them. A read-old-path fallback — or a
  one-time move, which is this ADR — is required regardless. **Parameterization
  complements a migration; it does not substitute for one.**
- **It is an `archimedes` change across six crates.** The hardcoding is small and located
  — `core/provider_auth/store.rs`, `core/debuglog.rs`, `mcp/oauth.rs`,
  `worker/worker/mod.rs` — but the override has to thread through the API surface all six
  published crates carry, which is a multi-week engine card with a publish ceremony on
  both apps, buying nothing for the user whose credentials are stranded *today*. The
  migration is one module in this repo, and the engine change stays open as a complement,
  not a prerequisite.

## 7. What would make this migration safe to retire

A migration that is never retired becomes permanent legacy code by default, so this one
names its endpoint the way the prior art does — Cargo's `--migrate-to-keyring` names its
endpoint, and `gh`'s homedir support carries a "remove in v2" note. **Retirement
condition: once no supported release resolves `<data_dir>/fulcrum/` as a credential
location — i.e. once every release in the field is ≥ the release that ships this
migration — the migration module and its call site can be deleted in one commit.** Until
then the old-path copy remains reachable — the module reads the old path exactly at
copy time and never again after that — which is the whole point of point 4 keeping the
old file: the stranded cohort and any future downgrade both keep a document to read.

## Honest limits

- **No migration has been executed against a real stranded install in writing this ADR.**
  The break is verified at source level (point 1's diffs) and by the existing test pin;
  the eager-copy behaviour has since landed as
  `src-tauri/src/agent/provider_auth/migrate.rs` on this branch, with its properties
  covered by that module's tests — the one thing still unexecuted is the copy against a
  real stranded install's bytes.
- **The occupant lists are measured from each writer's code at this HEAD,** not from a
  runtime directory census on a specific machine; a machine with the sibling archimedes
  app installed will show the same `archimedes/` occupants plus whatever that app writes.
- **The one-test figure covers this repo's checks only.** No guard script asserts the
  layout, which means an incorrect *future* change to either directory would also go
  uncaught — the lists above are the durable record of what each directory must hold.
- **A whole-document parse failure can silently drop entries, and verification will not
  see it.** `store::load`'s salvage (`store.rs:196-240`) parses a whole-document failure
  entry-by-entry, DROPS every entry that fails deserialization, and logs the drops to
  `debuglog` only. The migration loads through that same loader, so a legacy document
  with one malformed entry yields n−1 credentials, the copy publishes the n−1 it
  received, and verification compares n−1 against n−1 — success. "Verified" therefore
  means "the engine sees the same keys the source loaded to", **not** "every credential
  arrived"; the source-side drop leaves no record outside `debuglog`. The limit is
  bounded, not open-ended: `save` serializes only the entries `load` returned, so the
  destination holds the same n−1 set as valid JSON — no salvage needed there, and the
  engine reads the same n−1 — and the user simply re-authenticates the dropped provider.
  The drop is real, and this is the place that says so rather than leaving the next
  reader to discover it.

## Amendment (2026-12-16) — the shared `archimedes/` directory has a third secret, and the two engine-side asks that follow from it

**AMENDED 2026-12-16.** One sentence in the shipped body above is now false, and the
instrument is a dated addition, not an edit: `docs/decisions/` is append-only and a
merged decision's body is never edited (`0093-…:117-118`), and ADR 0125's carve-out
(`0125-…:774-782`) licenses only a *pure path-token swap* — explicitly not "a changed
figure, a changed count … a changed conclusion" — which is what correcting the sentence
below requires. The 0140 fold's in-place licence does not reach this file either: it
reaches "the files this fold touches, and only for the fold" (`0140-…:164-167`), and the
fold commit `8d37b83` touched 72 files under `docs/decisions/` **without touching this
one** (verified: `git show 8d37b83 --name-only` has zero hits for `decisions/0145`).
This file took the same route ADR 0130 took for a *smaller* reason
(`0130-…:29`).

**The stale claim, quoted before it is corrected.** From §5:

> The engine's footprint is exactly the names
> above — the three it resolves itself plus the worker crash logs written into the
> directory its own crate hands the desktop's hook — under the data directory, and
> nothing else.

**The correction is to the sentence's scope, not to its figures.** The engine's
footprint really is exactly those four names — `provider-auth.json`, `mcp-auth.json`,
`supervisor.log` and the Worker-shaped `crash-*.log` — and every one of them is still
measured at `…-0.12.12`. What is false is reading "and nothing else" as a **census of
the directory**. `<data_dir>/archimedes/` is not the engine's directory; it is a
directory the engine writes into, and the sibling archimedes app writes into it too.
The occupants, sharpest first:

- **`lever-device.json`** — a **secret**, and the sharpest of them because it is the
  same class as the two credential files this ADR migrates. Source:
  `archimedes/src-tauri/src/lever/store.rs:120-126`, where `credential_dir()` is
  `dirs::data_dir().join("archimedes")` and `credential_path_in()` joins
  `lever-device.json` onto it.
- `archimedes.db`, `chat-workspace/`, `skill-remotes/` and that app's own
  `diagnostics.log`.

So Fulcrum is a writer into a directory it does not own, into which a sibling now
writes a third secret. This makes the anticipation in **Honest limits**
("a machine with the sibling archimedes app installed will show the same `archimedes/`
occupants plus whatever that app writes") a fact rather than a hedge. The engine's own
four names stand; only the word "nothing else" was over-reading.

Two asks follow, and **neither is fixable from a registry dependency** — the engine is
six `=0.12.12` pins and its sources are not in this checkout, so both are `archimedes`
work recorded here as a handoff. They are written to stay true whether or not
archimedes ever acts.

### Ask A — give `<data_dir>/archimedes/` an owner

Two apps resolve the same byte-identical credential path
(`…-core-0.12.12/src/provider_auth/store.rs:152-157` and
`…-mcp-0.12.12/src/oauth.rs:111-116`, both `dirs::data_dir().join("archimedes")`), and
**no cross-process lock exists in either repo** (verified by grep: no `fs2`, `fs4`,
`File::lock` or `flock` in `src-tauri/` or `crates/` on either side, and no lock
dependency in any manifest).

- **The mechanism is the read-modify-write, not the write.**
  `store::store_credential` (`…-core-0.12.12/src/provider_auth/store.rs:289-297`) is
  `load` → `insert` → `save`. `save` itself publishes by stage-then-rename
  (`:270-278`), so a torn or half-written document is impossible and the failure mode
  is a **lost rotation**, never corruption.
- **It bites because LiteLLM rotates on every refresh and refuses a used one**
  (`…-core-0.12.12/src/provider_auth/litellm_oauth.rs:492-495` and `:513-514`; the
  shared `invalid_grant` policy is at `:552-557`). Two processes persisting the same
  provider means one of them holds a refresh token the gateway has already spent.
- **Severity, corrected downward from how it was filed:** the loser keeps its *valid*
  access token and keeps serving; its refresher backs off 5 s → 80 s
  (`src-tauri/src/agent/provider_auth/refresh.rs:294-305`, `5_000 * 2^min(i, 4)`); and
  the user is forced to re-authenticate **once**, when that access token expires. Not
  permanent lockout. Neither log names the other process, so **the diagnosis cost is
  the residual harm.**
- **The shape any fix must respect: the sharpest writer is unreachable by injection.**
  The OIDC refresh-before-serve arm persists **inline on the resolve path**
  (`…-core-0.12.12/src/provider_auth/mod.rs:293-311`) and resolves the shared path
  itself, while Fulcrum calls only the non-`_at` wrapper — so a fulcrum-side mitigation
  cannot reach the path that write uses.
- **Where a lock belongs, and archimedes' stated preference against one.** Archimedes'
  own source says "A path argument removes a race; a lock only schedules it"
  (`archimedes/src-tauri/src/lever/notify.rs:600`). If a lock is chosen anyway, note
  that `refresh.rs` — the loop that iterates every entry — is **desktop-side in both
  apps**, so a lock in the engine's `store` layer covers both apps and a lock in the
  refresher covers only one.

### Ask B — introduce a `coding-tools` pair-gate for the first time

There is no gate to restore and no stale comment to fix: the published 0.12.12 has **no
`[features]` table at all** and `BUILTIN_TOOLS` (`…-coding-0.12.12/src/tools/exec/registry.rs:536`)
carries **no doc comment** — the next line is the table literal. The reference
implementation is Fulcrum's own **`88f506f6`**, written here and never upstreamed. It
must be written to close **three defects that implementation never noticed**:

1. **The feature has to be forwarded.** `BUILTIN_TOOLS` is publicly re-exported
   (`…-coding-0.12.12/src/tools/exec.rs:25-29`) and `tool_specs` is re-exported on the
   worker side, so `worker` and the umbrella must forward the feature or the gate cannot
   be selected from a consumer at all.
2. **An empty `tool_specs()` would ADMIT the host's tools, the opposite of the intent.**
   `host_entries` reads `tool_specs()` as its **refusal-name source**
   (`…-coding-0.12.12/src/tools/exec/registry.rs:474-481`): a spec is refused precisely
   when its name appears in that list. Gate `tool_specs()` alone and the list empties,
   so a host's `bash`/`read`/`write` is *accepted* instead of dropped. This is why the
   pair has to gate together. **And note what "gated together" does NOT buy: the pair
   leaves NO reserved names at all, so a host may reuse a disabled one.** The refusal
   list is derived from `tool_specs()` and from nothing else — the module says so in
   as many words (`registry.rs:458-462`: "**`tool_specs()` is the name source,
   deliberately.** … A fourth list of engine-owned names is exactly the failure this
   module was built to remove"). The refusal works TODAY only because that source is
   non-empty — measured against the published crate, five engine-owned probe names all
   come back refused (`TOOL_SPECS_LEN=19`, `HOST_ENTRIES_REFUSED_COUNT=5` over
   `bash,read,write,sudo_exec,codemode`). Gate both sides and the source empties, so
   the refusal empties with it: an engine name a host reuses becomes admissible, and
   then `lookup` (`registry.rs:635-636`, a plain first-match `find`) answers it from
   the HOST frame while the loop arm that made the name interactive or recursive never
   runs — the shadowing ADR 0102 lists among its REJECTED options. The pair-gate must
   therefore carry ONE more decision the pair does not settle: either add an
   always-present reserved-name list, or state explicitly that hosts may reuse a
   disabled name. Neither is written down anywhere in the published crate.
3. **Six dispatch arms stay live in the worker crate.** `LOOP_INTERNAL_SCRIPT`
   (`…-coding-0.12.12/src/tools/exec/registry.rs:570-577`, six entries) and the **six**
   arms in `…-worker-0.12.12/src/harness/loop/tools.rs:187,211,243,260,261,274` are
   unaffected by a registry gate. **Say "still callable", never "remains advertised":**
   a pair-gate removes `sudo_exec` from the ADVERTISED set and leaves the arm reachable.
   `advertised_tool_specs` (`…-worker-0.12.12/src/harness/loop.rs:2288-2309`) takes its
   names from `tool_specs()` (line 2293) and appends only registry entries the table
   does not already carry (2304-2309), so gating the pair removes the spec and nothing
   re-adds it — `sudo_exec` stops being shown to the model. The arm is a different
   thing: it is a `match` arm reached only when `lookup` misses
   (`loop/tools.rs:174-186`, the registry-first lookup, then `186`, the `match`), and
   `lookup` is a first-match `find` over the
   registry — measured, `sudo_exec` is NOT a registry entry
   (`SUDO_EXEC_IS_REGISTRY_ENTRY=false`), so a model that names it anyway falls
   THROUGH to `tools.rs:211` and runs `sudo_run_flow`. The one thing standing in front
   of that fall-through is the `enabled_tools` filter at `loop/tools.rs:102`, and it is
   NOT a stand-in for advertisement: `is_tool_enabled`
   (`…-core-0.12.12/src/core_tool.rs:228-234`) returns `true` for every name when
   `enabled_tools` is `None`. Blocking it is a THIRD ask — an arm-level block, or a
   host that always sends an explicit `enabled_tools` list.

**State that count as six, never seven, and cite the lines.** The figure "7
loop-internal" in the published crate's own test prose
(`…-worker-0.12.12/src/harness/loop/tests/tools_enabled.rs:875`, doing the
`19 − 7 = 12` arithmetic) counts seven loop-internal **names** — the union, which
includes `subagent`. `subagent` is deliberately **not** a dispatch arm because it is an
ALIAS resolved before the `match` (`…-coding-0.12.12/src/tools/exec/registry.rs:567-569`,
"`dispatch_subagent` is deliberately absent"). There is no set of seven arms in either
crate.

**The ratchet constraint.** Archimedes' `scripts/check-file-size.sh` walks `crates/`
(since `d593a7d7`), and `tool_specs.rs` is baselined at 1,385 code lines
(`archimedes/scripts/file-size-baseline.txt:23`), so a `cfg`-split there needs a
justified `--update` diff. `registry.rs` is in neither ledger and is free.

### The provenance, stated once

Both properties were **Fulcrum's own**, and both were lost in one deletion rather than
refused by anyone:

- `6640bc7` renamed the vendored engine's data directory to `fulcrum` (the vendored
  `crates/archimedes-codes-harness-core/src/provider_auth/store.rs`, today
  `…-core-0.12.12/src/provider_auth/store.rs:152-157`) — a local fix for **Ask A**.
- `88f506f6` added the `coding-tools` pair-gate (the vendored
  `crates/archimedes-codes-harness-coding/src/tools/exec/registry.rs`, today
  `…-coding-0.12.12/src/tools/exec/registry.rs:536`) — **Ask B**.
- `350035d` deleted the vendored tree when Fulcrum moved to registry dependencies, and
  both properties went with it.

Neither was ever upstreamed: `88f506f6` is not an ancestor of archimedes' `main`, and
`git log -S coding-tools main` there is empty. (One local, unpushed archimedes branch,
`feature/email-client`, carries the name; it is not a public artefact and is not
evidence of an upstream decision, so its hash is deliberately not cited.) No
symbol-level override exists in either repo, and none is proposed here: **§6 above
already carries the correct framing** — the hardcoding is four located sites, and the
engine change "stays open as a complement, not a prerequisite".
