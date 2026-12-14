//! Core harness modules (platform-neutral, shared by desktop and mobile).

pub mod agent_loop;
pub mod ask;
pub mod catalog;
pub mod compact;
pub mod provider;
pub mod retry;
pub mod store;
pub mod turn_primitives;

pub use crate::{model_key, wire};

pub use agent_loop::{AgentLoopBuilder, AgentLoopHandles, CoreAgentLoop, CoreControlCmd};
pub use catalog::{
    discover_models, merge_catalog, CompactionConfig, DiscoveredMeta, Model, ModelCatalog,
    ProviderDiscovery, DEFAULT_CONTEXT_WINDOW,
};
pub use compact::{split_for_compaction, Compactor};
pub use model_key::{ModelKey, ModelRef};
pub use provider::{
    build_provider, AnthropicProvider, ArgumentDefect, ChatMessage, ChatRole, FinishReason,
    MessageContent, ModelOptions, ModelRequest, OpenAiCompatibleProvider, OpenAiResponsesProvider,
    Provider, ProviderError, ProviderEvent, ToolCall, ToolCallDelta, ToolSpec, Usage,
};
pub use retry::RetryPolicy;
pub use store::{DisplayRow, NoopStore, Store};
pub use turn_primitives::{Prompt, PromptTurn};
pub use wire::WireApi;
