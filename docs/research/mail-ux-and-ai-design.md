---
status: current
last-verified: 2026-12-26
verified-by: research Path A + Path B design session grounded against fulcrum main (4783afa)
---

# Mail UX & AI Upgrade — Approved Design

**Topic slug:** `mail-ux-and-ai`

---

## 1. Settled Terminology & Product Boundaries

All existing Fulcrum domain terms follow `CONTEXT.md`. Key terms and boundaries settled in this design:

- **Mail Assistant** (`MailSessionSidecar.tsx`, floating M3 sheet / bottom-right FAB): Fulcrum's multi-turn, tool-using agent conversation running in `mail-workspace/` (`MAIL_SESSION_TOOLS`, draft-only per ADR 0131).
- **Composer AI Flyout** (toolbar sparkle menu + inline streaming review card inside `MailComposer.tsx`): stateless, **tool-less** (`tools: Vec::new()`) single-turn inline writing assistance (`Reply…`, `Write…`, `Improve`, `Fix grammar`, `Shorten`, `Expand`, `Change tone…`, `Translate to…`, `Ask…`). Never modifies a draft until the user clicks `Insert` / `Replace`.
- **Context-aware `⌘J` / `Ctrl+J`:** When focus is inside `MailComposer`, `⌘J` opens the **Composer AI Flyout**. Everywhere else, `⌘J` toggles the **Mail Assistant** (which remains reachable anytime via the bottom-right FAB).
- **Write like me** (`mail/voice.rs`): opt-in (`false` default), per-account, local-only, uncached style sampling of up to 10 sanitized sent emails + quantitative habits, injected only into user-voice writing actions.
- **Snooze** (`mail_snoozes` in `mail.db`): archiving a thread out of Inbox with a local wake-up timestamp (`until_ms`), returning it to Inbox as unread when due unless a newer reply arrived first.
- **ADR 0131 invariant (non-negotiable):** Neither the Mail Assistant nor the Composer AI Flyout can ever send email; every notification/swipe mutation is a reversible triage action (`Archive`, `Trash` non-permanent, `MarkSeen`, `SetFlagged`, `Junk`, `Snooze`).
- **ADR 0130 invariant (non-negotiable):** All new mail tables (`mail_snoozes`) and mail preferences (`MailSettings` fields: swipe slots, `write_like_me`, `answer_token_limit`, `notification_actions`, `mark_read_mode`, `last_translate_language`) live in `mail.db`, never `fulcrum.db` and never expanding `settings.json`'s 32-field contract unnecessarily.
- **Visual language (non-negotiable):** Every new settings, composer, swipe, snooze, and toast surface uses Fulcrum's existing M3 Expressive tokens and primitives (`bg-chat` / `bg-panel` / `bg-popover`, `rounded-[20px]`, `SettingsGroupCard`, `SettingsRow`, `SettingsSidebarButton`, `m3-morph-pill`, `Chip`, `Button`, `Select`, `Switch`).

---

## 2. Chosen Approach (3 Waves) & Rejected Alternatives

### Wave 1 — Mail-First Settings IA + Search, Snooze, Swipe Actions & Undo

#### 2.1 Mail-First Settings Layout, Pruning & Search
- **Sidebar order (reorganized into Mail → Safety → AI & Tools → System)** inside `LeftSidebarShell` using Fulcrum's existing `MutedCaption` group headers and `SettingsSidebarButton` (`m3-morph-pill`, `bg-m3-secondary-container` active pill):
  1. **Mail → General:** Start at login, Hide to tray, **Swipe actions** card (Right, Left, Full Left, Mouse drag toggle), Onboarding (updated mail copy), Linux compatibility (Linux only).
  2. **Mail → Accounts:** Extracted from `EmailSection`: Fastmail OAuth / API token connect, connected account rows (status, credential backend badge, Sync now, Disconnect), sync window & cache summary. Alias `pendingSettingsSection: "email"` → `"accounts"` so existing deep-links continue to work.
  3. **Mail → Appearance:** Theme, Palette (`PalettePicker`), Font size, UI font, Thinking spinner, Thread list quick actions (moved from `EmailSection`).
  4. **Mail → Reading:** Mark as read (`Immediately` / `After 2s` / `Manually`, upgrading boolean `markReadOnView`), Remote images + Allowed remote-image domains (moved from `EmailSection`).
  5. **Mail → Composing:** Undo Send delay (`0s/5s/8s/15s/30s`, moved from `EmailSection`), sender identity / signatures display (`mail_identities`).
  6. **Mail → Notifications:** New mail notifications (`notifyNewMail`), **Notification action buttons** (toggle chips — wired in Wave 3), Agent attention alerts (`attentionAlertsEnabled`), Delay before alerting, Alert sound + Play preview.
  7. **Safety → Privacy & Safety:** "How Fulcrum keeps mail safe" summary card (ADR 0131), **AI session history** (absorbed & renamed from `Detached sessions`), and scoped **Agent Permissions** card (until upstream `coding-tools` is stripped).
  8. **Safety → Shortcuts:** Keyboard shortcuts reference grouped by Mail / Composer / App (`h` Snooze, `e` Archive, `s` Star, `z`/`⌘Z` Undo, context-aware `⌘J`).
  9. **AI & Tools → AI & Models:** **Mail Writing Help** card (`Write like me`, `Answer length limit`, `Try it`, `Mail AI / Translation model`, locality notice, "How it works" card — wired in Wave 2) + existing Model defaults, Configured providers + Quick-add (adding Ollama, LM Studio, Gemini templates), Session naming, External ACP harnesses, and Enabled tools.
  10. **AI & Tools → MCP & Web search** *(or separate `MCP` and `Web search` entries)*: Existing `McpSection` and `WebSearchSection`.
  11. **System → Updates & Diagnostics:** Existing `UpdateSection` (keeps `updatePending` amber dot) + redacted Diagnostics summary, Copy report, Reveal logs folder.
