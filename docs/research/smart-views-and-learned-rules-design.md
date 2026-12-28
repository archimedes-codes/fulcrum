---
status: current
last-verified: 2026-12-28
verified-by: research Path B design session grounded against fulcrum main (5b376f6)
---

# Smart Views, Reminders & Learned Rules — Approved Design

**Topic slug:** `smart-views-and-learned-rules`

---

## 1. Settled Terminology & Product Boundaries

All existing Fulcrum domain terms follow `CONTEXT.md`. Key terms and boundaries settled in this design:

- **Triage Category (`smart_category`):** A local-only classification assigned to each message/thread in `mail.db`: `direct` (non-automated human mail; internal fallback), `notifications`, `newsletters`, `invitations`. Never mutates JMAP mailboxes or server labels.
- **Smart View:** A standalone, saved dynamic query in the sidebar (built on `src-tauri/src/mail/db/search_query.rs`) with its own live unread badge and pagination. Mutually exclusive with selecting a Mailbox (just like `Snoozed`). Replaces the old "Smart Inbox" mailbox sub-filter.
- **Reminders:** The primary built-in Smart View (`needs:action OR is:waiting`), replacing the old `People` bucket. Combines incoming emails that expect a reply/action (`needs:action`) with outgoing sent threads that have not received a reply after a configurable wait window (`is:waiting`).
- **Learned Rule:** A deterministic local rule stored in `mail.db` (`mail_classification_rules`), created either by a user reclassifying a sender/domain, approved from an agent proposal, or saved once by the opt-in Learn-Once AI Classifier.
- **Learn-Once AI Classifier:** An opt-in, tool-less single-turn LLM fallback (`SessionManager::run_single_turn`) that evaluates an unknown sender **once** and compiles the decision into a local `learned_once` rule so the same sender is never sent to an LLM twice.
- **ADR 0130 invariant (non-negotiable):** All new tables (`mail_smart_views`, `mail_classification_rules`, `mail_thread_reminders`) and preferences live in `mail.db`, never `fulcrum.db`.
- **ADR 0131 invariant (non-negotiable):** Classification, Smart Views, Reminders, and agent rule/view proposals are strictly local and reversible — no autonomous sending and no silent JMAP folder/label mutations. Any LLM prompt uses random-nonce untrusted-input delimiters (`wrap_untrusted_block` in `src-tauri/src/mail/ai_actions.rs`). If any new host tool is added to `src-tauri/src/agent/host_tools/specs.rs`, it must obey the `read` / `subagent` substring ban.

---

## 2. Why the Current Smart Inbox Fails

Grounded against `main` (`5b376f6`):

1. **Mental model mismatch:** `MailSidebar.tsx:361-383` renders "Smart Inbox" above "Mailboxes", making `People / Notifications / Newsletters / Invitations` look like top-level inboxes. In reality, `setSmartFilter` (`src/store/mail.ts:409-431`) keeps `activeMailboxId` unchanged and ANDs `mailbox_id` with `smart_category` (`src-tauri/src/mail/db/threads.rs:23-35`). Viewing *Sent*, *Archive*, or *Trash* and clicking *People* silently filters that folder instead of Inbox, and no unread badges are shown.
2. **Precedence bug in `classify.rs`:** `classify_smart_category` (`src-tauri/src/mail/classify.rs:17-37`) checks `List-Unsubscribe` / `List-Id` *before* `Precedence`, `Auto-Submitted`, and `noreply@`. Transactional SaaS/GitHub/bank alerts with an unsubscribe header are misfiled as **Newsletters** instead of **Notifications**.
3. **Catch-all `People` noise:** Only 7 hardcoded local-part prefixes (`noreply`, `no-reply`, `no_reply`, `notifications`, `mailer-daemon`, `donotreply`, `do-not-reply`) match `Notifications`; senders like `billing@`, `receipts@`, `orders@`, `support@`, `alerts@`, `security@` fall through to `People`.
4. **Thread rollup flips on reply:** `rebuild_thread_summary_tx` (`src-tauri/src/mail/db/threads.rs:380-405`) overwrites `smart_category` on every message in ascending `received_at` order. Replying to a notification, newsletter, or invitation classifies the user's own reply as `People` and moves the entire thread into `People`.
5. **Frozen at ingest, no offline re-evaluation:** `mail_messages.headers_json` (`src-tauri/src/mail/db/mod.rs:118`) is currently stored as empty `'{}'` (`src-tauri/src/mail/db/messages.rs:522`), discarding `List-Id`, `Precedence`, `Auto-Submitted`, and `has_calendar_part` after ingest. Users cannot reclassify senders, teach rules, or re-evaluate existing mail.

