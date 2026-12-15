//! The native agent harness (native-agent-harness Phase 2): the in-process
//! Rust replacement for the pi agent process — a `Provider` (the model
//! client, Task 4) + the `AgentLoop` (Task 6: the model → tool →
//! retry/compaction loop, the native `ToolRegistry`, the SQLite
//! `SessionStore`, the `Compactor`, the `RetryPolicy`) + the model
//! catalog (Task 5). Grows across Tasks 5–7; the pieces land one per
//! task.
//!
//! # T5/S5b — this directory is now an ALIAS with two staying files
//!
//! The whole `harness` module moved to `archimedes-codes-harness-worker`'s
//! `harness` (`archimedes_codes_harness_worker::harness`; `core` declares the
//! pieces and `worker` re-exports them, so `_worker` is the spelling that carries
//! every name this directory names). Two files stayed HERE, and both for the same
//! reason — they hold a `storage::Db`, and the crate has no `rusqlite` in its
//! graph (Step B-bis: `DbError` wraps `rusqlite::Error`, so nothing that touches
//! a `Db` can cross the boundary):
//!
//!   * [`store`] — `SessionStore`, the desktop's implementation of the crate's
//!     `Store` trait (the trait + `NoopStore` + `role_str` moved, with their
//!     error type re-typed to the crate's `StoreError`);
//!   * [`trust`] — `SqliteTrustSource`, the desktop's implementation of the
//!     crate's `TrustSource` trait (S5a's split).
//!
//! Both re-export the crate halves they belong to, so every pre-S5b spelling
//! (`crate::agent::harness::store::SessionStore`,
//! `crate::agent::harness::trust::SqliteTrustSource`, and the trait names)
//! resolves UNCHANGED. That is the same shape `agent/web.rs` landed for
//! `web/render.rs` in S2: one `mod` path, two packages underneath, and the
//! crate's own view of `harness` complete and desktop-free — nothing in the
//! crate can name `harness::store::SessionStore`, because
//! `fulcrum/src/harness/mod.rs` declares neither file.
//!
//! The module-level `pub use` line below is the load-bearing half (the S1
//! measurement: 193 module-qualified consumer paths, 36 errors from deleting one
//! such line). `commands/agents.rs` names `harness::launch::{override_layer,
//! resolve_agent_launch, OverrideSource, OverrideLayer}`,
//! `worker/manager/subagent_flow.rs` named `harness::r#loop::tool_specs` until
//! T8/S8.3 moved it into the crate (where it spells `crate::harness::…`), and
//! `commands/settings.rs` names `harness::{tool_specs, Model}` — all
//! module-qualified.

pub mod store;
pub mod trust;

// The modules that moved. MODULE-level aliases, not just named symbols:
// `crate::agent::harness::launch::…` and `crate::agent::harness::r#loop::…` are
// named by files outside `agent/`, and a named-only block leaves every one of
// them dangling.
// ⚠ Every `harness::…` path below reads `archimedes_codes_harness_worker::harness::…`,
// INCLUDING the ones `core` declares (`store`, `catalog`, `provider`, `model_key`,
// `wire`). That is deliberate and not a slip: `harness` is re-exported by worker
// (`worker/src/harness/mod.rs:5-9`) and `coding`'s `harness` module is four lines
// with no `store` at all, so `_core` breaks `dispatch`/`launch`/`r#loop`/`SudoDeps`
// and `_coding` breaks `store`/`catalog`/`provider`. Naming one owner for the whole
// block keeps each import list intact; writing `_core::harness::store` in one place
// and `_worker::harness::store` in another gives two spellings of one trait.

pub use archimedes_codes_harness_worker::harness::{
    ask, catalog, compact, dispatch, launch, prompt, provider, r#loop, retry, tool_specs,
};

// The two S4-era aliases, now pointing at the worker's own `harness` (they were
// `pub use archimedes_codes_harness_core::{model_key, wire}` — the same aliases, one
// level up, which is where worker re-exports them from).
// `crate::agent::harness::model_key::ModelKey` (`session/naming.rs:30`) and
// `crate::agent::harness::WireApi` (the STAYING `config.rs`) both resolve here.
pub use archimedes_codes_harness_worker::harness::{model_key, wire};

pub use archimedes_codes_harness_worker::harness::{
    build_child_system_message, build_main_prompt, build_provider, discover_models, merge_catalog,
    AgentLoop, ArgumentDefect, CompactionConfig, InProcessDispatcher, Model, ModelCatalog,
    ModelKey, ModelOptions, ModelRequest, OpenAiCompatibleProvider, Prompt, PromptContext,
    PromptTurn, Provider, ProviderDiscovery, ProviderError, ProviderEvent, RetryPolicy,
    SubagentDispatcher, SudoDeps, ToolCall, ToolCallDelta, ToolSpec, Usage, DEFAULT_CONTEXT_WINDOW,
};
// `ArgumentDefect` (issue #193) joins this block because `ToolCall::defect` is
// typed by it: a consumer that reads that field cannot name its type without
// reaching one level deeper than the type it is a field OF. The engine mirrors
// the list (`archimedes_codes_harness_worker::harness::ArgumentDefect`) and its own
// `harness/mod.rs` test says so by name — "the desktop mirrors this list … and
// needs the same name added there. That repo is not edited from here."
// `tool_specs` is NOT named in this block on purpose: the MODULE alias above already
// brings BOTH namespaces (the module `harness::tool_specs` and the function
// `tool_specs()` the engine's own block re-exports), and naming it a second time
// under the same spelling is E0252. `commands/settings.rs`'s `use …::harness::{tool_specs, Model}` then
// `tool_specs()` resolves through the alias, exactly as it did pre-move.
pub use archimedes_codes_harness_worker::harness::{
    ChatMessage, ChatRole, FinishReason, MessageContent, WireApi,
};
// The store SPLIT: the trait + the two engine-side implementations come from the
// engine, `SessionStore` is the desktop half declared above. `_worker`, not `_core`,
// even though `core/src/harness/mod.rs:9` is the crate that DECLARES `store` — see
// the owner note at the top of this block.
pub use crate::agent::harness::store::SessionStore;
pub use archimedes_codes_harness_coding::trust::{StaticTrustSource, TrustSource};
pub use archimedes_codes_harness_worker::harness::store::{DisplayRow, NoopStore, Store};
pub use trust::SqliteTrustSource;