- **Approved removals:**
  - Remove **`Agents`** and **`Skills`** from Settings UI (`SettingsSidebar.tsx`, `SettingsPage.tsx`, `AgentsSection.tsx`, `SkillsSection.tsx`, `AgentCard.tsx`, `GitRemotesCard.tsx` and their tests). Keep `agent_overrides` / `subagent_models` serde fields in `src-tauri/src/config/settings_types.rs` untouched so existing `settings.json` files deserialize without error.
  - Prune verified coding-workspace relics: `Auto-suggest Spaces` (`EmailSection.tsx:541-551`), `Empty-session animation` (`AppearanceSection.tsx:232-259`), `Trust new Spaces by default` (`PermissionsSection.tsx:376-386`), and stale Space/workflow copy in `GeneralSection.tsx`, `McpSection.tsx`, and `SessionsSection.tsx`.
- **Settings Search (`src/components/settings/settingsIndex.ts` + `SettingsSidebar.tsx`):**
  - Sticky `<Input type="search">` pinned at the top of `SettingsSidebar` (`⌘F`/`Ctrl+F` focus, `Esc` clear).
  - Static typed index `{ id, section, label, description, keywords, available?: (ctx) => boolean }` with 4-tier ranking (exact title → prefix → all words in title → all words across title/section/description/keywords), tie-broken by sidebar order, plus a Vitest parity test ensuring every indexed ID maps to a real `data-setting-id` row.
  - Non-empty query swaps sidebar groups in-place for an `m3-morph-pill` ARIA combobox jump list (`↑`/`↓` + `Enter`). Selecting a result switches section, smooth-scrolls `[data-setting-id]` to center, focuses without toggling, and flashes a 1.5s M3 highlight ring (`ring-2 ring-primary/60 bg-m3-primary-container/15`).

#### 2.2 Snooze (End-to-End in `mail.db` + JMAP + UI)
- **Schema (`src-tauri/src/mail/db/mod.rs` + `snoozes.rs`):**
  ```sql
  CREATE TABLE IF NOT EXISTS mail_snoozes (
    account_id TEXT NOT NULL,
    thread_id  TEXT NOT NULL,
    until_ms   INTEGER NOT NULL,
    since_ms   INTEGER NOT NULL,
    no_reply   INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (account_id, thread_id)
  );
  CREATE INDEX IF NOT EXISTS idx_mail_snoozes_due ON mail_snoozes(until_ms);
  ```
- **Operations & Wake-up Scheduler (`src-tauri/src/mail/service.rs`, `sync.rs`):**
  - `mail_snooze_thread(account_id, thread_id, until_ms, no_reply)`: upserts `mail_snoozes` with `since_ms = latest_received_at`, archives thread out of Inbox via `MailMutation::Archive`, re-arms single Tokio wakeup timer (`MIN(until_ms)` via `tokio::sync::Notify`), emits `mail:sync-updated`.
  - `mail_unsnooze_thread(account_id, thread_id, restore_to_inbox)`: deletes `mail_snoozes` row, optionally restores to Inbox via `MoveToMailbox`, emits `mail:sync-updated`.
  - Wake-up task: when `until_ms <= now_ms`, checks whether a newer message (`received_at > since_ms`) already arrived; if `no_reply == true` or thread is already back in Inbox, drops snooze silently; otherwise moves thread back to Inbox + marks unread (`keywords/$seen: null`) via JMAP, deletes snooze row, emits `mail:sync-updated`, and delivers a `"Snoozed email returned"` notification if `notify_new_mail` is enabled.
  - Incremental delta sync (`sync.rs`) auto-deletes `mail_snoozes` rows when a newer reply arrives in Inbox (`received_at > since_ms`).