---

## 3. Chosen Approach

### 3.1 Data Model (`mail.db`)

1. **`mail_smart_views`**
   ```sql
   CREATE TABLE IF NOT EXISTS mail_smart_views (
       id TEXT PRIMARY KEY,
       account_id TEXT,               -- NULL = applies to all accounts
       name TEXT NOT NULL,
       icon TEXT NOT NULL,
       query TEXT NOT NULL,           -- parsed by search_query.rs
       sort_order INTEGER NOT NULL,
       is_builtin INTEGER NOT NULL DEFAULT 0,
       is_hidden INTEGER NOT NULL DEFAULT 0,
       created_at_ms INTEGER NOT NULL
   );
   ```
   Ships with 4 editable/hideable built-in Smart Views:
   - **Reminders** (`id = 'builtin:reminders'`) → `needs:action OR is:waiting`
   - **Notifications** (`id = 'builtin:notifications'`) → `in:inbox category:notifications`
   - **Newsletters** (`id = 'builtin:newsletters'`) → `in:inbox category:newsletters`
   - **Invitations** (`id = 'builtin:invitations'`) → `in:inbox category:invitations`

   Users who still want a plain human-mail view can create a custom Smart View with `in:inbox category:direct`.

2. **`mail_classification_rules`**
   ```sql
   CREATE TABLE IF NOT EXISTS mail_classification_rules (
       id TEXT PRIMARY KEY,
       account_id TEXT,               -- NULL = global across accounts
       match_type TEXT NOT NULL,      -- 'sender_email' | 'sender_domain' | 'list_id' | 'subject_contains' | 'query'
       match_value TEXT NOT NULL,     -- normalized lowercase
       target_category TEXT NOT NULL, -- 'direct' | 'notifications' | 'newsletters' | 'invitations'
       source TEXT NOT NULL,          -- 'user' | 'agent_approved' | 'learned_once'
       reason TEXT,
       enabled INTEGER NOT NULL DEFAULT 1,
       created_at_ms INTEGER NOT NULL,
       last_matched_at_ms INTEGER
   );
   ```

3. **`mail_thread_reminders`**
   ```sql
   CREATE TABLE IF NOT EXISTS mail_thread_reminders (
       account_id TEXT NOT NULL,
       thread_id TEXT NOT NULL,
       kind TEXT NOT NULL,            -- 'needs_action' | 'waiting_for_reply'
       summary TEXT,                  -- optional short AI action hint
       due_at_ms INTEGER,             -- optional parsed/inferred due timestamp
       last_message_id TEXT NOT NULL, -- resets dismissal if a newer message arrives
       dismissed_at_ms INTEGER,       -- non-null when explicitly dismissed
       updated_at_ms INTEGER NOT NULL,
       PRIMARY KEY (account_id, thread_id)
   );
   ```

4. **Thread override & persisted classification signals**
   - Add nullable `smart_category_override TEXT` to `mail_threads` for one-off thread reclassification without creating a sender rule.
   - Populate the existing `mail_messages.headers_json` column on ingest with `{ "listId": ..., "precedence": ..., "autoSubmitted": ..., "hasCalendarPart": ... }` so rule edits and heuristic upgrades can reclassify existing local mail offline without JMAP refetch.

---

### 3.2 3-Layer Classification Pipeline

Messages are evaluated deterministically top to bottom:

1. **Layer 1 — User & Learned Rules (highest priority)**
   - Specificity order: thread `smart_category_override` → exact `sender_email` → `list_id` → `sender_domain` → `subject_contains` / `query`.
   - Tie-breaker within the same specificity: `user` > `agent_approved` > `learned_once`, then newest `created_at_ms`.
