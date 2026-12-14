//! Compile-time + smoke compatibility pin for the umbrella `archimedes-codes-harness`
//! crate: proves every historical Fulcrum API path continues to
//! resolve cleanly through `archimedes_codes_harness::*` after the 7-crate split.

use std::path::Path;
use std::sync::Arc;

#[test]
fn desktop_umbrella_reexports_full_historical_surface() {
    // Root re-exports & seams
    let _ = archimedes_codes_harness::run_worker;
    let _: fn(archimedes_codes_harness::StoreError) -> String = |e| e.to_string();
    let _: Option<Arc<dyn archimedes_codes_harness::Dispatcher>> = None;
    let _: Option<Arc<dyn archimedes_codes_harness::FulcrumPersistence>> = None;

    // Core modules & types
    let _id = archimedes_codes_harness::ids::SessionId::mint();
    let _req = archimedes_codes_harness::ids::RequestId::new("r1");
    let _sink = archimedes_codes_harness::events::NoopEventSink;
    let _ = archimedes_codes_harness::catalog::ModelCatalog::default();
    let _ = archimedes_codes_harness::todo::manage_todo_list_spec();

    // Harness surface (both desktop `AgentLoop` and mobile/in-process `CoreAgentLoop`)
    let specs = archimedes_codes_harness::harness::tool_specs();
    assert!(!specs.is_empty(), "desktop tool_specs must be non-empty");
    let _: Option<archimedes_codes_harness::harness::AgentLoop> = None;
    let _: Option<archimedes_codes_harness::harness::CoreAgentLoop> = None;
    let _: Option<archimedes_codes_harness::harness::ControlCmd> = None;
    let _: Option<archimedes_codes_harness::harness::CoreControlCmd> = None;
    let _: Option<archimedes_codes_harness::harness::ArgumentDefect> = None;
    let _ = archimedes_codes_harness::harness::build_main_prompt;
    let _ = archimedes_codes_harness::harness::build_provider;

    // Coding tools, policy, boundary, childproc, interactive, skills/agents
    let builtins = archimedes_codes_harness::tools::exec::registry::builtins();
    assert!(!builtins.is_empty(), "desktop builtins must be non-empty");
    let _ = archimedes_codes_harness::tools::exec::registry::host_entries;
    let _ = archimedes_codes_harness::policy::default_rules();
    let _ = archimedes_codes_harness::childproc::command::<&str>;
    let _ = archimedes_codes_harness::interactive::dispatch_params;
    let _ = archimedes_codes_harness::skills::discover_skills;
    let _ = archimedes_codes_harness::agents::discover_agents;

    // Web, MCP, Codemode, Worker
    let _web_cfg = archimedes_codes_harness::web::config::WebConfig::default();
    let _web_specs = archimedes_codes_harness::web::tools::web_tool_specs();
    assert_eq!(_web_specs.len(), 3);
    let _opener: Arc<dyn archimedes_codes_harness::mcp::OpenRequester> =
        Arc::new(archimedes_codes_harness::mcp::NoOpenRequester);
    let _ = archimedes_codes_harness::mcp::load_servers;
    let _ = archimedes_codes_harness::codemode::exec_codemode;
    let _: Option<archimedes_codes_harness::worker::client::WorkerHandle> = None;
    let _: Option<archimedes_codes_harness::worker::manager::WorkerManager> = None;
    let _: Option<archimedes_codes_harness::worker::protocol::StartEnv> = None;

    // Provider auth desktop facade signatures (auto-installs ChildprocKeyHelperRunner)
    let _ = archimedes_codes_harness::provider_auth::resolve_bearer;
    let _ = archimedes_codes_harness::provider_auth::resolve_bearer_at;
    let _ = archimedes_codes_harness::provider_auth::run_budget_tick;
    let _ = archimedes_codes_harness::provider_auth::run_key_helper;
    let _ = archimedes_codes_harness::provider_auth::key_helper::run;
    let _ = archimedes_codes_harness::provider_auth::budget::run_budget_tick;
    let _ = archimedes_codes_harness::provider_auth::store::auth_file_path;
    let _ = Path::new(".");

    // Fixture bodies for Fulcrum's unsuffixed `fake_worker` / `fake_mcp_stdio`
    let _ = archimedes_codes_harness::fixtures::worker::worker_main;
    let _ = archimedes_codes_harness::fixtures::mcp_stdio::mcp_stdio_main;
}