- **UI:**
  - Virtual **`Snoozed`** view in `MailSidebar.tsx` (with count badge when `> 0`) listing active snoozes ordered by `until_ms ASC`, showing `"Until Tue 9:00 AM"` pill + `Unsnooze` / `Reschedule`.
  - **`MailSnoozeMenu.tsx` popover** (triggered by Swipe Left, `h` shortcut, or row/reading action): Quick times (`Later today 6:00 PM` / `In 3 hours` after 5 PM, `Tomorrow 9:00 AM`, `Tomorrow evening 6:00 PM`, `This weekend Sat 9:00 AM`, `Next week Mon 9:00 AM`), custom date + time picker, and optional `"Only if no reply"` toggle.

#### 2.3 Thread-List Swipe Actions & Real Undo Toast
- **Configuration in `MailSettings` (`mail.db`):**
  - `MailSwipeAction`: `None | Archive | Snooze | Trash | MarkRead | Star | Junk`.
  - Defaults: `swipe_right = Archive`, `swipe_left = Snooze`, `swipe_left_full = Trash`, `swipe_mouse_enabled = false`.
  - Deduplication: `swipe_left == swipe_left_full` renders 1 button; `None` omits a slot.
- **Gesture & Visual Mechanics (`MailThreadList.tsx` + `useThreadSwipe.ts`):**
  - Add `overscroll-behavior-x: none` on `html, body` and thread scroller; attach non-passive `wheel` listener calling `e.preventDefault()` **only** once horizontally locked (blocks macOS/Windows browser back/forward navigation without degrading vertical scrolling). Reject line-mode mouse wheels (`e.deltaMode !== 0`).
  - `6px` deadzone, horizontal lock iff `|dx| > |dy| * 1.5`; ~100ms inactivity timeout for finger-lift + ~500ms coasting lockout (broken early by direction reversal or velocity spike) to swallow trackpad momentum.
  - Optional mouse drag (`swipe_mouse_enabled`): `touch-action: pan-y`, `setPointerCapture` on horizontal lock, suppress trailing `click`.
  - Stage 1 (Reveal): `84px` (1 pill) / `162px` (2 pills), velocity projection (`offset + v * 0.15`), critically damped `350ms` settle (zero overshoot). Clicking a parked row closes it.
  - Stage 2 (Full swipe): `clamp(width * 0.6, open + 48, 300)` morphs outer capsule pill (`280ms` M3 expressive easing) to full width with horizontal icon + label, then plays `200ms` slide-out + `200ms` height collapse (instant under `prefers-reduced-motion`).
  - Drive `transform: translate3d(Xpx, 0, 0)` via `motion` `useMotionValue` with dynamic `will-change: transform` **only** while actively swiping (protects Linux WebKitGTK compositing).
  - Context-aware behavior: `Archive` in Archive/Trash/Junk adapts to `"Inbox"`; `Trash` in Trash is omitted/no-op (no permanent `Destroy`); `Snooze` opens `MailSnoozeMenu`; `MarkRead`/`Star` toggle in-place and spring closed.
- **Real Undo Toast (`MailActionToast.tsx` + `store/mail.ts`):**
  - Upgrade `MailActionToast.tsx` from 2.8s dismiss-only to a **6s Undo snackbar** (pauses while hovered, 4s grace after pointer leave) with an `"Undo"` button + `⌘Z` / `Z` shortcut backed by a `lastUndo` inverse-mutation entry in `useMail`.

---

### Wave 2 — Composer AI Flyout, Streaming & "Write like me"

#### 2.4 Composer AI Flyout (`MailComposer.tsx` + `MailComposeAiCard.tsx`)
- **Entry point:** Sparkle button at the right of `MailComposer`'s formatting toolbar + context-aware `⌘J` / `Ctrl+J` while focus is inside `MailComposer`.
- **All 9 actions in a Radix Popover with submenus:**
  1. `Reply…` *(shown only when replying: `composerDraft.threadId || composerDraft.inReplyTo`)* — inline prompt `"What should the reply say? (optional)"` + 3 one-click chips: `Accept`, `Decline politely`, `Ask for more time`.
  2. `Write…` — inline prompt `"What should it say?"`.
  3. `Improve`
  4. `Fix grammar`
  5. `Shorten`
  6. `Expand`
  7. `Change tone…` → `Friendlier`, `More formal`, `More direct`, `More confident`.
  8. `Translate to…` → searchable 25-language picker with `last_translate_language` pinned first + free-text `"Translate to '{typed}'"` (max 60 chars).
  9. `Ask…` — inline prompt `"What should change?"`.