2. **Layer 2 — Fixed Deterministic Heuristics (`src-tauri/src/mail/classify.rs`)**
   - **Invitations:** `has_calendar_part` or `Content-Type: text/calendar`.
   - **Notifications (checked *before* `List-Unsubscribe`):** `Auto-Submitted` (≠ `no`), `Precedence: bulk|list|junk`, or expanded automated local-parts (`noreply`, `no-reply`, `no_reply`, `donotreply`, `do-not-reply`, `notifications`, `alerts`, `billing`, `receipts`, `orders`, `invoice`, `security`, `support`, `mailer-daemon`).
   - **Newsletters:** non-empty `List-Id` or `List-Unsubscribe`.
   - **Direct (`direct`, mapped cleanly from legacy `"people"` rows):** Fallback.
   - **Thread rollup fix (`rebuild_thread_summary_tx`):** Ignore messages whose `from` address matches the account's own addresses (`mail_accounts.email` or `mail_identities.email`) when determining the thread's `smart_category`, unless every message in the thread is from the user.
3. **Layer 3 — Opt-In Learn-Once AI Classifier (disabled by default)**
   - Controlled by a toggle in **Settings → AI & Models** (reuses the configured Mail AI model).
   - Fires **only** for newly synced incoming messages that matched no Layer 1 rule and fell through to `direct`.
   - Sends only sender display name, sender email, subject, and a bounded snippet (never full body or attachments) via tool-less `SessionManager::run_single_turn` with `wrap_untrusted_block` nonce framing.
   - Returns `{ category, scope: "email" | "domain", confidence, reason, needsAction?, actionSummary? }`.
   - Persists a `source = 'learned_once'` rule in `mail_classification_rules` so **the same sender is never sent to an LLM twice** (zero ongoing token cost per known sender).

---

### 3.3 Reminders Engine (`needs:action` & `is:waiting`)

1. **Incoming — Needs Action / Reply (`needs:action`)**
   - **Local zero-cost baseline:** Thread is in Inbox, `smart_category = 'direct'`, latest message is **not** from the user's own account/identities, not dismissed for `last_message_id`, and user is addressed (preferring direct `To:` over CC-only). Automatically clears when the user replies, archives, snoozes, moves to Trash/Junk, or clicks **Dismiss**.
   - **Agent-assisted enrichment (when Mail AI is enabled):** Single-turn check on incoming `direct` messages can set `needs_action = false` for pure FYIs/acknowledgements (*"Sounds good, thanks!"*) and attach a 1-line `summary` + optional `due_at_ms` shown as a subtle hint on the thread row.

2. **Outgoing — Waiting for Reply (`is:waiting` / `waiting:<N>d`)**
   - **Deterministic local detection:** Thread whose latest message **is** from the user (`Sent`), not in Trash/Junk/Drafts, not dismissed for `last_message_id`, and `now - last_received_at >= wait_window` (default **3 days**, configurable in `MailSettings` or overridden per Smart View via `waiting:2d`).
   - **Noise reduction:** Local heuristic (or opt-in AI check) skips short closing acknowledgements (*"Thanks!"*, *"Got it"*). Displays a subtle pill (e.g. `"Waiting 4d"`).
   - **Auto-clears** immediately when a new reply arrives (transitioning to `needs_action` if their reply requires action) or via 1-click **Dismiss**.

---

### 3.4 Query Engine & UI

- **Query engine (`src-tauri/src/mail/db/search_query.rs` + `threads.rs`):**
  - Extend `ParsedMailQuery` with `category:<name>` / `-category:<name>`, `to:<term>`, `domain:<domain>`, `needs:action`, and `is:waiting` / `waiting:<N>d`.
  - Add `list_smart_view_threads(account_id, view_id, limit, offset)` and `count_smart_view_unread(account_id)` for live sidebar unread counts and full pagination.
- **Sidebar (`MailSidebar.tsx` + `src/store/mail.ts`):**
  - Replace the "Smart Inbox" section with **Smart Views** (built-in 4 + custom user views, each with an unread badge, plus `+ New View`).
  - Clicking a Smart View sets `activeSmartViewId` and clears `activeMailboxId`; clicking a Mailbox clears `activeSmartViewId`.
- **1-Click Reclassify & Learn:**
  - Show a subtle category chip in the reading pane header and a `Move to category…` menu item on thread rows.
  - Reclassifying updates the thread immediately and offers an inline/toast action: *"Always put `sender@example.com` in Notifications"* (or `*@example.com`), which writes a `user` rule and immediately reclassifies existing local threads from that sender.
