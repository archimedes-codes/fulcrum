//! Integration test proving `fulcrum-harness-core` runs a full in-process
//! Chat + Mail `AgentLoop` with zero coding/filesystem/MCP/QuickJS/worker
//! crates in its dependency graph.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex as StdMutex};

use futures_util::StreamExt;
use serde_json::{json, Value};
use tokio::sync::Mutex as TokioMutex;

use fulcrum_harness_core::harness::catalog::{CompactionConfig, Model, ModelCatalog};
use fulcrum_harness_core::harness::provider::{
    ChatMessage, FinishReason, ModelRequest, Provider, ProviderError, ProviderEvent, ToolCall,
    ToolSpec, Usage,
};
use fulcrum_harness_core::harness::store::{DisplayRow, Store};
use fulcrum_harness_core::{
    AgentLoop, CoreControlCmd, CoreToolEntry, CoreToolExecutor, EventSink, PendingInteractive,
    RpcEvent, ScriptAccess, StoreError, ToolContext, ToolResult,
};

#[derive(Default)]
struct MobileMemoryStore {
    transcript: StdMutex<Vec<(u64, String, String)>>,
}

impl MobileMemoryStore {
    fn transcript(&self) -> Vec<(u64, String, String)> {
        let mut rows = self.transcript.lock().unwrap().clone();
        rows.sort_by_key(|(seq, _, _)| *seq);
        rows
    }
}

impl Store for MobileMemoryStore {
    fn insert_message(
        &self,
        _session_id: &str,
        seq: u64,
        role: &str,
        content_json: &str,
    ) -> Result<(), StoreError> {
        let mut rows = self.transcript.lock().unwrap();
        rows.retain(|(s, _, _)| *s != seq);
        rows.push((seq, role.to_string(), content_json.to_string()));
        Ok(())
    }
    fn load_messages(&self, _session_id: &str) -> Result<Vec<ChatMessage>, StoreError> {
        self.transcript()
            .into_iter()
            .map(|(_, _, j)| serde_json::from_str(&j).map_err(StoreError::Json))
            .collect()
    }
    fn clear_messages(&self, _session_id: &str) -> Result<(), StoreError> {
        self.transcript.lock().unwrap().clear();
        Ok(())
    }
    fn replace_messages(
        &self,
        _session_id: &str,
        rows: &[(u64, String, String)],
    ) -> Result<(), StoreError> {
        let mut t = self.transcript.lock().unwrap();
        t.clear();
        t.extend(rows.iter().cloned());
        Ok(())
    }
    fn persist_display(&self, _session_id: &str, _rows: &[DisplayRow]) -> Result<(), StoreError> {
        Ok(())
    }
    fn record_context_usage(
        &self,
        _session_id: &str,
        _used: u64,
        _window: u64,
    ) -> Result<(), StoreError> {
        Ok(())
    }
}

struct RecordingSink {
    events: Arc<StdMutex<Vec<(String, Value)>>>,
}

impl EventSink for RecordingSink {
    fn emit(&self, event: &str, payload: Value) {
        self.events
            .lock()
            .unwrap()
            .push((event.to_string(), payload));
    }
}

struct MockChatProvider {
    calls: Arc<AtomicUsize>,
    scripts: Vec<Vec<ProviderEvent>>,
}

#[async_trait::async_trait]
impl Provider for MockChatProvider {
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

struct ListInboxTool;

impl CoreToolExecutor for ListInboxTool {
    fn execute(
        &self,
        _ctx: &ToolContext,
        params: Value,
    ) -> Pin<Box<dyn Future<Output = ToolResult> + Send>> {
        let limit = params.get("limit").and_then(Value::as_u64).unwrap_or(5);
        Box::pin(async move {
            ToolResult::ok_text(
                format!("Inbox (top {limit}): 1. Board meeting at 3pm; 2. Flight receipt"),
                Some(json!({ "count": 2 })),
            )
        })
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
async fn in_process_mobile_chat_mail_and_ask_flow() {
    let provider_calls = Arc::new(AtomicUsize::new(0));
    let provider = MockChatProvider {
        calls: Arc::clone(&provider_calls),
        scripts: vec![
            vec![
                ProviderEvent::ToolCall(ToolCall {
                    id: "call-1".into(),
                    name: "list_inbox".into(),
                    arguments: json!({ "limit": 2 }),
                    defect: None,
                }),
                ProviderEvent::Usage(
                    Usage {
                        input_tokens: 120,
                        output_tokens: 30,
                    },
                    Some(0.0015),
                ),
                ProviderEvent::Done(FinishReason::ToolCalls),
            ],
            vec![
                ProviderEvent::TextDelta("You have 2 recent emails.".into()),
                ProviderEvent::Usage(
                    Usage {
                        input_tokens: 180,
                        output_tokens: 12,
                    },
                    Some(0.0005),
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
    let store = Arc::new(MobileMemoryStore::default());
    let sink_events = Arc::new(StdMutex::new(Vec::new()));
    let sink = Arc::new(RecordingSink {
        events: Arc::clone(&sink_events),
    });
    let pending_ask: PendingInteractive = Arc::new(TokioMutex::new(HashMap::new()));

    let inbox_tool = CoreToolEntry::new(
        ToolSpec {
            name: "list_inbox".into(),
            description: "List recent emails in the user's inbox.".into(),
            parameters: json!({
                "type": "object",
                "properties": { "limit": { "type": "number" } }
            }),
        },
        Arc::new(ListInboxTool),
        ScriptAccess::Allowed,
    );

    let (loop_, mut handles) = AgentLoop::builder(
        "mobile-session-1",
        mobile_model(),
        Box::new(provider),
        catalog,
    )
    .store(Arc::clone(&store) as _)
    .sink(sink)
    .system_prompt("You are Archimedes Mobile Mail Assistant.")
    .tool(inbox_tool)
    .with_ask(pending_ask)
    .build();

    let task = tokio::spawn(loop_.run());

    // Live control command before prompt
    handles
        .control_tx
        .send(CoreControlCmd::UpdateConfig {
            enabled_tools: None,
            system_prompt: Some("You are Archimedes Mobile Mail & Chat Assistant.".into()),
        })
        .await
        .unwrap();

    handles
        .send_prompt("What is in my inbox?", vec![])
        .await
        .unwrap();
    handles.settle_rx.changed().await.unwrap();
    assert_eq!(*handles.settle_rx.borrow(), 1);

    handles.close();
    task.await.unwrap();

    assert_eq!(provider_calls.load(Ordering::SeqCst), 2);
    let transcript = store.transcript();
    // System (0), User (1), Assistant tool_call (2), Tool result (3), Assistant final (4)
    assert_eq!(transcript.len(), 5, "unexpected transcript: {transcript:?}");
    assert!(transcript[0].2.contains("Mail & Chat Assistant"));

    let mut settled_count = 0usize;
    while let Ok(ev) = handles.events_rx.try_recv() {
        if matches!(ev, RpcEvent::agent_settled) {
            settled_count += 1;
        }
    }
    assert_eq!(settled_count, 1);

    let recorded = sink_events.lock().unwrap();
    assert!(
        recorded
            .iter()
            .any(|(ev, payload)| ev == "interactive-event" && payload["event"] == "cost_update"),
        "expected cost_update interactive-event"
    );
}