- **Targeting:** Snapshot `{ start, end, text }` of `MailComposer`'s `<Textarea>` on open. Edit actions target selection if non-empty, else full body; `Write…` / `Reply…` always target full body.
- **Inline Streaming Review Card** (mounted above `<Textarea>`):
  - Shows `Thinking…` → live-streamed plain text (`max-h-[220px]`), header badge `"· like N of your emails"` when voice active, `Insert`/`Replace` (`Enter`), `Stop`, `Try again`, `Discard` (`Esc`), and amber truncation callout (`Change limit`) if `cut: true` (output remains applyable).
  - Apply via `document.execCommand("insertText", false, text)` (fallback `setBody`) + local 1-step `"Undo AI edit"` chip; `htmlVouchRef` drops stale HTML automatically. Never dirties the draft until applied.

#### 2.5 Streaming Backend, Keyless-Local Fix & "Write like me"
- **Fix keyless local providers (`src-tauri/src/agent/session/single_turn.rs:77-81`):** Allow empty `api_key` when the provider base URL is loopback (`localhost` / `127.0.0.1` / `::1`) or `auth_mode` does not require a key. Add Ollama (`http://localhost:11434/v1`), LM Studio (`http://localhost:1234/v1`), and Gemini templates to `KNOWN_PROVIDERS` (`src-tauri/src/config.rs`).
- **Add `SessionManager::run_single_turn_stream` (`single_turn.rs`):**
  - Strictly tool-less (`tools: Vec::new()`), accepts `max_tokens: Option<u32>` (from `MailSettings.answer_token_limit`, default `10_000`, options `5k / 10k / 20k / 50k`), `temperature: Option<f32>`, and `CancellationToken`.
  - Streams `ComposeAssistEvent::{VoiceUsed { count }, Delta { text }, Done { cut, model_used }, Error { message }}` over Tauri 2 `ipc::Channel` (`mail_compose_assist` + `mail_cancel_compose_assist`).
- **Prompt-injection hardening (`src-tauri/src/mail/ai_actions.rs`):**
  - Per-request 16-hex-char random nonce delimiters (`<<<FULCRUM-{hex} {BLOCK}>>>`) + invisible/bidi Unicode stripping.
  - Frame thread history, subject, AND draft/selected text as untrusted data; keep user instruction outside and last (`Task:`).
- **"Write like me" (`mail/quoted.rs`, `mail/voice.rs`) & AI Settings controls:**
  - Add `(account_id, received_at DESC)` index + `list_sent_messages()` in `mail/db/messages.rs`; add bounded Sent fetch (`inMailbox: sent_id`, newest 150) to `jmap/sync.rs` `bootstrap_sync`.
  - `mail/quoted.rs`: strip reply quotes (`On ... wrote:`, Outlook blocks, `>` lines), reject forwards, strip configured `mail_identities` signatures + `--` + repeated cross-email footers (also reuse in `format_thread_for_prompt`).
  - `mail/voice.rs`: local-only, uncached sampling (≤5 same-`To` recipient + up to 10 total via prompt-injection-resistant `in_their_language` word overlap; ≥3 required; max 900 chars/email, 6,000 total; mask URLs → `[link]`, emails → `[email]`; omit subjects & recipient addresses; compute quantitative habits quartiles/greetings/sign-offs/exclamation absence). Injected ONLY for `Write`, `Reply`, `Improve`, `Expand`, `Ask`.
  - Settings under **AI & Models → Mail Writing Help**: `Mail AI model`, `Answer length limit` (`5k/10k/20k/50k`), `Write like me` switch (default `false`, locality-aware caption + one-time remote-egress notice), `Try it` button (`FixGrammar` on `"i can definately come tomorow"`), and "How it works" transparency card.

---

### Wave 3 — Native Cross-OS Configurable Notification Actions

- **Settings & Dispatch (`MailSettings` + `MailService`):**
  - `notification_actions: Vec<MailNotificationAction>` (subset of `Archive`, `MarkRead`, `Trash`, `Star`, `Junk`; default `[Archive, MarkRead]`; canonical display order; rendered via toggle chips in **Settings → Notifications**).
  - Show buttons on single-email arrival notifications (suppress on collapsed `"N new emails"` summaries).
  - Action buttons execute directly in Rust via `MailService::mutate_messages()` on Tokio — **never** waking the webview and **never** raising/focusing a minimized or tray-resident window (`mail:sync-updated` updates UI & badges automatically).
  - Restore body-click navigation to `mail:<accountId>:<threadId>` in `src/hooks/useAttentionAlertClick.ts`.
