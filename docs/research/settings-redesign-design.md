---
status: current
last-verified: 2026-11-30
verified-by: design session (research Path B) grounded against repo tree on 2026-11-30
task: tsk_e7af0d34-b35c-4efa-b939-f119ca740fa5
---

# Settings Redesign — Approved Design

> ## A note on the citations below
>
> This reading cites files the mail-app documentation pass deleted — `ChatStream`, `SpacesList`,
> `TasksBoard`, `TaskDetailDialog`, `PermissionReport.tsx`, `AgentRow.tsx` — so any LINE-NUMBERED
> citation into them is stale, and a reader following one lands on nothing. Its `status:` stays
> `current` because the FINDING outlives the file: the mechanism it measured is elsewhere or is
> still live. Re-check a path before trusting one here.


**Topic slug:** `settings-redesign`

## Settled Terminology

All domain terms follow `CONTEXT.md`:

- **Theme** — the light/dark mode (`system` / `dark` / `light`), orthogonal to **Palette** (ADR 0027).
- **Palette** — one of the seven registered color schemes in `src/lib/palettes.ts` (`Default`, `Dracula`, `Everforest`, `Catppuccin`, `Ayu`, `Rosé Pine`, `Kanagawa`). A single-mode Palette (`modes.length === 1`, currently Dracula) pins its own mode regardless of **Theme** (ADR 0104).
- **Provider** — a user-managed model endpoint in `settings.json` (`providers`).
- **Known provider** — a built-in template in `KNOWN_PROVIDERS` (`src-tauri/src/config.rs`, 20 entries) that appends a pre-filled **Provider** row on selection.
- **Settings door** — the **Settings** command button in the **Session list**'s bottom command band (`src/components/SpacesList.tsx`, ADR 0095).
- **Menu panel** — the flanking 268px island inside Settings (`src/components/settings/SettingsPage.tsx`, ADR 0097) that switches between sections.
- **Updater manifest** (`latest.json`) — the signed updater metadata asset carrying a one-line `notes` summary, distinct from the full markdown **GitHub Release body**.
- **External open** — the Rust `external_open` command (ADR 0051) used for all outbound URLs (never `target="_blank"`, which wry rejects).
- **Session title** — auto-titling (`Name sessions automatically` + `Session naming model`), kept in **General**.

**Explicitly out of scope:** renaming **MCP** → **Connections** and storing user GitHub tokens. The GitHub release-notes fetcher keeps an optional token parameter so a future **Connections → GitHub** seam slots in without re-architecting.

---

## Chosen Approach & Rejected Options

### 1. Full Horizontal Width Across All Settings Sections

**Problem verified in `src/components/settings/SettingsPage.tsx`:**
1. The root `<div className="flex h-full min-w-0">` omits `flex-1`. Inside `App.tsx`'s flex row, the Settings view shrink-wraps to the active section's intrinsic width — collapsing **MCP**, **Providers**, and **Detached sessions** into narrow strips with empty frame background on the right.
2. The inner scroll wrapper caps content at `max-w-4xl` (`896px`).

**Chosen design:**
- Add `flex-1` to `SettingsPage`'s root container so the content island always fills the full width beside the 268px **Menu panel**.
- Remove `max-w-4xl` and `mx-auto` from the inner content wrapper (`w-full px-5 pb-8 pt-4`) so every Settings section uses the full horizontal width wall-to-wall.
- Preserve `SettingsRow`'s two-column alignment (`grid-cols-[minmax(0,1fr)_192px]` and `wide: 280px`) for preference rows, while full-width visual pickers, provider cards, and release notes span the entire card width.

**Rejected options:**
- *Wide centered cap (~1280px)* — still leaves dead gutters on wide monitors, contradicting the owner's preference for wall-to-wall horizontal utilization.
- *Full-width cards with `max-w-prose` on descriptions* — rejected by owner in favor of letting cards and rows fill the full panel width cleanly.

---

### 2. Appearance — Live CSS-Scoped Palette Preview Cards