- **1-Click Dismiss Reminder:**
  - Threads in **Reminders** expose a quick **Dismiss** action (row hover / reading pane) that sets `dismissed_at_ms` for the current `last_message_id` without archiving the thread.
- **Agent-Assisted Authoring:**
  - **"+ New View" modal:** Manual query input *or* "Describe with AI" (plain-English prompt → tool-less single-turn translation into `search_query.rs` syntax with live preview of matching threads before saving).
  - **"Audit Inbox & Suggest Rules":** On-demand action (or Mail Assistant workflow) that inspects recent Inbox senders and presents a checklist of proposed sender/domain rules with reasons for explicit user approval.
- **Settings Management:**
  - **Mail → Rules & Smart Views** card to view, toggle, edit, reorder, or delete Smart Views and Learned Rules (grouped by `Your rules`, `AI-learned`, and `Built-in heuristics`), configure the default `Waiting for reply` window, toggle the opt-in Learn-Once Classifier, and trigger a local "Re-apply rules" pass.

---

## 4. Rejected Alternatives & Trade-offs

| Alternative | Why Rejected |
|---|---|
| Keep "Smart Inbox" as a mailbox sub-filter | Confusing UX: looks like top-level inboxes in the sidebar, silently filters *Sent/Trash/Archive*, and cannot show unread counts. |
| Separate "Inbox tabs" + separate "Smart Views" | Splits two overlapping filtering concepts across two UI surfaces; Unified Smart Views gives one clean mental model where defaults are editable/hideable. |
| Continuous LLM classification on every incoming email | Unbounded token cost and automatic upload of all incoming mail to remote providers. Learn-Once + local rules achieves near-zero ongoing cost and zero repeat egress per sender. |
| Auto-mutating Fastmail folders/labels via JMAP on rule match | High risk of surprising server-side side effects when an AI-learned or heuristic rule misfires. Local-only first keeps everything instant and reversible; optional JMAP actions can be added later as an explicit opt-in per rule. |
| Keep `People` as the first built-in view | `People` is a passive catch-all that still mixes FYIs with actionable mail and ignores unanswered sent threads. `Reminders` (`needs:action OR is:waiting`) directly answers *"what needs my attention?"* while `category:direct` remains available for custom views. |

---

## 5. Natural Delivery Slices

1. **Slice 1 — Local Smart Views, Reminders Baseline, Fixed Heuristics & User Learned Rules:**
   - `mail.db` schema (`mail_smart_views`, `mail_classification_rules`, `mail_thread_reminders`, `smart_category_override`, populated `headers_json` signals).
   - `classify.rs` precedence & local-part fixes + `rebuild_thread_summary_tx` self-reply fix + local `needs:action` & `is:waiting` detection.
   - `search_query.rs` new operators (`category:`, `to:`, `domain:`, `needs:action`, `is:waiting`, `waiting:<N>d`) + paginated Smart View queries & unread counts.
   - Sidebar Smart Views UI (replacing Smart Inbox), 1-click reclassify + learn sender rule, 1-click Dismiss reminder, and manual Smart View CRUD.
2. **Slice 2 — Agent-Assisted Authoring & Opt-In Learn-Once Classifier:**
   - Natural-language Smart View builder ("Describe with AI" + live preview).
   - "Audit Inbox & Suggest Rules" proposal workflow with explicit approval UI.
   - Opt-in Learn-Once AI Classifier + optional AI `needsAction` / `actionSummary` enrichment + Rules & Smart Views Settings management UI.

---

## 6. Open Questions / Next Step for Planning (`specify`)

Planning (`specify`) for Slice 1 should decide:
1. **Migration of existing `smart_category = 'people'` rows:** Whether to keep `"people"` as the wire/DB token aliased to `direct` in queries (`category:people` and `category:direct` both accepted) or migrate `"people"` → `"direct"` in `mail.db` on startup.
2. **Default `is:waiting` noise filter:** Exact local heuristic for skipping closing sent replies (e.g. body length + absence of `?` / request phrases, or excluding replies matching a short closer list) when AI is disabled.
3. **Unread badge semantics on `Reminders`:** Whether the badge on **Reminders** counts total active reminders (incoming + waiting) or only unread incoming reminders (recommended: total active reminders, since a `Waiting 4d` sent thread is already read but still needs attention).
