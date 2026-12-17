---
status: current
last-verified: 2026-12-03
verified-by: web research (penguin-mail, rusty-inbox, Fastmail OAuth2/JMAP RFCs, Rust crates) + codebase inspection + Path B design dialogue (2026-12-03)
---

# Mail Mode & Fastmail Integration — Research & Design

> ## A note on the citations below
>
> This reading cites files the mail-app documentation pass deleted — `ChatStream`, `SpacesList`,
> `TasksBoard`, `TaskDetailDialog`, `PermissionReport.tsx`, `AgentRow.tsx` — so any LINE-NUMBERED
> citation into them is stale, and a reader following one lands on nothing. Its `status:` stays
> `current` because the FINDING outlives the file: the mechanism it measured is elsewhere or is
> still live. Re-check a path before trusting one here.


> ## What changed since this reading
>
> This one is LIVE — Fastmail over JMAP is the app's only mail provider today. Its `SpacesList` citations are incidental: the design was written while the Space tab strip existed and names it as a neighbouring surface.


**Topic slug:** `mail-mode-fastmail` *(use this slug for any future Task card key or `~/.cache/agent-plans/mail-mode-fastmail/` scratch directory).*

---

## 1. Problem Statement & Goals

Bring first-class email support into Fulcrum alongside the coding workspace:

1. **Top-level mode switching** between **Spaces mode** (coding workspace) and **Mail mode** via a compact two-state pill toggle inspired by `penguin-mail`.
2. **Fastmail-first integration** via web-based OAuth2 (RFC 8252 PKCE) + JMAP (RFC 8620/8621), built behind a clean provider boundary (`MailProvider` + `TokenSource`) for future providers (Gmail API, Microsoft Graph, IMAP).
3. **Deep Agent integration** reusing Fulcrum' native Rust **Agent harness** (`fulcrum-harness` Workers + Supervisor `host_tools`) to read, search, summarize, translate, check for phishing, and draft replies — while keeping sending strictly human-confirmed.
4. **Cross-mode Space awareness** so Fulcrum and the Agent understand when an email relates to a **Space** (or Task) in Spaces mode and can bridge directly between the two views.

---

## 2. Settled Terminology

Aligned with `CONTEXT.md` (where **Agent harness** is the shared Rust runtime and **Session** is reserved for Agent conversations, avoiding *"thread"* for Sessions):

