//! Desktop `AgentLoop` adapter onto [`fulcrum_harness_codemode::bridge::exec_codemode`].
//!
//! All QuickJS engine and nested-call orchestration lives in
//! `fulcrum_harness_codemode::bridge` (moving into `fulcrum-harness-codemode`); this
//! thin module wires `&AgentLoop`'s registry, file-policy gate, `ToolCtx`, and
//! `McpManager` into [`CodemodeHost`].

use std::sync::Arc;
use std::time::Duration;

use futures_util::future::BoxFuture;
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use super::super::dispatch::is_tool_enabled;
use super::AgentLoop;
use crate::harness::provider::{ToolCall, ToolSpec};
use fulcrum_harness_codemode::bridge::{
    exec_codemode as run_codemode_bridge, CodemodeGateOutcome, CodemodeHost, CodemodeMcpTool,
};
use fulcrum_harness_coding::policy::Decision;
use fulcrum_harness_coding::tools::exec::{lookup, script_access};
use fulcrum_harness_coding::tools::ToolCtx;
use fulcrum_harness_core::core_tool::cancelled_tool_result;
use fulcrum_harness_core::core_types::ToolResult;
use fulcrum_harness_mcp::mcp_tool;

struct LoopCodemodeHost<'a> {
    loop_: &'a AgentLoop,
    ctx: ToolCtx,
}

impl CodemodeHost for LoopCodemodeHost<'_> {
    fn advertised_specs(&self) -> Vec<ToolSpec> {
        self.loop_.advertised_specs()
    }

    fn is_tool_enabled(&self, name: &str) -> bool {
        is_tool_enabled(self.loop_.enabled_tools(), name)
    }

    fn is_script_callable(&self, name: &str) -> bool {
        script_access(&self.loop_.tool_registry, name).is_callable()
    }

    fn gate_nested<'a>(
        &'a self,
        call: &'a ToolCall,
        turn: &'a CancellationToken,
    ) -> BoxFuture<'a, CodemodeGateOutcome> {
        Box::pin(async move {
            match self.loop_.policy_verdict(call) {
                Some(Decision::Ask) => {
                    let guard = self.loop_.guard_target(call);
                    if self.loop_.gate_tool(call, turn, guard.as_deref()).await {
                        CodemodeGateOutcome::Allow
                    } else {
                        CodemodeGateOutcome::Deny(ToolResult::fail(
                            "permission denied".to_string(),
                            None,
                        ))
                    }
                }
                Some(Decision::Deny) => {
                    CodemodeGateOutcome::Deny(self.loop_.deny_tool_result(call))
                }
                _ => CodemodeGateOutcome::Allow,
            }
        })
    }

    fn dispatch_nested<'a>(
        &'a self,
        call: &'a ToolCall,
        turn: &'a CancellationToken,
    ) -> BoxFuture<'a, ToolResult> {
        Box::pin(async move {
            if call.name == "mcp" {
                tokio::select! {
                    result = mcp_tool(&self.loop_.mcp, &call.arguments, turn) => result,
                    _ = turn.cancelled() => cancelled_tool_result(),
                }
            } else {
                match lookup(&self.loop_.tool_registry, &call.name) {
                    Some(entry) => {
                        let executor = Arc::clone(&entry.executor);
                        executor.execute(&self.ctx, call.arguments.clone()).await
                    }
                    None => ToolResult::fail(format!("unknown tool: {}", call.name), None),
                }
            }
        })
    }

    fn emit_live_update(&self, tool_call_id: &str, tool_name: &str, args: Value, partial: Value) {
        self.ctx
            .emit_tool_execution_update(tool_call_id, tool_name, args, partial);
    }

    fn mcp_server_names(&self) -> Vec<String> {
        self.loop_.mcp.server_names()
    }

    fn mcp_list_tools<'a>(
        &'a self,
        server: &'a str,
        turn: &'a CancellationToken,
        timeout: Duration,
    ) -> BoxFuture<'a, Result<Vec<CodemodeMcpTool>, String>> {
        Box::pin(async move {
            self.loop_
                .mcp
                .list_tools(server, turn, timeout)
                .await
                .map(|tools| {
                    tools
                        .into_iter()
                        .map(|tool| CodemodeMcpTool {
                            name: tool.name,
                            description: tool.description,
                            input_schema: tool.input_schema,
                        })
                        .collect()
                })
        })
    }
}

pub(super) async fn exec_codemode(
    loop_: &AgentLoop,
    parent_call_id: &str,
    args: &Value,
    turn: &CancellationToken,
) -> ToolResult {
    let ctx = loop_
        .permissions
        .to_tool_ctx(loop_.space_cwd.clone(), turn.clone());
    let host = LoopCodemodeHost { loop_, ctx };
    run_codemode_bridge(&host, parent_call_id, args, turn).await
}

#[cfg(test)]
mod tests {
    use fulcrum_harness_codemode::bridge::callable_specs_with;
    use fulcrum_harness_coding::tools::exec::script_access;

    #[test]
    fn the_excluded_tools_are_neither_callable_nor_discoverable() {
        let registry = fulcrum_harness_coding::tools::exec::builtins();
        let callable = callable_specs_with(&crate::harness::r#loop::tool_specs(), |name| {
            script_access(&registry, name).is_callable()
        });
        let names: Vec<&str> = callable
            .iter()
            .map(|spec| spec["name"].as_str().unwrap_or_default())
            .collect();
        for (name, _) in fulcrum_harness_coding::tools::exec::LOOP_INTERNAL_SCRIPT {
            assert!(
                !names.contains(name),
                "`{name}` is excluded from scripts but reached the callable set: {names:?}"
            );
        }
        let advertised: Vec<String> = crate::harness::r#loop::tool_specs()
            .into_iter()
            .map(|spec| spec.name)
            .collect();
        for name in [
            "ask",
            "sudo_exec",
            "manage_todo_list",
            "subagent",
            "list_agents",
        ] {
            assert!(
                advertised.iter().any(|n| n == name),
                "`{name}` should still be advertised to the MODEL: {advertised:?}"
            );
        }
        for name in ["bash", "read", "write", "edit", "grep", "mcp"] {
            assert!(
                names.contains(&name),
                "`{name}` is advertised and must be callable: {names:?}"
            );
        }
    }

    #[test]
    fn the_callable_specs_carry_the_advertised_description_verbatim() {
        let spec = crate::harness::r#loop::tool_specs()
            .into_iter()
            .find(|s| s.name == "bash")
            .expect("`bash` is advertised");
        let registry = fulcrum_harness_coding::tools::exec::builtins();
        let callable = callable_specs_with(std::slice::from_ref(&spec), |name| {
            script_access(&registry, name).is_callable()
        });
        assert_eq!(callable.len(), 1);
        assert_eq!(
            callable[0]["description"].as_str().expect("a description"),
            spec.description,
            "byte-identical, not paraphrased"
        );
        assert_eq!(
            callable[0]["parameters"], spec.parameters,
            "the schema the script discovers IS the advertised schema"
        );
    }
}
