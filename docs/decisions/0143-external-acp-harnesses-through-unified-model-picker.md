---
status: accepted
date: 2026-12-13
superseded-by:
---

# External ACP harnesses are supervised alongside Fulcrum and driven by the unified model picker

ADR 0022 retired the first-generation `pi --mode rpc` integration so the desktop could standardize on the in-process `fulcrum-harness` engine (later isolated into Worker processes by ADR 0025). Users now want to drive external coding-agent harnesses — starting with Google Antigravity (`agy acp`) and extending to any Agent Client Protocol (ACP) CLI — without duplicating model catalogs, adding a separate harness-selection flow, or coupling `fulcrum-harness` to external runtimes.

**Decision:** Add a desktop-side ACP Supervisor subsystem (`src-tauri/src/agent/acp/` + `src-tauri/src/agent/session/external.rs`) alongside `WorkerManager`, driven entirely through Fulcrum' existing unified model picker (`<harnessId>/<modelId>`):

1. **Zero changes to `fulcrum-harness` or the UI transcript contract.** `AcpSessionManager` speaks ACP JSON-RPC 2.0 (`protocolVersion: 1`) over stdio and translates `session/update` notifications directly into Fulcrum' frozen `session-update` (`AcpSessionUpdate`) frames, SQLite `messages` display-transcript rows, and `permission-request` events.
2. **Model-driven routing.** Enabled entries in `Settings.external_harnesses` (`externalHarnesses` in `settings.json`) probe their ACP binary (`initialize` + `session/new`) and contribute `Model` entries into `EffectiveCatalog` tagged as ACP-routed by a `base_url` prefix `acp://` — **not** by `api`. The synthesized row carries `api: Some("openai-completions")`, because the pinned `fulcrum-harness`'s `Model::is_selectable()` requires a parseable `WireApi` and `"acp"` does not parse: an ACP model stamped `api: Some("acp")` is unselectable, and the picker renders it as a disabled row noted "unsupported wire". (`discovery.rs`'s `ACP_BASE_URL_PREFIX` / `is_acp_model` hold the routing fact that `Model` has no field for; `base_url` is dead payload on an ACP row — the spawn spec comes from `ExternalHarnessConfig`.) Selecting a model in the picker selects both the harness and the model.
3. **Same-harness live switches + cross-harness mid-session handoff.**
   - Switching models within the same ACP harness forwards `session/set_config_option` live.
   - Switching across harnesses mid-session (Fulcrum ↔ ACP, or ACP A ↔ ACP B) cleanly closes the previous backend while preserving the Fulcrum session row and SQLite `messages`, updates `sessions.harness_id`, and injects a bounded context-handoff preamble (`agent/acp/handoff.rs`) on the next user prompt while keeping the persisted user bubble clean.
4. **Additive, backwards-compatible schema.** `sessions` gains two nullable columns (`harness_id TEXT`, `external_session_id TEXT`); existing sessions stay `NULL` (native Fulcrum).

## Consequences

- **ADR 0022 is amended, not reverted:** `fulcrum-harness` remains the default native harness and the `pi-archimedes` bridge/seeding stays dead; external harnesses enter only via the standard ACP stdio protocol and explicit user configuration in Settings.
- **No startup subprocess overhead:** when `externalHarnesses` is empty (the default), zero ACP processes are spawned during boot or `list_models`.
- **Adding a harness is configuration, not code.** An `external_harnesses` row needs no Rust change for discovery, the picker, session start, prompts, tool calls, permissions, resume, or cross-harness switching — no `match` on a harness id exists in the session path. (Three `match config_id` sites sit there — `src-tauri/src/agent/session/external/config.rs:51`, `src-tauri/src/agent/acp/manager.rs:324` and the native `src-tauri/src/agent/session/mod.rs:2499` — and each dispatches on the config-**option** id (`"model"`, `"thought_level"`), never on a harness id; the first is the one a reader is likeliest to hit first.) The one exception is the usage-left indicator, which runs `<command> usage --json` and parses an `agy`-shaped JSON envelope, so it is inert for every other harness (`usage.rs`; the error is swallowed).
- **Which CLI can use this seam depends on the vendor, not on this code.** A first-party ACP mode (`agy acp`, `opencode acp`) and an org-hosted adapter (`@agentclientprotocol/claude-agent-acp`, `@agentclientprotocol/codex-acp`) are different claims about who owns the contract. A harness whose only ACP path is a sole-author adapter is a materially weaker dependency, and one whose adapter *severs* a capability the harness has natively (Pi's MCP client) is a capability regression rather than an integration. `docs/research/2026-12-14-harness-acp-seam-and-pi.md` records the ruling and `docs/features/external-harness-seam-and-per-space-harness.md` records it durably: Pi is ruled **out** of this seam, and per-Space harness selection is ruled **out** as a feature.
- **Cross-harness context is display-transcript fidelity:** ACP has no standard API to import/export raw provider tool state across harnesses, so mid-session cross-harness switches rely on the Supervisor's persisted `messages` transcript (`DEFAULT_HANDOFF_MAX_CHARS = 24_000`).