- **Client Mode**: The top-level mode of the **Client** — **Spaces mode** vs **Mail mode**. Both modes share the same **Agent harness** (`fulcrum-harness`), **Supervisor**, and **Provider** catalog.
- **Mail account**: A connected email account (Fastmail first).
- **Mail thread** / **Message**: A JMAP `Thread` and its individual `Email` records (distinct from a **Session**).
- **Mail Session**: An Agent **Session** started from Mail mode (triage/inbox context, not bound to a folder Space).
- **Space Link**: A suggested, confirmed, or dismissed association tying a **Mail thread** to a **Space** (and optionally a Task on that Space's board).

---

## 3. Research Evidence & Reference Inspiration

### 3.1 Reference Clients Analyzed

| Pattern | [`c9dev/penguin-mail`](https://github.com/c9dev/penguin-mail) (Rust + GTK4/libadwaita) | [`karem505/rusty-inbox`](https://github.com/karem505/rusty-inbox) (Rust + Qt6/QML) | Adopted in Fulcrum |
|---|---|---|---|
| **Mode switcher & visual grammar** | *"Two drawers, one switch"* (`DESIGN.md`): Capsule Grey pill track + raised active segment; layered tonal planes; *"one primary button per region"*. | Multi-pane native layout; keyboard-first (`j`/`k`, `e`, `s`, `r`, `c`). | 3-segment pill dock (`Spaces` \| `Mail` \| `Settings` gear) anchored at the **bottom of the persistent left sidebar** on `bg-frame` (keeping `chrome-bar` clean), using Fulcrum' ADR 0097 two-plane tokens (`bg-frame` chrome + `bg-chat` islands) + keyboard shortcuts. |
| **Local-first & shared core** | SQLite cache + per-account `sync/` loops; **one shared action core** invoked identically by GUI, CLI, and AI tools. | *"UI never waits on the network"*: UI reads SQLite locally while Tokio pushes signals; **SQLite Outbox (`send_at`)** for crash-safe Undo Send / Send Later. | Dedicated Supervisor `MailService` + `mail.db` (WAL + FTS5 + `mail_outbox`); GUI commands and `host_tools` call the exact same `MailService` methods. |
| **Smart Inbox & HTML safety** | Sandboxed platform webview (scripts disabled, remote images blocked by default); folded older messages & dimmed quotes. | **Deterministic header-based Smart Inbox** on ingest (`List-Unsubscribe`/`List-Id` → Newsletters, calendar MIME → Invitations, `Precedence: bulk`/`noreply@` → Notifications, else People); per-message `<iframe sandbox>` without `allow-scripts` + system-browser links. | Deterministic header-based Smart Inbox + Rust `ammonia` sanitization + `<iframe sandbox>` (no `allow-scripts`) + remote images blocked by default + `externalOpen` (ADR 0051). |
| **AI UX & safety** | Opt-in Assistant pane (`Ctrl+J`), collapsible thinking/tool traces, **separate translation model**, explicit confirmation gates on external/irreversible mutations. | Opt-in BYO-AI, single-message context (no whole-mailbox cloud sync), structured JSON summaries + action items + **SPF/DKIM/DMARC phishing checks**. | Both: toggleable `⌘J` **Mail Session** sidecar + inline Summarize/Translate/Phishing/Draft quick actions (with optional separate translation model) + **draft-only** Agent tool boundary. |

### 3.2 Fastmail OAuth2, JMAP & Rust Ecosystem Findings

- **Fastmail OAuth2 (RFC 6749 / 7636 / 8252 / 8414 / 7591 + CIMD):**
  - Discovery endpoint: `https://api.fastmail.com/.well-known/oauth-authorization-server` (read `token_endpoint` dynamically — docs vary between `/oauth/refresh` and `/oauth/token`).
  - **No manual Fastmail approval is required for native desktop apps:** Fastmail supports **Dynamic Client Registration** (`POST https://api.fastmail.com/oauth/register`) and **OAuth Client ID Metadata Document (CIMD)** (`https://` client metadata URL), both using PKCE `S256` and loopback redirect URIs (`http://127.0.0.1:<port>/callback`).
  - **API Tokens (`fmu1-...`)** use the identical `Authorization: Bearer <token>` header, providing a zero-divergence fallback for dev builds, power users, and self-hosted JMAP servers (Stalwart/Cyrus).
  - **Standard JMAP scopes:** `urn:ietf:params:jmap:core` (required) + `urn:ietf:params:jmap:mail` (read/search/organize/drafts) + `urn:ietf:params:jmap:submission` (sending — separable from mail read/draft).
  - **Token rotation & transient errors:** Fastmail may rotate `refresh_token` (`fmurt_...`) on refresh (must atomically replace); on `400 invalid_grant`, check `"temporary": true` (account temporarily locked — keep tokens and retry later rather than forcing re-auth).
- **JMAP Mail (RFC 8620 / 8621):**
  - Session discovery at `https://api.fastmail.com/.well-known/jmap` exposes `apiUrl`, `downloadUrl`, `uploadUrl`, `eventSourceUrl`, `accounts`, and server limits (`maxCallsInRequest`, `maxObjectsInGet`, `maxObjectsInSet`, `maxSizeUpload`).
  - Single-RTT batched method calls with `#resultReference`, delta sync (`Mailbox/changes`, `Thread/changes`, `Email/changes`, handling `cannotCalculateChanges` via full resync), real-time `EventSource` SSE push, server-side `Email/query` + `SearchSnippet/get`, `Identity/get` aliases, and separate draft (`Email/set`) vs send (`EmailSubmission/set` with `onSuccessUpdateEmail`).
- **Rust Crate Fit (pinned `rustc 1.99.0`, `reqwest 0.12` with `rustls-tls`, zero OpenSSL):**
  - `ammonia` (`v4.2.5`) for Rust-side HTML email sanitization.
  - `keyring` (`v4.2.0`) for native OS credential stores (macOS Keychain, Windows Credential Manager, Linux Secret Service), paired with an atomic `0600` file fallback for headless/minimal Linux WMs without a keyring daemon.
  - `mail-parser` / `mail-builder` are **not needed for JMAP MVP** because JMAP delivers parsed JSON bodies/attachments and accepts JSON `Email/set` drafts.

### 3.3 Fulcrum Codebase Seams Verified

- **Frontend (`src/`):**
  - `src/components/SpacesList.tsx:766-820`: The bottom command band of the `LEFT_PANE_WIDTH` (`260px`) left sidebar (`bg-frame`) currently holds only a single **Settings** row (with the `bg-caution` update-available dot). Hosting the pill switcher + Settings gear icon in a shared bottom dock of a persistent left-sidebar shell keeps `chrome-bar` (`src/App.tsx:538-573`) completely untouched and keeps all three top-level destinations (`Spaces`, `Mail`, `Settings`) anchored at the same bottom-left muscle-memory coordinate across every mode.
  - `src/lib/appView.ts`: `AppView` (`workspace | settings | board | workflows`) is pinned to 4 arms; keeping `AppMode` orthogonal in a new `src/store/appMode.ts` preserves Spaces state across mode switches without touching baselined `src/store/sessions.ts`.
  - Mechanical gates: single static `data-testid="chrome-bar"` (`paletteCompleteness.test.ts`), `tauri.ts` barrel + `tauriBarrel.test.ts` census, `IPC_EVENTS` registry, `cn()` convention test, `App.test.tsx` `importActual` boot-fetch trap, bottom-band geometry pins in `SpacesList.test.tsx` (which will be intentionally updated when the Settings row becomes part of the bottom pill dock, amending ADR 0095), and zero-headroom baselines on `App.test.tsx` / `SpacesList.test.tsx` / `sessions.ts`.
- **Backend (`src-tauri/` + pinned `fulcrum-harness = "0.12.1"`):**
  - **Zero `fulcrum-harness` crate release required:** `StartEnv.system_prompt` already bypasses `build_main_prompt`, `StartEnv.enabled_tools` already narrows a Worker's tool allowlist, and `Outbound::HostToolCall` → `Inbound::HostToolResponse` already supports Supervisor-owned async HTTPS tools (`src-tauri/src/agent/host_tools/exec/search.rs`).
  - **Reusable OAuth infrastructure:** `fulcrum_harness::mcp::callback::CallbackServer` (loopback HTTP listener + CSRF `state`), `crate::open::open` (ADR 0051), `sha2`/`rand` (PKCE), and `SupervisorRefresher` (`src-tauri/src/agent/provider_auth/refresh.rs`).
  - **Hard constraints:**
    1. `src-tauri/src/agent/host_tools/specs.rs:28-51` bans the substrings `read` and `subagent` anywhere in a host tool's name, description, or serialized parameters (ruling out `read_email`, `thread`, `unread`, `already`, `ready`).
    2. `POLICIED_TOOLS` only gates the 7 filesystem/shell tools — host tools have **no `FilePolicy` gate** and are automatically callable from QuickJS `codemode` scripts.
    3. `src-tauri/src/agent/session/router.rs` (1307 lines) and `src-tauri/src/agent/session/mod.rs` (1586 lines) sit at zero headroom under `scripts/file-size-baseline.txt`.

---

## 4. Chosen Approach & Rejected Alternatives

### Chosen: Approach 1 — Local-First Supervisor `MailService` (`mail.db`) + Thin Custom JMAP Client + Shared Core

- **Why chosen:**
  - **Zero lock contention:** Dedicated `mail.db` (SQLite WAL + FTS5) prevents inbox sync/backfill and FTS5 indexing from contending with `fulcrum.db`'s single `StdMutex<Connection>` during live coding Session transcript persistence.
  - **Zero dependency/TLS skew:** A thin custom JMAP client (~450–600 LOC) over Fulcrum' existing `reqwest 0.12` (`rustls-tls`) + `serde_json` gives complete control over OAuth 401 refresh, rotated refresh tokens, Fastmail `"temporary": true` handling, `#resultReference` batching, and `EventSource` SSE auto-reconnect.
  - **Instant UI & single source of truth:** UI reads from `mail.db` without blocking on network I/O; GUI commands and Agent host tools share `MailService` methods identically.
  - **Safe by construction:** Draft-only Agent host tools (`save_mail_draft`) plus human-only `submit_mail_draft` routed through a crash-safe SQLite Outbox (`mail_outbox`).

### Rejected Alternatives & Trade-Offs

1. **Approach 2 — `jmap-client` crate + shared `fulcrum.db`:**
   - *Pros:* Less JMAP boilerplate initially; no extra service passed into `host_tools::run`.
   - *Why rejected:* Risks `reqwest` major-version/TLS duplication while still needing custom wrappers for OAuth refresh rotation and SSE reconnect; sharing `fulcrum.db`'s single mutex puts heavy mail sync writes in direct contention with live coding Session persistence and grows `fulcrum.db` unboundedly.
2. **Approach 3 — Online-first JMAP proxy (no local mail SQLite cache):**
   - *Pros:* Smallest initial backend surface; skips delta sync / `cannotCalculateChanges` handling.
   - *Why rejected:* Network latency on every thread open/search, no offline reading, no crash-safe Undo Send outbox, and Tier-1 local Space Link matching would stall on network fetches.
3. **Top-left `chrome-bar` or top-of-sidebar mode switcher:**
   - *Why rejected:* Putting the switcher in `chrome-bar` clutters the frameless titlebar/drag strip; putting it at the top of the sidebar splits navigation between top-of-sidebar (mode) and bottom-of-sidebar (Settings). Consolidating **Spaces**, **Mail**, and **Settings (gear)** into one 3-segment pill at the **bottom of the persistent left sidebar** keeps `chrome-bar` pure and puts every top-level destination in a single unified dock.
4. **Agent `send_mail` host tool behind a confirmation gate:**
   - *Why rejected:* Host tools bypass `POLICIED_TOOLS` and are callable from `codemode` scripts; keeping the Agent strictly draft-only (`save_mail_draft` → human click in Composer → SQLite Outbox Undo Send) eliminates autonomous send risk by construction.
5. **Background LLM triage on every incoming email:**
   - *Why rejected:* Continuous token cost and automatic upload of every incoming email to an LLM; replaced by deterministic zero-cost Tier-1 Smart Inbox + local Space Link signals plus explicit on-demand Tier-2 Agent actions.

---

## 5. Architecture, Boundaries & Interfaces

### 5.1 Frontend — Client Mode Switcher, State & Mail Workspace

- **Bottom Mode & Settings Pill (`src/components/ModeSwitcher.tsx`):**
  - Anchored in the shared footer dock at the **bottom of the permanent left sidebar** (`bg-frame`, `width: LEFT_PANE_WIDTH` = `260px`), hoisted outside the mode-specific sidebar body so it stays fixed across **Spaces**, **Mail**, and **Settings** (replacing the standalone `Settings` text row at `SpacesList.tsx:766-820`).
  - **Three icon segments in one rounded pill** (`rounded-full bg-surface p-1` track with raised active segment `bg-surface-hover text-foreground` / `bg-selected`, inactive `text-foreground-subtle hover:text-foreground`, tooltips for discoverability):
    1. **Spaces** (e.g., `Terminal` / `Code2` icon) — activates Spaces mode (and exits Settings if open).
    2. **Mail** (`Mail` icon + optional subtle unread dot) — activates Mail mode (and exits Settings if open).
    3. **Settings** (`Settings` gear icon + existing `bg-caution` `"Update available"` dot when `updatePending` is true, preserving `aria-label="Settings"` and `aria-pressed={view === "settings"}`) — toggles `SettingsPage` from either mode; clicking **Spaces** or **Mail** jumps straight back out of Settings into that mode.
  - **`chrome-bar` stays clean:** Keeps the 16×16 Fulcrum icon on the left and `<WindowControls />` on the right; shows `<SpaceTabs />` in Spaces mode, compact Mail controls (`Search`, `Compose`, sync indicator, drag spacer) in Mail mode, and the full-width drag strip in Settings.
- **Orthogonal State (`src/store/appMode.ts`, `src/store/mail.ts`):**
  - `useAppMode` (`mode: "spaces" | "mail"`, registered in `src/test/resetStores.ts`) stays orthogonal to `AppView` so switching modes restores exact Space/Session/View state.
  - Coding event listeners stay mounted in `App.tsx`; `useAttentionAlertClick` switches back to `"spaces"` when a coding alert is clicked. `useAppShortcuts` dispatches `⌘N` / `⌘O` / `⌘J` by active mode.
  - Mail IPC (`src/lib/tauri/commands/mail.ts`, re-exported via `src/lib/tauri.ts` and pinned in `tauriBarrel.test.ts`; events in `IPC_EVENTS`) is lazy-loaded on Mail mode mount — never added to `App.tsx`'s boot `Promise.all`.
- **Three-Pane Mail Workspace (ADR 0097 Planes):**
  1. **Mail Sidebar (`bg-frame`, `260px`, sharing the persistent bottom pill dock):** Primary **Compose** button, deterministic **Smart Inbox** filters (`People` | `Notifications` | `Newsletters` | `Invitations` | `All Mail`), account switcher, Mailboxes/folders, and **Linked to Spaces** smart view — sitting directly above the shared bottom **Spaces | Mail | Settings** pill.
  2. **Thread List Island (`~360–392px`, `bg-chat`):** Local FTS5 + remote JMAP search bar (`/` or `⌘F`), keyboard navigation (`j`/`k`, `e`, `s`, `r`, `c`), sender/subject/snippet/unread/attachment indicators, and compact **Space Link** pills.
  3. **Reading Pane Island (`flex-1`, `bg-chat`):**
     - **Space Link bar** (`Related to <Space>` with Confirm / Dismiss / Change Space + **"Open Session in Space"** / **"Create Task in Space"**).
     - Inline quick-action strip: **Summarize**, **Translate**, **Draft reply**, **Check Spaces**, **Ask Agent (`⌘J`)**.
     - Folded older messages, dimmed quotes, expandable headers, attachment chips.
     - **Safe HTML rendering:** `ammonia`-sanitized HTML inside `<iframe sandbox>` (no `allow-scripts`, strict CSP), remote images blocked by default with opt-in *"Load remote images"*, links routed via `externalOpen(url)` (ADR 0051).
     - Inline/docked **Composer** (From/Identity picker, To/Cc/Bcc chips, Markdown ↔ rich/plain, attachments, auto-saved JMAP Draft, toast **Undo Send** bar).
  4. **Toggleable Mail Session Sidecar (`⌘J`, right-hand `bg-chat` island):** Reuses Fulcrum' transcript/composer components to run live **Mail Sessions** with collapsible thinking/tool-call cards.
- **Settings → Email (`SettingsPage.tsx`):** Fastmail OAuth2 connect/disconnect, API Token fallback, sync status & credential storage backend disclosure, per-Space mail rules, optional separate **Translation model** selector.

### 5.2 Backend — Fastmail Auth, `MailProvider` & `mail.db`

```text
src-tauri/src/mail/
  mod.rs           # MailService facade (shared core for GUI commands & host tools)
  types.rs         # Provider-agnostic DTOs & ProviderCapabilities
  provider.rs      # MailProvider async trait
  auth/            # TokenSource, Fastmail OAuth2 (PKCE + DCR/CIMD), SecretStore (keyring + 0600)
  jmap/            # Thin custom JMAP client on reqwest 0.12 (rustls-tls) + EventSource SSE
  db/              # Dedicated mail.db schema, migrations, queries, FTS5, outbox, space_links
  sync.rs          # Background SSE + delta sync + outbox flush worker
  classify.rs      # Deterministic Smart Inbox + SPF/DKIM/DMARC auth-header parser
  sanitize.rs      # ammonia HTML sanitization + cid: attachment helpers
  space_index.rs   # Supervisor SpaceIndex (.git/config + Spaces/Tasks/Sessions + Tier-1 matcher)
```

- **Auth & Secret Storage (`src-tauri/src/mail/auth/`):**
  - `TokenSource` trait: `FastmailOAuth` (RFC 8414 discovery → DCR `/oauth/register` or CIMD → PKCE `S256` via `fulcrum_harness::mcp::callback::CallbackServer` + `crate::open::open` → background & 401 refresh with atomic refresh-token rotation + `"temporary": true` handling + RFC 7009 revoke) and `StaticBearerToken` (`fmu1-...`).
  - `SecretStore` trait: OS `keyring` primary (macOS Keychain, Windows Credential Manager, Linux Secret Service) with atomic `0600` file fallback (`<data_dir>/archimedes/email-auth.json`) when no keyring daemon is available. Write-only IPC DTOs — tokens never cross to WebView or Workers.
- **`MailProvider` Trait (`src-tauri/src/mail/provider.rs`):**
  - Exposes `ProviderCapabilities` (`server_threads`, `delta_sync`, `push_events`, `search_snippets`, `identities`, `can_submit`, `batch_mutations`).
  - Async operations: `discover`, `sync_mailboxes`, `sync_changes` (explicit `NeedsFullResync`), `fetch_thread`, `search`, `apply_mutations` (batch slice), `save_draft`, `submit_draft`, `upload_blob` / `download_blob`, `subscribe_changes` (`Option<BoxStream<ChangeSignal>>`).
- **Dedicated `mail.db` (`<app_data_dir>/archimedes/mail.db`, SQLite WAL):**
  - Tables: `mail_accounts`, `mail_identities`, `mail_mailboxes`, `mail_threads`, `mail_messages` (with `html_body_sanitized` + raw auth/list headers), `mail_attachments`, `mail_messages_fts` (FTS5), `mail_sync_state`, `mail_outbox` (`send_at` + crash-safe Undo Send / retry), `mail_space_links`, `space_mail_rules`.
  - Background Tokio sync loop emits lightweight Tauri events (`mail:sync-updated`, `mail:account-status`, `mail:outbox-updated`, `mail:draft-ready`).

### 5.3 Agent Integration, Mail Sessions & Host-Tool Safety Contract

- **Host-Tool Wiring:** Introduce `HostToolContext { db: Arc<Db>, mail: Arc<MailService> }` in `src-tauri/src/agent/host_tools/mod.rs` and extract the `HostToolCall` dispatch arm out of baselined `router.rs` into `src-tauri/src/agent/session/host_dispatch.rs`.
- **Host Tools (all compliant with `host_tools/specs.rs`'s `read`/`subagent` substring ban):**
  - `list_mailboxes`, `search_mail` (`unseen_only`, not `unread_only`), `get_conversation` (not `thread`), `get_message_attachment` (size-capped text extraction for PDF/text/CSV/MD/`.eml`), `save_mail_draft` (emits `mail:draft-ready`), `organize_mail` (reversible archive/flag/move/mark-seen), `list_spaces_context`, `link_mail_to_space`.
  - **No `send_mail` / `submit_draft` host tool.** Sending is exclusively a human-triggered Tauri command.
  - **Prompt-injection framing:** Fetched email bodies and attachments are wrapped in `<untrusted_email_content>` delimiters and the system prompt explicitly treats mail content as untrusted data.
- **Hybrid Session Model (zero `fulcrum-harness` release):**
  - **Mail Session:** Desktop `start_mail_session` uses `<data_dir>/archimedes/mail-workspace/` as canonical `cwd`, sets `StartEnv.system_prompt = Some(mail_prompt)` and `StartEnv.enabled_tools = Some(mail_allowlist)` (mail + space-context + board + `ask` + web; **no `bash`/filesystem tools**), skips `db.upsert_space`, and records `mail_sessions(session_id, account_id, thread_id, kind)` so Spaces mode & Detached Sessions stay clean.
  - **Inline Quick Actions:** Summarize (summary + action items), Translate (optional separate translation model), Phishing Check (structured JSON grounded in SPF/DKIM/DMARC + Reply-To + raw URLs), and Quick Draft Reply run as fast single-turn model calls with one-click *"Continue in Mail Session"* escalation. No email is sent to any model until user-triggered.

### 5.4 Space Links & Cross-Mode Workflows

- **`SpaceIndex`:** Combines `fulcrum.db` (`spaces.path`, active `tasks`, recent `sessions.title`), lazily cached `.git/config` remote `(host, org, repo)` + short `CONTEXT.md`/`README.md` headers (Tier-2 only), and user-defined `space_mail_rules`.
- **Two-Tier Matching:**
  - *Tier 1 (offline local heuristic on ingest/open):* Explicit `space_mail_rules` → exact `org/repo` / git-host notifications & `#task-number` → stop-word-filtered token overlap against Space basename & active Tasks. Writes `state = 'suggested'` without overwriting `confirmed` or `dismissed` links.
  - *Tier 2 (on-demand Agent):* Triggered via **"Check Spaces"** or Mail Session conversation using `list_spaces_context` + `link_mail_to_space` with a human-readable `reason`.
- **Cross-Mode Bridges:**
  - **Mail → Spaces ("Open Session in `<Space>`"):** Mirrors `start_task_session` (`src-tauri/src/commands/tasks.rs:1978-2003`) — switches to Spaces mode, selects `<Space>`, starts a normal coding Session (`cwd = space.path`) recorded in `mail_sessions`, seeded with the Mail thread context + mail host tools so the Agent can inspect code and draft a grounded reply via `save_mail_draft`.
  - **Mail → Spaces ("Create Task in `<Space>`"):** Pre-fills/creates a Task card on `<Space>`'s board linked back to the Mail thread.
  - **Spaces → Mail:** Coding Sessions with mail tools enabled can search/fetch linked mail and draft replies; clicking a Mail link badge on a Task or Session switches to Mail mode and opens that Mail thread.

### 5.5 Phased Delivery & Out-of-Scope (v1)

- **Phase 1 — Mail Foundation (Fastmail):** Shared left-sidebar footer pill (`Spaces` | `Mail` | `Settings` gear), Settings → Email (Fastmail OAuth2 PKCE + DCR/CIMD + API Token fallback, `keyring` + `0600`), custom JMAP client, `mail.db` + SSE delta sync + FTS5, 3-pane Mail UI (Smart Inbox, safe HTML, Composer, Drafts, SQLite Outbox Undo Send).
- **Phase 2 — Agent Integration:** Shared `MailService` host tools (draft-only), `⌘J` Mail Session sidecar, inline Summarize / Translate / Draft Reply / Phishing Check.
- **Phase 3 — Space Links & Cross-Mode Bridge:** `SpaceIndex`, Tier-1 local badges + Tier-2 `list_spaces_context`/`link_mail_to_space`, **"Open Session in Space"** & **"Create Task in Space"** handoffs, bidirectional deep links.
- **Explicitly Deferred (v2+):** Calendar/CalDAV/Contacts UI, IMAP/Gmail/Microsoft Graph adapters, OpenPGP/S/MIME, Send Later scheduler UI, opt-in background LLM daily briefings.

---

## 6. Open Questions & Next Step for Planning (`specify`)

Before writing task-level plans in `specify`, resolve or schedule these as early Phase 1 spikes:

1. **Fastmail Live OAuth2 Spike:** Verify live responses from `https://api.fastmail.com/.well-known/oauth-authorization-server` — specifically whether DCR (`/oauth/register`) vs CIMD grants `urn:ietf:params:jmap:mail` + `urn:ietf:params:jmap:submission` cleanly without manual registration (API Token unblocks JMAP work in parallel either way).
2. **`router.rs` Extraction Boundary:** Confirm the exact helper split (`agent/session/host_dispatch.rs`) so `router.rs` stays ≤ 1307 code lines and `session/mod.rs` stays ≤ 1586 code lines under `scripts/check-file-size.sh`.
3. **Sync Window & Cache Bounds:** Decide initial bootstrap horizon (e.g., 90 days / 500 threads) and disk retention policy for downloaded attachments in `<data_dir>/archimedes/mail-blobs/`.
4. **ADRs to Capture During Planning/Implementation:** Consider recording ADRs (checking `ls docs/decisions/ | grep -oE '^[0-9]{4}' | sort | uniq -d` for no new collisions) for:
   - Amending ADR 0095 for the unified bottom-of-sidebar 3-segment pill dock (`Spaces` | `Mail` | `Settings` gear) replacing the standalone `SpacesList` Settings text row (and updating the corresponding bottom-band pin in `SpacesList.test.tsx`)
   - Separate `mail.db` vs `fulcrum.db`
   - Draft-only Agent mail host tools (no `send_mail` verb)
   - Mail Session `cwd` isolation (`<data_dir>/archimedes/mail-workspace/` without `upsert_space`)
5. **Glossary Updates:** Add the settled terms (**Client Mode**, **Mail account**, **Mail thread**, **Mail Session**, **Space Link**) to `CONTEXT.md` when Phase 1 lands.
6. **Next step:** Create a Task card (or start a fresh `specify` session referencing `docs/research/mail-mode-fastmail-design.md`) to turn Phases 1–3 into concrete, TDD-sequenced implementation tasks.
