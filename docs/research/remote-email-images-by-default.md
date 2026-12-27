---
status: current
last-verified: 2026-12-27
verified-by: local code research — 3 parallel researchers, main-agent source verification (2026-12-27)
task: tsk_e0df0ea1-6462-4b93-b450-74173b6601f0
---

# Remote email images by default — research

## Executive summary

**Research question:** What is the smallest backward-compatible way to add a persistent **Settings → Reading** switch that automatically loads HTTPS remote images for every sender, while preserving current privacy behavior when the switch is off?

**Recommendation:** Add `remote_images_enabled_by_default: bool` to Rust `MailSettings` with `#[serde(default)]` and `false` in `Default`, mirror it as `remoteImagesEnabledByDefault: boolean` in the TypeScript type with `false` in every complete default/fixture, and OR it into the existing automatic-load decision in `MailReadingPane`. Reuse `SafeEmailHtml` unchanged: its existing automatic-load path already restores `data-remote-src` to `src`, changes CSP from `img-src data:;` to `img-src data: https:;`, and suppresses the blocked-images banner.

This requires **no database-schema migration, sanitizer change, CSP change, new IPC command, or new store action**. Existing settings JSON is stored as one value in `mail_settings`; missing fields deserialize through serde defaults. The global switch must intentionally bypass sender-domain and DMARC checks only when enabled; those checks remain the fallback when it is disabled.

The privacy consequence is explicit: enabling the switch permits remote content and tracking pixels from **every sender**, including senders without a trusted-domain rule or passing authentication. The default remains off. The Reading row should state that consequence next to the switch.

## Findings

### 1. Current ingestion and rendering pipeline

- Rust sanitization runs during message ingest and stores sanitized HTML plus `has_remote_images` on the message (`src-tauri/src/mail/sync.rs:697-721`). The sanitizer finds `img[src]` values beginning with `http://`, `https://`, or `//`, moves each normalized value to `data-remote-src`, removes `src`, and records that remote images exist (`src-tauri/src/mail/sanitize.rs:312-340`). This happens regardless of the proposed setting; the global option should not alter stored message content.
- `SafeEmailHtml` defines a restrictive default CSP, `img-src data:;`, and a remote-enabled CSP, `img-src data: https:;` (`src/components/mail/SafeEmailHtml.tsx:37-40`). Its `restoreRemoteImages` helper replaces each `data-remote-src` attribute with `src` (`src/components/mail/SafeEmailHtml.tsx:42-47`).
- Automatic loading is already a derived value: `effectiveRemoteLoaded = remoteLoaded || autoLoadRemoteImages` (`src/components/mail/SafeEmailHtml.tsx:176`). When true, the document memo restores remote sources and selects the HTTPS-enabled CSP (`src/components/mail/SafeEmailHtml.tsx:182-187`). When false, the original sanitized HTML and restrictive CSP remain in use. The blocked-images banner is conditioned on `hasRemoteImages && !effectiveRemoteLoaded` (`src/components/mail/SafeEmailHtml.tsx:294`).
- `MailReadingPane` currently computes `domainAllowed` only when the normalized sender domain is in `remoteImageAllowedDomains` **and** `headerAuthenticityConfirmed(message.authResults)` is true (`src/components/mail/MailReadingPane.tsx:175-182`). The authenticity helper accepts only case-insensitive DMARC `pass`; SPF and DKIM alone do not qualify (`src/components/mail/mailReadingHelpers.ts:24-33`). That result is passed as `autoLoadRemoteImages` (`src/components/mail/MailReadingPane.tsx:386-396`).
- Per-message manual loading is independent component state in `SafeEmailHtml`; clicking the banner sets `remoteLoaded` (`src/components/mail/SafeEmailHtml.tsx:151,168-176,294-312`). Switching HTML resets that local state (`src/components/mail/SafeEmailHtml.tsx:168-174`), while `MailReadingPane` keys the component by message id (`src/components/mail/MailReadingPane.tsx:387-388`).

**Implication:** the smallest integration is an additional OR term at the `MailReadingPane` decision boundary, not a second rendering implementation. For example, the effective automatic-load value becomes `remoteImagesEnabledByDefault === true || domainAllowed`. This preserves manual loading and the existing trusted-domain path in both modes. It also makes disabling the global switch immediately return rendering to the existing policy.

**Protocol-relative and HTTP sources:** ingestion currently moves HTTP, HTTPS, and protocol-relative URLs into `data-remote-src` (`src-tauri/src/mail/sanitize.rs:329-333`), and the existing frontend restoration helper restores every deferred value regardless of scheme (`src/components/mail/SafeEmailHtml.tsx:42-47`). The remote-enabled CSP permits only `https:` (`src/components/mail/SafeEmailHtml.tsx:39-40`), but a CSP string and jsdom `srcdoc` assertions do not prove actual browser network blocking, especially for protocol-relative URLs whose resolution depends on the document base scheme. This feature should preserve the existing renderer and make its positive guarantee only deferred HTTPS restoration; it should not claim a new HTTP or protocol-relative blocking guarantee without browser-level evidence.

