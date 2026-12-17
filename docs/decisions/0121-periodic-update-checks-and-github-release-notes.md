---
status: accepted
date: 2026-11-30
superseded-by:
---

# Periodic 12-hour background update checks and Rust-side GitHub Release notes fetch (amends ADR 0053)

> ⚠ **This number is shared with another ADR.** A second ADR carries the same number, and
> a bare "ADR 0121" citation cannot tell them apart — **cite the slug, not the number**.
> The files were NOT renumbered: 90 bare citations point at 0121 across the repo, and
> moving one would leave every one of them resolving to the WRONG decision, which is a
> silent mis-direction and worse than an ambiguous one.
>
> The other one is the Search provider as host-tool territory (`0121-a-search-provider-is-host-tool-territory-and-the-search-providers-seam-is-rejected.md`).

**ADR 0053** established two things: (1) the auto-updater is driven from Rust behind our own commands with no `@tauri-apps/plugin-updater` / ACL exposure in the webview, and (2) nothing checks for updates on launch — Settings → Updates' manual button is the only trigger.

This ADR **keeps** ADR 0053's Rust-owned seam, capability boundary, three-way check result, progress coalescing, and **manual-only download/install**, and **amends** only its final consequence: the Client now performs an automatic background update check every **12 hours** (default ON, user-disableable), surfaces a subtle indicator dot when an update is available, and enriches available updates with the full markdown **GitHub Release body** fetched in Rust.

## Context

In practice, a manual-only check buried inside Settings → Updates meant users rarely discovered shipped updates, and even when they clicked "Check for updates", the panel displayed only `latest.json`'s one-line summary (`vX.Y.Z — N changes: URL`) rather than the actual changelog describing what changed.

## Decision

1. **Default-on 12-hour automatic checks with an opt-out toggle.**
   - `autoCheckUpdates` is stored in client-side `localStorage` under the key `archimedes:autoCheckUpdates`, **not** in `settings.json`. Its default is **on** — an absent key reads as ON, so existing installs participate automatically, and only an explicit opt-out (`"false"`) disables checks. The toggle lives in Settings → Updates.
   - **Why not `settings.json`:** the Rust `Settings` struct is owned by the pinned crates.io crate `fulcrum-harness = "0.7.0"` (re-exported from `fulcrum_harness::config_types`), not by this repository. That struct declares no catch-all for unknown keys, and the desktop rewrites the whole file from it on every save (`write_settings`), so a desktop-only field would be silently dropped on the next write. Adding it would mean changing the engine's published shape. Rust also has no updater timer — the 12-hour cadence lives in the webview — so there is no Rust consumer that would need the value server-side.
   - The check cadence (`12h`) is tracked client-side via `localStorage` (`lastCheckedAt`, key `archimedes:lastUpdateCheckAt`) so periodic checks do not rewrite `settings.json`. On launch (after a short settle delay) the Client checks if ≥ 12 hours have elapsed since the last check, **or** if the last run closed with an update on offer (`archimedes:updateOfferPending`). The offer itself lives only in memory, so without that second condition a relaunch inside the window would hide an update the previous run had found. The flag is cleared by any answer that reports up-to-date, so a stale flag costs one request and never a wrong answer. It re-checks on a 12-hour timer while running.
   - **Background checks fail silently.** An offline boot or transient 5xx during an automatic check must never surface `checkFailed` in the UI; only an explicit manual click on **Check for updates** enters the `checkFailed` error state.
   - **Download and install remain strictly manual.** Nothing is ever downloaded, staged, or installed without an explicit user click.

2. **GitHub Release body fetched in Rust with strict fallback to `latest.json`.**
   - When `check_update` finds a newer version, Rust (`src-tauri/src/commands/update.rs`) issues a bounded-timeout `GET https://api.github.com/repos/{owner}/{repo}/releases/tags/v{version}` using the existing `reqwest` dependency, deriving `{owner}/{repo}` from the configured updater endpoint URL.
   - The fetch accepts an optional `github_token: Option<&str>` (currently `None`) so a future **Connections → GitHub** integration can supply authenticated requests without reshaping the updater seam.
   - If the GitHub API returns a non-empty markdown `body`, it becomes `CheckOutcome::Available.notes` (rendered in the UI through the shared `AgentMarkdown` renderer per ADR 0101) alongside `releaseUrl`. On any error, timeout, or rate-limit (60 unauthenticated requests/hour per IP — well above a 12h cadence), `check_update` **silently falls back** to `latest.json`'s `notes` field and derived release URL. A release-notes fetch failure can never fail an update check.

3. **Unobtrusive availability indicator.**
   - When the shared updater store holds `available` or `downloaded`, a small indicator dot rendering `bg-caution` (amber) renders on the **Settings door** icon in the **Session list** command band and on the **Updates** entry in Settings' **Menu panel**.

## Considered Options

- **Keep manual-only checks forever (rejected).** Leaves users on stale releases indefinitely because Settings → Updates is rarely visited.
- **Upload a separate `releasenotes.md` release asset during CI (rejected).** Adds release-pipeline surface, leaves already-published releases without notes, and goes stale whenever release notes are curated or edited on GitHub after publish.
- **Fetch the GitHub Releases API from the React webview (rejected).** Splits updater networking across Rust and JS, weakens ADR 0053's single-owner Rust seam, and makes wiring a future Rust-held GitHub token harder.

## Consequences

- **One lightweight HTTPS check per 12 hours by default**, plus one GitHub API `GET` only when a newer version is actually found. Users can disable periodic checks with one toggle.
- **ADR 0053's capability boundary stays intact:** zero additions to `capabilities/default.json`, zero new Rust crates, and `install_update` remains exclusively user-triggered.
- **Curated GitHub release notes appear live in-app** without re-releasing or re-signing `latest.json`.
- **Unauthenticated rate-limit ceiling (60 req/hr/IP)** is bounded by fetching only when a new version is discovered on a 12h cadence, and degrades cleanly to `latest.json`'s one-line summary if ever hit on a shared NAT IP.

## The dot's ink is `caution`, not red, and why

The dot's ink follows `docs/css-theme-tokens.md` § "A mark's ink is a claim":
a status mark takes its ink from the **state's** meaning, and a token's conventional meaning is a
claim the state has to actually make. An available update is an **offer** (`getUpdatePending`,
`src/lib/updateStore.ts`), so a red dot on the Settings door would state a fault Settings is not in, and
would suppress the one surface holding the Install button. Both dots therefore render `bg-caution`
(amber). An earlier draft of §3 said *red*; that wording was superseded on 2026-12-01 and the amber
above is the current statement.
The decision — 12-hour default-on checks, Rust-side Release notes, an unobtrusive indicator,
manual-only install — is untouched by the ink.

Condensed to one current statement under ADR 0140 (2026-12-11); its amendment stack is absorbed here.
