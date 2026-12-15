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