### 2. Persistence and backward compatibility

- Rust `MailSettings` uses camelCase serde names and per-field defaults (`src-tauri/src/mail/types.rs:451-515`). Existing opt-in booleans such as `auto_suggest_spaces`, `swipe_mouse_enabled`, and `write_like_me` use `#[serde(default)]` (`src-tauri/src/mail/types.rs:462-468,490-500`). The existing remote-image allowlist also uses `#[serde(default)]` (`src-tauri/src/mail/types.rs:477-480`).
- `MailSettings::default()` explicitly initializes every field, including an empty remote-image domain list (`src-tauri/src/mail/types.rs:517-544`). The new field must be added both to the struct and this implementation.
- Persistence is JSON in the existing `mail_settings` key/value table. `get_settings` deserializes stored JSON or returns `MailSettings::default()` when no row exists; `save_settings` serializes the complete struct and upserts the JSON value (`src-tauri/src/mail/db/accounts.rs:436-461`). Adding a field therefore needs **no SQL migration**.
- The service and Tauri commands already pass complete `MailSettings` values (`src-tauri/src/mail/service.rs:705-718`; `src-tauri/src/commands/mail/accounts.rs:55-64,135-151`). The frontend IPC wrappers likewise already transfer the full object (`src/lib/tauri/commands/mail.ts:68-74`). No new command or payload shape is needed.
- Frontend `MailSettings` mirrors the Rust fields (`src/lib/tauri/mailTypes.ts:273-296`). Complete defaults exist in both `defaultMailSettings()` (`src/store/mailDefaults.ts:37-62`) and `DEFAULT_MAIL_SETTINGS` (`src/components/settings/AccountsSection.tsx:57-79`). `mergeMailSettings` spreads stored/partial values over `DEFAULT_MAIL_SETTINGS` (`src/components/settings/AccountsSection.tsx:82-90`), providing a frontend fallback for older or incomplete objects.
- The Zustand store already loads and saves the complete settings object (`src/store/mail.ts:117,280-290,946-954`). Existing domain actions show the update pattern—spread the current settings, change one field, and call `saveSettings` (`src/store/mail.ts:555-577`). A dedicated store action is optional; the Reading section can use the existing `saveSettings` directly, as its other controls already do.
- Existing backend compatibility coverage deserializes `{}` and compares it with `MailSettings::default()` (`src-tauri/src/mail/types.rs:641-663`; `src-tauri/src/mail/tests/snooze.rs:325-341`; `src-tauri/src/mail/tests/compose_ai.rs:434-442`). Database, service, and IPC round trips already exist at `src-tauri/src/mail/db/tests/mod.rs:111-172`, `src-tauri/src/mail/tests/service.rs:1063-1077`, and `src-tauri/tests/mail_ipc.rs:166-195`.

**Required test emphasis:** explicitly assert that the new field is false for `{}`, false in `MailSettings::default()`, serialized under the expected camelCase key, and persists true through a save/reload round trip. The generic `{}` equality tests alone will not prove the new field's intended default if both the struct default and deserialization default were changed incorrectly together; a direct assertion is needed.

### 3. Reading settings, switch behavior, and search

- `ReadingSection` reads the mail store, merges settings over defaults, and saves complete settings objects (`src/components/settings/ReadingSection.tsx:34-46,65-87`). It currently contains Mark as read, Translation model, and Allowed remote-image domains rows (`src/components/settings/ReadingSection.tsx:89-177`). This is the appropriate location for a new switch row.
- `SettingsRow` exposes `data-setting-id`, which is the search jump/highlight target (`src/components/settings/primitives.tsx:47-90`). `SettingsPage` already knows how to focus controls with `role="switch"` (`src/components/settings/SettingsPage.tsx:62-71,223-266`). The new row should use a unique id such as `reading.remote-images-default` and an accessible switch label.
- The shared Radix-based `Switch` supports `checked`, `aria-label`, and `onCheckedChange` (`src/components/ui/switch.tsx:10-48`). Existing settings tests demonstrate rendering `aria-checked` from stored state and verifying the exact saved patch (`src/components/settings/GeneralSection.test.tsx:42-72`). `ReadingSection` tests already seed the store and mock `saveSettings` (`src/components/settings/MailSettingsSections.test.tsx:61-91,145-209`).
- Search entries are declared in `SETTINGS_INDEX`; Reading entries are at `src/components/settings/settingsIndex.ts:194-218`. Search matches titles, descriptions, sections, and keywords (`src/components/settings/settingsIndex.ts:477-532`). Add a separate entry for the global switch with keywords such as `images`, `remote`, `tracking`, `pixels`, `privacy`, and `automatic`, and make its description disclose tracking pixels from all senders.
- `SettingsSearch.test.tsx` has both query/ranking tests and an index-to-DOM integrity test (`src/components/settings/SettingsSearch.test.tsx:54-87,185-231`). The integrity test automatically requires each indexed id to have a matching `data-setting-id`; a focused search assertion for the new entry is still worthwhile.