**Chosen design:**
- Replace the **Palette** `<Select>` dropdown in `src/components/settings/AppearanceSection.tsx` with a responsive full-width `role="radiogroup"` grid (`grid-cols-2 sm:grid-cols-3 lg:grid-cols-4 gap-3`) driven directly by `PALETTES` (`src/lib/palettes.ts`).
- Each card resolves its preview reading via `paletteModeFor(palette, modeOf(settings.theme))` and applies the app's **actual live CSS classes** directly onto the preview frame:
  - Dark reading: `dark theme-default-dark theme-<id>-dark` (or `dark theme-default-dark` for `default`)
  - Light reading: `theme-default-light theme-<id>-light` (or `theme-default-light` for `default`)
- **Verified CSS isolation:** All 12 structural tokens used by the mini mockup (`--color-background`, `--color-frame`, `--color-chat`, `--color-panel`, `--color-composer`, `--color-input`, `--color-foreground`, `--color-foreground-subtle`, `--color-primary`, `--color-primary-foreground`, `--color-border`, `--color-selected`) are explicitly declared on both `.theme-default-light` and `.theme-default-dark` in `src/styles/theme.css`, and every palette stylesheet imports after `theme.css` (in `src/styles/base.css`). Therefore a light preview card cleanly overrides dark tokens inherited from `html.dark` (e.g., when Dracula is active and Theme is set to Light), with zero duplicated color maps.
- **Card anatomy (~96px preview + footer):**
  - Mini workspace frame (`bg-frame`, rounded, `border-border`): left **Session list** sliver with 3 tiny rows (one highlighted `bg-selected`) beside a right transcript island (`bg-chat`) showing 2 message lines (`bg-composer`, `text-foreground`, `text-foreground-subtle`) and an accent pill (`bg-primary text-primary-foreground`).
  - Footer: Palette label, a compact `"Dark only"` badge when `palette.modes.length === 1`, and an active selection ring (`ring-2 ring-primary` / check mark).
- Switching **Theme** (`System` / `Dark` / `Light`) above the grid live-updates every dual-mode card's preview.

**Rejected options:**
- *Hand-maintained JS hex swatch table per palette* — duplicates `src/styles/*.css`, drifts when palettes evolve, and breaks the single-source-of-truth invariant of `PALETTES`.
- *Flat 4-dot color circles* — fails to communicate the island elevation ladder (`frame` / `chat` / `panel` / `composer`) and text contrast.

---

### 3. Providers → Models (Consolidation + Featured Logo Quick-Add)

**Chosen design:**
- **Navigation rename:** Rename the **Menu panel** item from **Providers** → **Models** (updating its icon, accessible name, and tests).
- **Preference placement (settled with owner):**
  - Move **Default model** and **Default thinking level** from `GeneralSection` into a top **Model defaults** card inside the **Models** section.
  - Keep **Name sessions automatically** and **Session naming model** in **General**, alongside `#` MCP mentions, **Attention alerts**, and **Enabled tools**.
- **Quick-add Known providers surface:**
  - Replace the single 20-item `<Select>` + disabled `Add` button with:
    1. **8 featured one-click logo buttons** from `KNOWN_PROVIDERS`:
       `OpenAI`, `Anthropic`, `xAI`, `OpenRouter`, `DeepSeek`, `Kimi`, `MiniMax`, `Z.ai`.
       Each renders a crisp bundled inline SVG mark (`src/components/settings/providerLogos.tsx`, using `currentColor` for full light/dark/palette compatibility) + label; clicking appends the pre-filled **Provider** row immediately.
    2. **"More providers…" `<Select>`** holding the remaining 12 `KNOWN_PROVIDERS` templates (`Z.ai API`, `BigModel`, `BigModel API`, `Alibaba Cloud (China)`, `Alibaba Cloud (Global)`, `Xiaomi MiMo`, and the 6 `OpenCode Go/Zen` wire variants) — selecting an item appends the row immediately without needing a separate `Add` button.
    3. **"Custom provider" button** to append a blank editable **Provider** row.
  - When zero providers are configured, surface the quick-add block prominently so first-run setup is immediate; when providers exist, keep configured provider cards cleanly laid out across the newly unlocked full horizontal width.

**Rejected options:**
- *20 logo buttons for every known provider* — cluttered by 6 OpenCode Go/Zen wire-mode variants and China/Global regional pairs.
- *Remote favicon/logo URLs* — breaks offline, leaks outbound traffic from Settings, and clashes across Palettes.

---

### 4. Web Search — "Get API key" Links

