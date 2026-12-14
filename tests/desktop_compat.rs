//! Compile-time + smoke compatibility pin for the umbrella `fulcrum-harness`
//! crate: proves every historical Archimedes Desktop API path continues to
//! resolve cleanly through `fulcrum_harness::*` after the 7-crate split.

use std::path::Path;
use std::sync::Arc;

#[test]
fn desktop_umbrella_reexports_full_historical_surface() {
    // Root re-exports & seams
    let _ = fulcrum_harness::run_worker;
    let _: fn(fulcrum_harness::StoreError) -> String = |e| e.to_string();
    let _: Option<Arc<dyn fulcrum_harness::Dispatcher>> = None;
    let _: Option<Arc<dyn fulcrum_harness::FulcrumPersistence>> = None;

    // Core modules & types
    let _id = fulcrum_harness::ids::SessionId::mint();
    let _req = fulcrum_harness::ids::RequestId::new("r1");
    let _sink = fulcrum_harness::events::NoopEventSink;
    let _ = fulcrum_harness::catalog::ModelCatalog::default();
    let _ = fulcrum_harness::todo::manage_todo_list_spec();

    // Harness surface (both desktop `AgentLoop` and mobile/in-process `CoreAgentLoop`)
    let specs = fulcrum_harness::harness::tool_specs();
    assert!(!specs.is_empty(), "desktop tool_specs must be non-empty");
    let _: Option<fulcrum_harness::harness::AgentLoop> = None;
    let _: Option<fulcrum_harness::harness::CoreAgentLoop> = None;
    let _: Option<fulcrum_harness::harness::ControlCmd> = None;
    let _: Option<fulcrum_harness::harness::CoreControlCmd> = None;
    let _: Option<fulcrum_harness::harness::ArgumentDefect> = None;
    let _ = fulcrum_harness::harness::build_main_prompt;
    let _ = fulcrum_harness::harness::build_provider;

    // Coding tools, policy, boundary, childproc, interactive, skills/agents
    let builtins = fulcrum_harness::tools::exec::registry::builtins();
    assert!(!builtins.is_empty(), "desktop builtins must be non-empty");
    let _ = fulcrum_harness::tools::exec::registry::host_entries;
    let _ = fulcrum_harness::policy::default_rules();
    let _ = fulcrum_harness::childproc::command::<&str>;
    let _ = fulcrum_harness::interactive::dispatch_params;
    let _ = fulcrum_harness::skills::discover_skills;
    let _ = fulcrum_harness::agents::discover_agents;

    // Web, MCP, Codemode, Worker
    let _web_cfg = fulcrum_harness::web::config::WebConfig::default();
    let _web_specs = fulcrum_harness::web::tools::web_tool_specs();
    assert_eq!(_web_specs.len(), 3);
    let _opener: Arc<dyn fulcrum_harness::mcp::OpenRequester> =
        Arc::new(fulcrum_harness::mcp::NoOpenRequester);
    let _ = fulcrum_harness::mcp::load_servers;
    let _ = fulcrum_harness::codemode::exec_codemode;
    let _: Option<fulcrum_harness::worker::client::WorkerHandle> = None;
    let _: Option<fulcrum_harness::worker::manager::WorkerManager> = None;
    let _: Option<fulcrum_harness::worker::protocol::StartEnv> = None;

    // Provider auth desktop facade signatures (auto-installs ChildprocKeyHelperRunner)
    let _ = fulcrum_harness::provider_auth::resolve_bearer;
    let _ = fulcrum_harness::provider_auth::resolve_bearer_at;
    let _ = fulcrum_harness::provider_auth::run_budget_tick;
    let _ = fulcrum_harness::provider_auth::run_key_helper;
    let _ = fulcrum_harness::provider_auth::key_helper::run;
    let _ = fulcrum_harness::provider_auth::budget::run_budget_tick;
    let _ = fulcrum_harness::provider_auth::store::auth_file_path;
    let _ = Path::new(".");

    // Fixture bodies for Archimedes Desktop's unsuffixed `fake_worker` / `fake_mcp_stdio`
    let _ = fulcrum_harness::fixtures::worker::worker_main;
    let _ = fulcrum_harness::fixtures::mcp_stdio::mcp_stdio_main;
}
