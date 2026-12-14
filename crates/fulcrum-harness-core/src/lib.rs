//! `fulcrum-harness-core` — the platform-neutral Fulcrum agent engine shared
//! by **Archimedes Desktop** and **Archimedes Mobile** (Android/iOS Chat & Mail).
//!
//! Contains:
//! - In-process [`CoreAgentLoop`] + [`AgentLoopBuilder`] (zero `--worker`
//!   subprocesses, zero coding/shell/MCP/QuickJS dependencies)
//! - Provider wire clients (`harness::provider`: Anthropic, OpenAI Completions,
//!   OpenAI Responses), retry policy, context compactor, model catalog
//! - Provider auth (`provider_auth`: store, OAuth/OIDC, Google ADC, budget
//!   poller, `KeyHelperRunner` seam) and OAuth loopback callback
//! - Event vocabulary (`events`), display normalization (`normalize`),
//!   persistence (`persist`, `seams::{FulcrumPersistence, StoreError}`)
//! - Core tool traits/registry/gate (`core_tool`), opt-in interactive tools
//!   (`harness::ask`, `todo`)

pub mod catalog;
pub mod clock;
pub mod config_types;
pub mod core_tool;
pub mod core_types;
pub mod debuglog;
pub mod diagnostics;
pub mod events;
pub mod harness;
pub mod ids;
pub mod model_key;
pub mod normalize;
pub mod oauth_callback;
pub mod persist;
pub mod provider_auth;
pub mod provider_headers;
pub mod provider_overflow;
pub mod provider_types;
pub mod seams;
pub mod store_rows;
pub mod todo;
pub mod types;
pub mod wire;

#[cfg(any(test, feature = "test-support"))]
pub mod lint_scan;
#[cfg(any(test, feature = "test-support"))]
pub mod test_support;

#[cfg(test)]
mod source_lints;

pub use core_tool::{
    AllowAllGate, CoreToolEntry, CoreToolExecutor, CoreToolRegistry, DetachedHostTool, GateVerdict,
    ScriptAccess, ToolContext, ToolGate,
};
pub use core_types::{ContentBlock, ImageRef, PendingInteractive, ToolEventSink, ToolResult};
pub use events::{CompactionReason, EventSink, NoopEventSink, RpcEvent};
pub use harness::agent_loop::{
    AgentLoopBuilder, AgentLoopHandles, CoreAgentLoop, CoreAgentLoop as AgentLoop, CoreControlCmd,
};
pub use harness::turn_primitives::{Prompt, PromptTurn};
pub use ids::{RequestId, SessionId};
pub use seams::{FulcrumPersistence, StoreError};
