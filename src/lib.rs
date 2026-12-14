//! `fulcrum-harness` — umbrella re-export crate for the full **Archimedes Desktop**
//! agent harness.
//!
//! Composes the six workspace crates at their exact historical module paths so
//! Archimedes Desktop compiles without source changes:
//! - [`fulcrum_harness_core`] — in-process `CoreAgentLoop`, providers, `provider_auth`,
//!   compaction, events, persistence, core tool traits *(desktop + mobile)*
//! - [`fulcrum_harness_web`] — `web_search`, `fetch_content`, `get_search_content`
//!   *(desktop + mobile)*
//! - [`fulcrum_harness_coding`] — fs/shell tools, sandbox, `boundary`, `policy`,
//!   `childproc`, `interactive`, `skills`/`agents`, `prompt`, `tool_specs` *(desktop)*
//! - [`fulcrum_harness_codemode`] — QuickJS sandbox and decoupled bridge *(desktop)*
//! - [`fulcrum_harness_mcp`] — MCP stdio/HTTP client and OAuth 2.1 *(desktop)*
//! - [`fulcrum_harness_worker`] — stdio JSONL Supervisor↔Worker runtime, `subagent`,
//!   and desktop `AgentLoop` *(desktop)*
//!
//! **Mobile apps (Android/iOS Chat & Mail)** should depend directly on
//! `fulcrum-harness-core` (and optionally `fulcrum-harness-web`), never on this
//! umbrella crate.

pub use fulcrum_harness_codemode as codemode;
pub use fulcrum_harness_coding::{
    agents, boundary, childproc, definition_permission, fs_backend, hostenv, interactive,
    key_helper_runner, launch_config, permission, policy, skills, tools, trust,
};
pub use fulcrum_harness_core::{
    catalog, clock, config_types, core_tool, core_types, debuglog, diagnostics, events, ids,
    model_key, normalize, oauth_callback, persist, provider_headers, provider_overflow,
    provider_types, store_rows, todo, types, wire,
};
pub use fulcrum_harness_mcp as mcp;
pub use fulcrum_harness_web as web;
pub use fulcrum_harness_worker::{
    harness, run_worker, seams, subagent, subagent_types, worker, worker_types,
};

pub mod provider_auth;

/// Combined process-fixture bodies for Archimedes Desktop's `fake_worker` and
/// `fake_mcp_stdio` test binaries.
#[doc(hidden)]
pub mod fixtures {
    #[doc(hidden)]
    pub use fulcrum_harness_mcp::fixtures::mcp_stdio;
    #[doc(hidden)]
    pub use fulcrum_harness_worker::fixtures::worker;
}

pub use seams::{Dispatcher, FulcrumPersistence, StoreError};

#[cfg(test)]
mod boundary_pins;
