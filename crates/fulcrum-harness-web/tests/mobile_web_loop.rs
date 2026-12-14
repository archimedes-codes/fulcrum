//! Integration test proving the mobile crate pair
//! (`fulcrum-harness-core` + `fulcrum-harness-web`) runs an in-process
//! `AgentLoop` with web tools wired in via `AgentLoopBuilder::tools(web_tools(...))`
//! and ZERO coding/filesystem/MCP/QuickJS/worker dependencies.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, RwLock};

use futures_util::StreamExt;
use serde_json::json;

use fulcrum_harness_core::harness::catalog::{CompactionConfig, Model, ModelCatalog};
use fulcrum_harness_core::harness::provider::{
    FinishReason, ModelRequest, Provider, ProviderError, ProviderEvent, ToolCall, Usage,
};
use fulcrum_harness_core::harness::store::NoopStore;
use fulcrum_harness_core::{AgentLoop, NoopEventSink, RpcEvent};
use fulcrum_harness_web::config::WebConfig;
use fulcrum_harness_web::tools::web_tools;

struct MockWebLoopProvider {
    calls: Arc<AtomicUsize>,
    scripts: Vec<Vec<ProviderEvent>>,
}

#[async_trait::async_trait]
impl Provider for MockWebLoopProvider {
    async fn complete(
        &self,
        _req: &ModelRequest,
    ) -> Result<futures_util::stream::BoxStream<'static, ProviderEvent>, ProviderError> {
        let i = self.calls.fetch_add(1, Ordering::SeqCst);
        let events = self
            .scripts
            .get(i)
            .or_else(|| self.scripts.last())
            .cloned()
            .unwrap_or_default();
        Ok(futures_util::stream::iter(events).boxed())
    }
}

fn mobile_model() -> Model {
    Model {
        id: "claude-sonnet".into(),
        provider: "anthropic".into(),
        base_url: "https://api.example.invalid".into(),
        api_key: "sk-mobile".into(),
        context_window: 200_000,
        cost_per_mtok_in: 0.0,
        cost_per_mtok_out: 0.0,
        supports_tools: true,
        supports_thinking: false,
        thinking_levels: vec![],
        api: Some("anthropic-messages".into()),
    }
}

#[tokio::test]
async fn mobile_core_and_web_loop_registers_and_dispatches_web_tools() {
    // Seed a cached search response so `get_search_content` succeeds offline
    // inside the in-process mobile loop without hitting external networks.
    let cached_id = fulcrum_harness_web::cache::global_cache().store(
        fulcrum_harness_web::cache::StoredKind::Search,
        "Result 1: Fulcrum mobile runs core + web in-process.".into(),
        json!({ "query": "rust mobile" }),
    );

    let calls = Arc::new(AtomicUsize::new(0));
    let provider = MockWebLoopProvider {
        calls: calls.clone(),
        scripts: vec![
            vec![
                ProviderEvent::ToolCall(ToolCall {
                    id: "web_tc_1".into(),
                    name: "get_search_content".into(),
                    arguments: json!({
                        "response_id": cached_id,
                        "find_text": "in-process"
                    }),
                    defect: None,
                }),
                ProviderEvent::Usage(
                    Usage {
                        input_tokens: 15,
                        output_tokens: 10,
                    },
                    None,
                ),
                ProviderEvent::Done(FinishReason::ToolCalls),
            ],
            vec![
                ProviderEvent::TextDelta("Verified: Fulcrum runs core + web in-process.".into()),
                ProviderEvent::Usage(
                    Usage {
                        input_tokens: 25,
                        output_tokens: 12,
                    },
                    None,
                ),
                ProviderEvent::Done(FinishReason::Stop),
            ],
        ],
    };

    let catalog = ModelCatalog {
        models: vec![mobile_model()],
        default_model: Some("anthropic/claude-sonnet".into()),
        compaction: CompactionConfig::default(),
    };

    let (loop_, mut handles) =
        AgentLoop::builder("mobile-web-1", mobile_model(), Box::new(provider), catalog)
            .store(Arc::new(NoopStore))
            .sink(Arc::new(NoopEventSink))
            .tools(web_tools(Arc::new(RwLock::new(WebConfig::default())), None))
            .build();

    let task = tokio::spawn(loop_.run());

    handles
        .send_prompt("Check cached search results", vec![])
        .await
        .unwrap();
    handles.settle_rx.changed().await.unwrap();
    assert_eq!(*handles.settle_rx.borrow(), 1);

    handles.close();
    task.await.unwrap();

    let mut saw_tool_end = false;
    let mut saw_final_text = false;
    while let Ok(ev) = handles.events_rx.try_recv() {
        match ev {
            RpcEvent::tool_execution_end {
                tool_name,
                is_error,
                ..
            } if tool_name == "get_search_content" => {
                assert!(!is_error, "get_search_content should succeed");
                saw_tool_end = true;
            }
            RpcEvent::message_end { message, .. }
                if message.to_string().contains("core + web in-process") =>
            {
                saw_final_text = true;
            }
            _ => {}
        }
    }

    assert_eq!(calls.load(Ordering::SeqCst), 2);
    assert!(saw_tool_end, "expected get_search_content tool execution");
    assert!(saw_final_text, "expected final assistant response");
}