**Recommended row behavior:** render `checked={effectiveSettings.remoteImagesEnabledByDefault}` and on change call `saveSettings({ ...effectiveSettings, remoteImagesEnabledByDefault: checked })`. Tests should verify default-off rendering, on and off saves without dropping other settings, and search discoverability.

### 4. Regression-test placement and compatibility fixtures

- `SafeEmailHtml.test.tsx` already proves the core behavior: blocked by default, click-to-load restores `src` and enables HTTPS CSP, local opt-in resets with new HTML, and `autoLoadRemoteImages=true` suppresses the banner (`src/components/mail/SafeEmailHtml.test.tsx:10-63,66-91,127-163`). These tests cover the rendering primitive; the missing integration is proving that the **global setting** reaches that prop.
- `MailReadingPane.test.tsx` already has an authentication-gated automatic-load suite (`src/components/mail/MailReadingPane.test.tsx:424-534`). Add global-enabled cases using a sender with no allowed domain and no passing DMARC. Assert that `srcdoc` contains `src="https://…"`, contains `img-src data: https:`, lacks `data-remote-src`, and has no blocked banner. Keep the existing off-mode negative cases unchanged to prove preserved behavior.
- A direct `SafeEmailHtml` test with `autoLoadRemoteImages=true` and both HTTPS and HTTP deferred sources can pin restoration plus HTTPS-only CSP. The Reading-pane integration test is still required; testing only `SafeEmailHtml` would not catch failure to thread the setting.
- Full TypeScript `MailSettings` literals must be updated when the required boolean is added. Direct full-object sites found are `src/store/mail.test.ts:192-216`, `src/components/mail/MailWorkspace.test.tsx:279-302`, and `src/components/mail/MailThreadList.test.tsx:260,417-435`, in addition to the two production default objects. Other tests commonly spread `defaultMailSettings()` and need no fixture edit.
- Avoid adding coverage to `src/components/settings/SettingsPage.test.tsx`: it is already in the zero-headroom test baseline (`scripts/file-size-baseline-test.txt:9`). Use `MailSettingsSections.test.tsx`, `SettingsSearch.test.tsx`, and the mail rendering test files instead. `src/store/mail.ts` is also baselined (`scripts/file-size-baseline.txt:21`), so keeping the new toggle in `ReadingSection` avoids unnecessary growth there.

## Evidence

All findings above are direct local-code observations in worktree `/home/daniel/Coding/Archimedes/fulcrum-remote-email-images`, branch `feature/enable-remote-email-images-default`, based on `main` at `75e5a21`. Citations use repository-relative `path:line` anchors verified on 2026-12-27.

Three independent local researchers covered (1) rendering/ingestion, (2) persistence/defaults, and (3) Reading UI/search/tests. The main agent re-read the decisive structs, persistence functions, rendering decisions, defaults, and tests before recording them. Existing project design documentation also establishes remote images blocked by default as the current safety posture (`docs/research/mail-mode-fastmail-design.md`, “Smart Inbox & HTML safety” and “Safe HTML rendering” sections).

No external/web sources were needed: the decision is determined by this codebase's existing types and rendering seams. GitHub tracker resolution was unavailable (`gh repo view` could not connect), and no tracker is named in `AGENTS.md` or existing card/report frontmatter; no tracker mirror was attempted.

## Unresolved contradictions

None found in the decisive paths.

One documentation mismatch is worth noting but does not block this work: an old comment in `MailReadingPane.test.tsx:424-431` says DMARC **or DKIM** pass qualifies, while the implementation and helper accept only DMARC pass (`src/components/mail/mailReadingHelpers.ts:29-33`) and the tests enforce that behavior. The implementation and executable tests are the current evidence. This comment cleanup is separate from the requested feature.

## Gaps

- **Next step:** plan the single-field settings change and its regression tests from this report, beginning with Rust/frontend defaults and serde compatibility, then the Reading switch/search entry, then the `MailReadingPane` automatic-rendering integration.
- Browser-level network behavior is not exercised by jsdom `srcdoc` assertions. Existing tests can pin the generated HTML/CSP contract, but a manual smoke test should confirm actual HTTPS image loading for an unlisted, unauthenticated sender. HTTP and protocol-relative behavior should be inspected separately; neither jsdom nor the CSP string alone proves that protocol-relative requests are blocked.
- Enabling the global option intentionally removes the existing sender authentication gate for automatic loading. That is required behavior, not an unresolved implementation choice; the UI copy and tests should make the tracking-pixel consequence visible.
