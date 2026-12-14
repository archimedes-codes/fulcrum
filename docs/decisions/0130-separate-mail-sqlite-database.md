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