**Chosen design (`src/components/settings/WebSearchSection.tsx`):**
- Add outbound links on each search provider row via `externalOpen(url)` (ADR 0051, matching `ProviderSection.tsx`'s `"Get key"` link):
  - **Brave Search** → `Get key` (`https://api-dashboard.search.brave.com/app/keys`)
  - **Tavily** → `Get key` (`https://app.tavily.com/home`)
  - **Perplexity** → `Get key` (`https://www.perplexity.ai/settings/api`)
  - **Keenable** → `Get key` (exact Keenable API key portal URL to be verified during `specify`)
  - **SearXNG** → `Docs` (`https://docs.searxng.org/`)
  - **DuckDuckGo** → keyless, no link.
- Render each link inline beside the row's description (e.g. `API key for Brave Search API · Get key ↗`) so it stays scannable and never crowds the test badge, play button, or masked key input.

---

### 5. Updates — 12h Automatic Check, GitHub Release Notes & Indicator Dot

This section amends the manual-only launch-check consequence of **ADR 0053**; the full architectural rationale is captured in **ADR 0121** (`docs/decisions/0121-periodic-update-checks-and-github-release-notes.md`).

**Chosen design:**
- **Rust-side GitHub Release body fetch (`src-tauri/src/commands/update.rs`):**
  - Keep all update and GitHub network calls in Rust (ADR 0053, reusing existing `reqwest` — zero new crates, zero capability/ACL changes).
  - Derive `{owner}/{repo}` from the configured updater endpoint URL in `tauri.conf.json` so forks/renames cannot drift.
  - When `check_update` resolves `Some(update)`, issue a bounded (5s timeout) `GET https://api.github.com/repos/{owner}/{repo}/releases/tags/v{version}` with `User-Agent: Fulcrum/{current_version}` and an optional `github_token: Option<&str>` seam (currently `None`, ready for future **Connections → GitHub**).
  - Extend `CheckOutcome::Available` with `releaseUrl: Option<String>` (the GitHub `html_url`, or derived `https://github.com/{owner}/{repo}/releases/tag/v{version}`).
  - If the GitHub API returns a non-empty `body`, use it as `notes`; on any failure (timeout, 403 rate limit, 404, offline), **silently fall back** to `latest.json`'s `update.body` summary. A release-notes fetch failure must never fail `check_update`.
- **12-hour automatic checking:**
  - Add `autoCheckUpdates: boolean` to `AppSettings` / Rust `Settings` (`auto_check_updates`, `#[serde(default = "default_true")]` — defaults ON for new and upgraded installs, toggleable off in Settings → Updates).
  - Persist `lastCheckedAt` in `localStorage` (`archimedes:lastUpdateCheckAt`) so periodic checks do not rewrite `settings.json` every 12 hours.
  - Extract the updater external store from `UpdateSection.tsx` into a shared module (`src/lib/updateStore.ts`) so both `App.tsx`, `SpacesList.tsx`, `SettingsPage.tsx`, and `UpdateSection.tsx` subscribe to one source of truth.
  - In `App.tsx`: when `settings?.autoCheckUpdates` is `true`, schedule a background check shortly after boot (e.g. 5s delay) **only if** `now - lastCheckedAt >= 12h`, and re-arm on a 12h cadence while the app stays open.
  - **Silent background failure rule:** Background checks never transition the store into `checkFailed` (being offline at boot must not paint a red error state). Only explicit manual clicks on **"Check for updates"** surface `checkFailed`.
  - **Manual-only install preserved:** Nothing is ever downloaded or installed without an explicit user click.
- **Updates UI (`src/components/settings/UpdateSection.tsx`):**
  - **Version** row (`version` badge).
  - **Check for updates automatically** toggle row (`Every 12 hours. Updates are never downloaded or installed without your click.`).
  - **Updates** action row with `"Last checked <relative time>"` (when known) + **"Check for updates"** / **"Install update"** / **"Restart to finish"** button.
  - When `phase.kind === "available"`, render a full-width **"What's new in vX.Y.Z"** release-notes area using the shared `AgentMarkdown` component (ADR 0101 — GFM markdown + `OpenAnchor` → `externalOpen`), capped to a comfortable max height with internal scroll, plus a `"View on GitHub ↗"` link.
- **Update indicator dot:**
  - When `phase.kind === "available"` or `phase.kind === "downloaded"`, show a small red notification dot (`size-2 rounded-full bg-destructive`, accessible label/tooltip) on:
    1. The **Settings door** icon in the **Session list** bottom command band (`src/components/SpacesList.tsx`).
    2. The **Updates** button in Settings' **Menu panel** (`src/components/settings/SettingsPage.tsx`).

**Rejected options:**
- *Upload a separate `releasenotes.md` release asset in CI* — requires CI changes, won't populate already-shipped releases, and goes stale if release notes are edited on GitHub post-publish.
- *Fetch GitHub API directly from the React webview* — splits updater networking across two runtimes and complicates future GitHub token injection from Rust.

---

## Boundaries & Interfaces

| Surface | Key files touched (planning baseline) | Contract / Constraint |
|---|---|---|
| Settings layout | `src/components/settings/SettingsPage.tsx` | Root gains `flex-1`; remove `max-w-4xl` cap; `Menu panel` stays 268px |
| Palette picker | `src/components/settings/AppearanceSection.tsx`, new `PalettePicker` component | Driven by `PALETTES` (`src/lib/palettes.ts`); live CSS classes only; preserves `PALETTE_SENTINEL` (`null` save for Default) & `paletteCompleteness.test.ts` |
| Models section | `SettingsPage.tsx`, `GeneralSection.tsx`, `ProviderSection.tsx` (or `ModelsSection.tsx`), new `providerLogos.tsx` | Moves `defaultModel` & `defaultThinkingLevel` only; keeps `sessionNamingEnabled` & `sessionNamingModel` in `GeneralSection`; preserves `.border-t` provider row selectors or updates pinned tests cleanly |
| Web search links | `src/components/settings/WebSearchSection.tsx` | Uses `externalOpen` (ADR 0051); no `target="_blank"` |
| Updater backend | `src-tauri/src/commands/update.rs`, `src-tauri/src/config.rs`, `src/lib/tauri/types.ts`, `src/lib/update.ts` | Adds `autoCheckUpdates` (`default_true`), `releaseUrl` on `CheckOutcome::Available`, and Rust-side GitHub Release body fetch with `latest.json` fallback |
| Updater frontend & dot | `src/lib/updateStore.ts`, `src/App.tsx`, `src/components/SpacesList.tsx`, `src/components/settings/SettingsPage.tsx`, `src/components/settings/UpdateSection.tsx` | Remember `AGENTS.md`: `App.test.tsx` mocks `./lib/tauri` via `importActual` — any new boot call in `App.tsx` must be mocked there (and `update.ts` is a separate module from `tauri.ts` per ADR 0074). Reuse `AgentMarkdown` (ADR 0101). |

---

## Open Questions / Next Step

Planning (`specify`, started in a fresh session) should verify and resolve these implementation details:

1. **Keenable API key portal URL:** Verify the exact sign-up / API key management URL for Keenable in `WebSearchSection.tsx` (check `docs/research/keenable-as-a-search-provider.md` or live docs).
2. **`tauri.conf.json` updater endpoint slug:** `src-tauri/tauri.conf.json` currently points at `danielcherubini/archimedes-desktop/releases/latest/download/latest.json` while `gh repo view` reports `archimedes-codes/archimedes`. Confirm whether `reqwest` following GitHub's 301 redirect on `api.github.com/repos/danielcherubini/archimedes-desktop/...` works cleanly or whether the endpoint URL itself should be updated in the same PR (out-of-band check before changing any updater endpoint).
3. **File-size ratchet (`scripts/check-file-size.sh`):** Keep new visual pickers (`PalettePicker`, `providerLogos.tsx`, `updateStore.ts`) in focused sibling modules so no settings file crosses the 800-code-line gate or grows a baselined file.
4. **Test migration:** Renaming `Providers` → `Models`, moving `Default model` / `Default thinking level`, replacing the `Palette` `<Select>` with a `radiogroup`, and replacing the `"Add a known provider…"` `<Select>` will touch assertions in `SettingsPage.test.tsx`, `paletteCompleteness.test.ts`, and `UpdateSection.test.tsx` — plan test updates cleanly alongside each task (TDD).
5. **Suggested delivery split:** This naturally slices cleanly into independent tracks (Layout + Web Search links / Palette preview grid / Models consolidation + Logo buttons / Rust release-notes fetch + 12h auto-check + Update UI & indicator dot) for parallel or staged execution under `specify`.