- **Native Per-OS Backends (`src-tauri/src/attention/delivery/`):**
  All three crates (`zbus 5`, `objc2 0.6`, `windows 0.62`) are already in `Cargo.lock` (zero new external dependencies, zero raw `Command::new` calls):
  - **Linux / BSD (`delivery/bus.rs`):** Extend existing process-lifetime `zbus 5` connection to append `(action_id, label)` pairs after `["default", ""]`, route non-`"default"` `ActionInvoked` to Rust mail dispatcher, discard Wayland `ActivationToken` on background actions, add `replaces_id` + `CloseNotification` withdrawal.
  - **macOS (`delivery/macos.rs`):** Direct `objc2` + `block2` `UNUserNotificationCenter` (`UNNotificationCategory` + `UNNotificationAction` with `options: 0` for silent background execution, `UNUserNotificationCenterDelegate`, `removeDeliveredNotificationsWithIdentifiers`, graceful dev fallback when unbundled).
  - **Windows (`delivery/windows.rs`):** Direct `windows 0.62` WinRT `ToastNotificationManager` XML with `<action activationType="background" .../>` + `HKCU` `AppUserModelId` (`codes.fulcrum.desktop`) + COM `INotificationActivationCallback` + `RemoveGroupedTagWithId` withdrawal.

---

### Rejected Alternatives & Trade-offs

| Alternative | Why Rejected |
|---|---|
| Duplicate provider/API-key config inside a Mail-specific AI page | Fractures Fulcrum's existing multi-provider, OAuth/OIDC/ADC, budget-tracked `ProviderSection.tsx`. Keeping provider config unified in **AI & Models** and adding a Mail Writing Help card avoids duplication. |
| Shipping `tauri-plugin-notification` for macOS & Windows notification actions | Verified in registry sources: `notify-rust 4.18.2` uses deprecated `NSUserNotificationCenter` (collapses 2+ buttons into an `"Options"` dropdown) and `tauri-winrt-notification 0.8.1` loses all clicks once a toast moves to Windows Action Center (~7s) with no background-only activation. All 3 native crates are already in `Cargo.lock`. |
| Keeping `Agents` & `Skills` top-level Settings sections | Coding-workspace relics unused by the narrowed mail tenant (`subagent_enabled: false`); removing their UI while preserving serde fields keeps Settings clean without breaking existing `settings.json` files. |
| Shipping Swipe Actions without Undo or Snooze | Full-swipe Archive/Trash without an Undo button feels unforgiving (`MailActionToast.tsx` is currently dismiss-only), and Snooze is the primary default Left-swipe action. |
| Adding a confirmation-gated MCP `send_draft` flow | Directly violates ADR 0131 (draft-only agent mail tools; human-only send). |

---

## 3. Open Questions / Next Step for Planning (`specify`)

Each wave is cleanly separable into its own `specify` → `implement` slice:

1. **Wave 1 planning must decide:**
   - Exact JMAP mailbox move semantics for `Unsnooze` / `Undo` when a thread belonged to >1 mailbox before archiving/trashing (whether to record prior `mailbox_ids_json` in `mail_snoozes` / `lastUndo` for lossless restore vs moving to Inbox).
   - Whether `Snooze` wakes threads silently when `notify_new_mail` is off, and whether `mail_snoozes` also supports Fastmail's optional `Snoozed` mailbox role if present.
   - Exact `check-file-size.sh` split for decomposing `EmailSection.tsx` into `AccountsSection`, `ReadingSection`, `ComposingSection`, `NotificationsSection`, `PrivacySection`, `ShortcutsSection`.
2. **Wave 2 planning must decide:**
   - Whether `MailAiBar`'s existing `Draft reply` chip keeps one-shot JSON or opens `MailComposer` directly into the `Reply…` streaming review card.
   - Exact persistence location for `voice_acknowledged` (one-time remote egress consent per provider origin in `mail_settings`).
3. **Wave 3 planning must decide:**
   - Per-message notification cap (e.g., send individual actionable notifications for up to 3 new messages, collapsing ≥4 into a buttonless summary banner) vs single-message-only action buttons.
   - macOS `UNUserNotificationCenterDelegate` coexistence with `tauri-plugin-notification` (whether Attention alerts also migrate to `delivery/macos.rs` and `delivery/windows.rs` so `delivery/plugin.rs` can be retired completely).
