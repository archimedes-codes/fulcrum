---
status: accepted
date: 2026-12-03
superseded-by:
---

# Mail state lives in a dedicated SQLite database (`mail.db`), separate from `fulcrum.db`

Mail mode stores all local email state — accounts metadata (no secrets), sender identities, mailboxes, threads, sanitized messages, attachment metadata, the FTS5 full-text search index (`mail_messages_fts`), provider delta-sync state, the crash-safe Undo Send outbox (`mail_outbox`), **Space Link**s (`mail_space_links`), and user-defined `space_mail_rules` — in a dedicated SQLite database at `<app_data_dir>/archimedes/mail.db` (WAL mode), owned by the Supervisor's `MailService`. It does **not** add mail tables to `fulcrum.db`.

## Why a separate database

1. **Zero lock contention with live coding Sessions.** `fulcrum.db` wraps a single `rusqlite::Connection` in a `StdMutex` (single shared resource; panic-on-poison per `AGENTS.md`) and sits directly on the hot path of live coding **Session** transcript persistence, **Space** reads, and the **Task** board. Mail bootstrap backfill (up to 500 threads / 90 days by default), JMAP `EventSource` SSE delta ingestion, and FTS5 inverted-index updates produce bursty write transactions that would contend directly with coding frame persistence if they shared that mutex.
2. **Independent storage growth, retention, and recovery.** Synced HTML/text bodies and FTS5 indexes grow on a different scale from coding transcripts, and local email cache can be wiped or rebuilt from the remote mail provider (`NeedsFullResync` → `bootstrap_sync`) without risking local-only **Space** metadata, **Task** boards, or coding **Session** history.
3. **One shared Supervisor core.** Keeping `mail.db` behind `MailService` lets both Tauri GUI IPC commands and Agent **Host tool**s execute against the exact same local-first read/write facade with zero divergence, while keeping baselined `src-tauri/src/storage/db/mod.rs` untouched.

## Considered Options

- **Store mail tables inside `fulcrum.db`** (one database file, native SQLite foreign keys to `spaces` and `tasks`): rejected — puts heavy mail sync and FTS5 indexing writes behind the single `StdMutex<Connection>` that persists live coding Session events, couples mail schema/re-sync lifecycle to coding history, and grows `fulcrum.db` unboundedly.
- **Online-first JMAP proxy with no local SQLite cache** (smallest initial backend): rejected — incurs network round-trips on every thread open and search, gives up offline reading, cannot support a crash-safe SQLite Outbox (`send_at`) for Undo Send across app restarts, and would stall Tier-1 local **Space Link** heuristics behind network I/O.

## Consequences

- `<app_data_dir>/archimedes/` holds two SQLite files (`fulcrum.db` and `mail.db`), plus `<app_data_dir>/archimedes/mail-blobs/` for bounded on-disk attachment caching (default 256 MB).
- Cross-database references (`mail_space_links.space_path`, `mail_space_links.task_id`, `space_mail_rules.space_path`) are stored as canonical string identifiers validated at the `MailService` / `SpaceIndex` layer rather than enforced by SQLite `FOREIGN KEY` constraints across files.
- `mail.db` manages its own schema version, WAL pragma, and FTS5 sync triggers independently of `fulcrum.db`.
- Credential secrets (OAuth tokens, API tokens) are **never** stored in `mail.db`; they live in the OS keyring with an atomic `0600` file fallback (`email-auth.json`), and `mail_accounts` records only non-secret account metadata and sync state.

## Amendment (2026-12-16) — the `archimedes` path in the body is now false; both databases live directly under `app_data_dir`, which already ends in `/fulcrum`

**AMENDED 2026-12-16.** Two path claims in the shipped body above are stale, and the
instrument is a dated addition, not an edit: ADR 0125's carve-out (`0125-…:774-782`)
permits only a *pure path-token swap* inside a merged body and explicitly not "a changed
figure … a changed conclusion" — this correction changes both a resolved path **and** a
Consequences figure (one SQLite file becomes two), so it goes below the text. And the
0140 fold's in-place licence does not reach this file: 0140's supersession of the
append-only clause is "superseded **for the files this fold touches**, and only for the
fold" (`0140-…:164-167`), and the fold commit `8d37b83` touched 72 files under
`docs/decisions/` **without touching this one** (verified: `git show 8d37b83 --name-only`
has zero hits for `decisions/0130`). What is now false:

- Line 9 (body) states the mail database lives at `<app_data_dir>/archimedes/mail.db`.
- Line 24 (Consequences, first bullet) states `<app_data_dir>/archimedes/` holds
  `fulcrum.db`, `mail.db` and `mail-blobs/`.

Both are wrong, and the error is a double-counted app-name segment: `app_data_dir`
already ends in the app-name segment — `archimedes` when this file was written (its
authoring commit `d585a14` resolves it at `lib.rs:765`, as does `6640bc7`'s
parent at `lib.rs:795`), `fulcrum` since (`src-tauri/src/lib.rs:836`) — while both
databases are created under it **directly**: `fulcrum.db` at `lib.rs:159`, `mail.db` at
`src-tauri/src/mail/service.rs:110-111` (the same call that creates `mail-blobs/` at
`:111`). Read literally, the body's wording resolves to `…/<identity>/archimedes/mail.db`
— `…/archimedes/archimedes/mail.db` under the identity it was written in,
`…/fulcrum/archimedes/mail.db` today — the doubled form resolving under **both**
identities, only the identity segment differing;
neither doubled form resolves in any tree checked for this correction (`d585a14`,
`6640bc7^`, `v0.1.0`, HEAD).
`6640bc7` renamed the database names inside this body (`archimedes.db` → `fulcrum.db`)
but left the `<app_data_dir>/archimedes/` path tokens alone, so the sentences have been
false since that commit.

**What replaces it:** the mail database is `<app_data_dir>/mail.db`, and `<app_data_dir>/`
(which already ends in `/fulcrum`) holds **both** SQLite files `fulcrum.db` and `mail.db`,
plus `<app_data_dir>/mail-blobs/` for bounded on-disk attachment caching. The full
measured occupant list of both per-app directories — `fulcrum/` on this app's side,
`archimedes/` on the engine's, which is why the two disagree at all — is recorded in
**ADR 0145** §5, which is the authoritative statement of the layout; ADR 0145 also records
that `settings.json` sits under `<config_dir>/fulcrum/`, not under `app_data_dir`. The
body above is otherwise unmodified by this amendment.
