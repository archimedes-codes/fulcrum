use super::*;
use crate::harness::catalog::{CompactionConfig, Model};

/// The three inputs `resolve_launch` needs (the former `AgentLoop`
/// fields the method read — the catalog, the PACKAGED override layer, and the
/// space cwd), built the same way the old `build_loop` /
/// `build_loop_with_db` helpers built them (a fresh temp-dir space
/// cwd, a `ModelCatalog` over the given `models`).
struct Ctx {
    catalog: ModelCatalog,
    /// (Fulcrum T3) The PACKAGED ADR 0066 layer — what `resolve_launch`
    /// consumes now that it reads no file.
    ///
    /// The fixtures below still EXPRESS themselves as a `settings.json` body,
    /// and `build_ctx` PARSES that body into this map. (T5/S5b: it used to fold
    /// it through the desktop's `load_settings`; the parse replaced that because
    /// both halves of this map are crate types and `crate::config` does not exist
    /// here — see `build_ctx` for the full account, including what the swap costs
    /// and where the fold is pinned instead.)
    ///
    /// `None` = no layer carried at all (the old `config_dir: None`);
    /// `Some(empty)` = a live layer that says nothing. Same silence, different
    /// CAUSE — see `the_packaged_map_keeps_no_layer_and_an_empty_map_apart`.
    overrides: Option<
        std::collections::HashMap<String, fulcrum_harness_core::config_types::AgentOverrideFields>,
    >,
    /// The scratch Space this fixture MINTED, held by its OWNER rather
    /// than as a `PathBuf` copy of one (#96): holding the fixture and
    /// holding its ownership are then the same act, so a green run cannot
    /// leave the dir behind. Declared LAST so it drops LAST among the
    /// fields; every read site (`&ctx.space_cwd`, `ctx.space_cwd.join(..)`)
    /// still compiles through `Deref<Target = Path>`.
    space_cwd: fulcrum_harness_core::test_support::ScratchDir,
}

/// A `Model` for a given bare id (a `fake` provider — the unit
/// tests' catalog entry; a single-model catalog is `fake/m1`, so a
/// frontmatter `model: fake/m2` is STALE by construction — exactly
/// the degrade case).
fn fake_model(id: &str) -> Model {
    Model {
        id: id.to_string(),
        provider: "fake".to_string(),
        base_url: "http://fake".to_string(),
        api_key: "k".to_string(),
        context_window: 128000,
        cost_per_mtok_in: 0.0,
        cost_per_mtok_out: 0.0,
        supports_tools: true,
        supports_thinking: false,
        thinking_levels: Vec::new(),
        api: Some("openai-completions".to_string()),
    }
}

/// `HOME` restore guard (a scope-exit `Drop` — the restore happens
/// even when an assertion panics mid-test; the same pattern as the
/// `list_agents_tool` tests in `r#loop`).
struct RestoreHome(Option<std::ffi::OsString>);
impl Drop for RestoreHome {
    fn drop(&mut self) {
        match self.0.take() {
            // SAFETY: the `ENV_LOCK` is still held at drop time (this
            // guard is declared after the `_lock` guard and outlives
            // it in reverse); no other thread mutates HOME concurrently.
            Some(v) => unsafe {
                std::env::set_var("HOME", v);
            },
            // SAFETY: the `ENV_LOCK` is still held at drop time (this
            // guard is declared after the `_lock` guard and outlives
            // it in reverse); no other thread mutates HOME concurrently.
            None => unsafe {
                std::env::remove_var("HOME");
            },
        }
    }
}

/// The fixture's settings-document filename.
///
/// It is NOT `settings.json`, and that is load-bearing, not cosmetic.
/// `boundary_pins::no_code_reads_the_desktop_settings_file` forbids that name in
/// crate CODE, and the ban is right: after S5b the crate must not read the
/// desktop's settings file, and a fixture that wrote one under its real name
/// would make the boundary untestable-by-inspection. The name here is a fixture
/// artefact carrying the same SHAPE (the `agentOverrides` block of a settings
/// document), which is all
/// `resolve_launch` ever consumed — the real file was only ever there to feed
/// `load_settings`, which this crate does not have.
///
/// THE CLAIM THAT MOVED BECAUSE OF THIS: "a `settings.json` on disk is IGNORED"
/// cannot be pinned from inside the crate any more, because from in here there is
/// no loader to disagree with. It relocated to
/// `src-tauri/tests/launch_settings_ignored.rs`, where the fixture writes the
/// REAL file with the REAL name and the REAL `load_settings` proves the two
/// sources say OPPOSITE things. That is a stronger version of the same pin, not a
/// weaker one.
const FIXTURE_DOCUMENT: &str = "overrides.json";

/// The fixture's document shape: the ONE key `resolve_launch` consumes, at the top level, in the
/// REAL WIRE SPELLING (`agentOverrides`, mapped from `agent_overrides` by
/// `#[serde(rename_all = "camelCase")]`). This is the region of the former `Settings` document that
/// `build_ctx` reads.
///
/// What this mirror buys, stated exactly: a MALFORMED value — `"agentOverrides": []`, a
/// `"model": 7`, any shape `AgentOverrideFields` cannot decode — FAILS the `.expect(...)` below and
/// says so loudly. A RENAMED key does NOT redden: `#[serde(default)]` and the deliberate absence of
/// `deny_unknown_fields` mean serde ignores the unknown key and defaults the field to an empty map,
/// silently. The former full-`Settings` parse behaved identically, so this is parity, not a loss —
/// and the renamed case is caught where it can be, behaviourally, by the assertions downstream.
///
/// Deliberately NOT `serde_json::Value` + indexing: indexing a `Value` yields `Value::Null` for a
/// missing key, and `from_value::<HashMap>` ERRORS on `Null`, so it needs a `.unwrap_or_default()` in
/// front of it — and that `.unwrap_or_default()` swallows the malformed-value failure this struct
/// exists to keep loud. `#[serde(default)]` on the field keeps today's exact acceptance (a document
/// with no `agentOverrides` parses to an empty map) without buying that silence. No
/// `deny_unknown_fields`: the former `Settings` accepted unknown top-level keys, and the `"model"` /
/// `"thinking"` / `"tools"` keys inside an entry belong to `AgentOverrideFields`, not here.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct OverrideDocument {
    #[serde(default)]
    agent_overrides:
        std::collections::HashMap<String, fulcrum_harness_core::config_types::AgentOverrideFields>,
}

/// Build the three inputs (the catalog gets the full `models` vec;
/// `config_dir` is a scratch dir holding the `settings.json` whose
/// `agentOverrides` this fixture wants — PARSED into `Ctx::overrides`, which
/// is what `resolve_launch` now reads; `None` = no packaged layer at all).
///
/// (T5/S5b) This line used to read `config_dir.map(|dir|
/// crate::config::load_settings(dir).agent_overrides)`. It RE-POINTS rather than
/// relocating, and the reason is the S5 RULING's: what `resolve_launch` consumes
/// is `HashMap<String, AgentOverrideFields>`, and BOTH halves of that are crate
/// types since S4 — so the fixture needs the crate DTO, not the desktop loader.
/// `crate::config` does not exist in this crate at all, so the old path was not
/// merely inelegant, it did not compile.
///
/// THE ONE THING THE SWAP COSTS, stated plainly: `load_settings` also runs the
/// ADR 0066 fold (the retired `subagentModels` map → `agent_overrides`, legacy
/// map cleared), and a parse does not. So the five fixtures that used to express
/// themselves in the LEGACY spelling now carry the POST-FOLD document, and the
/// fold is no longer re-run inside this file. Nothing is lost, because the fold
/// is pinned where it lives and where it matters:
///   * `config.rs::a_legacy_subagent_models_file_folds_into_agent_overrides_on_load`
///     and `…the_legacy_subagent_models_key_never_reaches_the_file_again` pin the
///     fold against the real loader and the real disk;
///   * `src-tauri/tests/harness_loop_subagents_db.rs::
///     a_native_subagent_with_a_settings_override_runs_the_override_model`
///     (relocated in S5b) drives the legacy spelling through `load_settings` ALL
///     THE WAY into a child dispatch — the end-to-end claim, kept verbatim.
fn build_ctx(models: Vec<Model>, config_dir: Option<&std::path::Path>) -> Ctx {
    Ctx {
        catalog: ModelCatalog {
            models,
            default_model: None,
            compaction: CompactionConfig::default(),
        },
        // The same document `load_settings` would have parsed (the
        // `policy_gate.rs` fixture re-pointed the same way in S5b). A body this
        // fixture writes is always a VALID partial document (every field is
        // `#[serde(default)]`), so a parse failure here is the fixture's bug —
        // loud, rather than the silent all-default degradation the disk version
        // produced from an unreadable file.
        overrides: config_dir.map(|dir| {
            let raw = std::fs::read_to_string(dir.join(FIXTURE_DOCUMENT))
                .expect("the fixture wrote its settings document");
            serde_json::from_str::<OverrideDocument>(&raw)
                .expect("the fixture's settings document parses")
                .agent_overrides
        }),
        // The constructor owns the name AND the create (#96) — the former
        // bare `join(format!(…-{uuid}))` mint + `create_dir_all` pair had
        // no cleanup anywhere in this file, so every green run leaked one
        // dir per call site. Prefix preserved verbatim (status doc D12:
        // the census attributes leaks by prefix); the tag names the fixture.
        space_cwd: fulcrum_harness_core::test_support::ScratchDir::in_env_temp(
            "harness-launch-test-",
            "space",
        ),
    }
}

/// (ADR 0020) `agent_name: ""` → the launch is returned VERBATIM
/// (the label-only, config-less behavior — never an error).
///
/// The tri-state is the point of this test: an empty `agentName` is NOT a
/// miss (config-less dispatch is deliberate), and `NoName` is what keeps
/// the UI silent for it.
#[test]
fn resolve_launch_no_agent_name_returns_the_launch_verbatim() {
    let ctx = build_ctx(vec![fake_model("m1")], None);
    let launch = LaunchConfig {
        system_prompt: Some("explicit prompt".to_string()),
        model: Some("fake/m1".to_string()),
        thinking: Some("high".to_string()),
        tools: Some(vec!["bash".to_string()]),
        ..Default::default()
    };
    assert_eq!(
        resolve_launch(
            &launch,
            "",
            &ctx.catalog,
            ctx.overrides.as_ref(),
            &ctx.space_cwd,
            &[],
            None,
        ),
        (launch, AgentNameResolution::NoName, None),
        "an empty agentName returns the launch verbatim AND reports `NoName`"
    );
}

/// (ADR 0020) an `agent_name` matching NO discovered definition →
/// the launch is returned VERBATIM. The user-level roots are
/// ISOLATED first (a developer's real `~/.pi/agent/agents/nope.md`
/// would match and break the "no match" case — the same
/// `ENV_LOCK` / `HOME`-to-empty-scratch drop-guard pattern as the
/// `list_agents_tool` tests).
#[test]
fn resolve_launch_unknown_agent_name_returns_the_launch_verbatim() {
    let ctx = build_ctx(vec![fake_model("m1")], None);
    let empty_home = fulcrum_harness_core::test_support::ScratchDir::in_env_temp(
        "harness-resolve-launch-home-",
        "unknown-name",
    );
    // The `env_lock` helper is poison-tolerant (a sibling test
    // panicking while holding the lock must not turn this test's
    // failure into an opaque `PoisonError` panic — see its docs).
    let _lock = fulcrum_harness_core::test_support::env_lock();
    let original = std::env::var_os("HOME");
    let _restore = RestoreHome(original.clone());
    // SAFETY: the `ENV_LOCK` is held for the whole set→assert→restore
    // span (the `env_lock` guard); no other thread mutates HOME
    // concurrently.
    unsafe {
        std::env::set_var("HOME", empty_home.path());
    }
    let launch = LaunchConfig {
        system_prompt: Some("explicit prompt".to_string()),
        model: Some("fake/m1".to_string()),
        thinking: Some("high".to_string()),
        tools: Some(vec!["bash".to_string()]),
        ..Default::default()
    };
    assert_eq!(
        resolve_launch(
            &launch,
            "nope",
            &ctx.catalog,
            ctx.overrides.as_ref(),
            &ctx.space_cwd,
            &[],
            None,
        ),
        (launch.clone(), AgentNameResolution::Unmatched, None),
        "an unknown agentName returns the launch verbatim AND reports the miss"
    );
    // The ADR 0020 half, pinned on its own so it survives a change to the
    // tuple's shape: the CONFIG is byte-equal to the input.
    assert_eq!(
        resolve_launch(
            &launch,
            "nope",
            &ctx.catalog,
            ctx.overrides.as_ref(),
            &ctx.space_cwd,
            &[],
            None,
        )
        .0,
        launch,
        "an unknown agentName returns the launch verbatim"
    );
}

/// (ADR 0020) a CASE-INSENSITIVE exact match applies the frontmatter
/// (the file's `name: scout` matches `agentName: "Scout"`).
#[test]
fn resolve_launch_case_insensitive_match() {
    let ctx = build_ctx(vec![fake_model("m1")], None);
    let agent_file = ctx.space_cwd.join(".agents/agents/scout.md");
    if let Some(parent) = agent_file.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(
        &agent_file,
        "---\nname: scout\ndescription: Fast recon.\nmodel: fake/m1\nthinking: low\ntools: [read]\n---\nYou are a scout.\n",
    )
    .unwrap();
    let launch = LaunchConfig {
        system_prompt: None,
        model: None,
        thinking: None,
        tools: None,
        ..Default::default()
    };
    let (resolved, resolution, _) = resolve_launch(
        &launch,
        "Scout",
        &ctx.catalog,
        ctx.overrides.as_ref(),
        &ctx.space_cwd,
        &[],
        None,
    );
    assert_eq!(
        resolution,
        AgentNameResolution::Matched,
        "a different case is a MATCH (eq_ignore_ascii_case), never a miss"
    );
    assert_eq!(resolved.model, Some("fake/m1".to_string()));
    assert_eq!(resolved.frontmatter_thinking, Some("low".to_string()));
    assert_eq!(resolved.tools, Some(vec!["read".to_string()]));
    assert_eq!(resolved.system_prompt, Some("You are a scout.".to_string()));
}

/// (ADR 0020) an all-`None` launch + a file with `model` (IN the
/// catalog), `thinking`, `tools` + a body → ALL FOUR fields are
/// populated from the file (the frontmatter fills the gaps).
#[test]
fn resolve_launch_frontmatter_fills_gaps() {
    let ctx = build_ctx(vec![fake_model("m1")], None);
    let agent_file = ctx.space_cwd.join(".agents/agents/scout.md");
    if let Some(parent) = agent_file.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(
        &agent_file,
        "---\nname: scout\ndescription: Fast recon.\nmodel: fake/m1\nthinking: low\ntools: [read, bash]\n---\nYou are a scout.\n",
    )
    .unwrap();
    let launch = LaunchConfig {
        system_prompt: None,
        model: None,
        thinking: None,
        tools: None,
        ..Default::default()
    };
    let (resolved, _, _) = resolve_launch(
        &launch,
        "scout",
        &ctx.catalog,
        ctx.overrides.as_ref(),
        &ctx.space_cwd,
        &[],
        None,
    );
    assert_eq!(resolved.system_prompt, Some("You are a scout.".to_string()));
    assert_eq!(resolved.model, Some("fake/m1".to_string()));
    assert_eq!(resolved.frontmatter_thinking, Some("low".to_string()));
    assert_eq!(
        resolved.tools,
        Some(vec!["read".to_string(), "bash".to_string()])
    );
}

/// (ADR 0020) a launch with ALL FOUR fields set to values X + a file
/// with DIFFERENT values Y, EXCEPT `launch.thinking` is `None` →
/// the three set fields keep X (the explicit params win) AND
/// `thinking` becomes Y (the `None` field is filled from the file —
/// the second assertion fails under the verbatim stub, which would
/// leave `thinking` `None`).
#[test]
fn resolve_launch_explicit_params_win_over_frontmatter() {
    let ctx = build_ctx(vec![fake_model("m1")], None);
    let agent_file = ctx.space_cwd.join(".agents/agents/scout.md");
    if let Some(parent) = agent_file.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(
        &agent_file,
        "---\nname: scout\ndescription: Fast recon.\nmodel: fake/m2\nthinking: low\ntools: [read]\n---\nYou are a scout.\n",
    )
    .unwrap();
    let launch = LaunchConfig {
        system_prompt: Some("X prompt".to_string()),
        model: Some("fake/m1".to_string()),
        thinking: None,
        tools: Some(vec!["bash".to_string()]),
        ..Default::default()
    };
    let (resolved, _, _) = resolve_launch(
        &launch,
        "scout",
        &ctx.catalog,
        ctx.overrides.as_ref(),
        &ctx.space_cwd,
        &[],
        None,
    );
    // The explicit params win (the file's `model: fake/m2` is stale
    // anyway — the explicit `fake/m1` is the next layer):
    assert_eq!(resolved.system_prompt, Some("X prompt".to_string()));
    assert_eq!(resolved.model, Some("fake/m1".to_string()));
    assert_eq!(resolved.tools, Some(vec!["bash".to_string()]));
    // The `None` field is filled from the file:
    assert_eq!(resolved.frontmatter_thinking, Some("low".to_string()));
}

/// (ADR 0020) a frontmatter `model` that resolves to NOTHING (not in
/// the catalog — a stale file) degrades to the next layer (the
/// explicit param, else the parent model) — a stale file must not
/// fail the dispatch. `thinking` (unaffected by the model degrade)
/// is still filled from the file — the second assertion fails under
/// the verbatim stub.
#[test]
fn resolve_launch_stale_frontmatter_model_degrades_to_explicit_param() {
    let ctx = build_ctx(vec![fake_model("m1")], None);
    let agent_file = ctx.space_cwd.join(".agents/agents/scout.md");
    if let Some(parent) = agent_file.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(
        &agent_file,
        "---\nname: scout\ndescription: Fast recon.\nmodel: fake/m2\nthinking: low\n---\n",
    )
    .unwrap();
    let launch = LaunchConfig {
        system_prompt: None,
        model: Some("fake/m1".to_string()),
        thinking: None,
        tools: None,
        ..Default::default()
    };
    let (resolved, _, _) = resolve_launch(
        &launch,
        "scout",
        &ctx.catalog,
        ctx.overrides.as_ref(),
        &ctx.space_cwd,
        &[],
        None,
    );
    assert_eq!(
        resolved.model,
        Some("fake/m1".to_string()),
        "the stale frontmatter model degrades to the explicit param"
    );
    assert_eq!(
        resolved.frontmatter_thinking,
        Some("low".to_string()),
        "the thinking is still filled from the file"
    );
}

/// (ADR 0020) a stale frontmatter `model` + an all-`None` launch →
/// `model` degrades to `None` (the parent model applies downstream)
/// AND `tools` is still filled from the file (the second assertion
/// fails under the verbatim stub).
#[test]
fn resolve_launch_stale_frontmatter_model_degrades_to_none() {
    let ctx = build_ctx(vec![fake_model("m1")], None);
    let agent_file = ctx.space_cwd.join(".agents/agents/scout.md");
    if let Some(parent) = agent_file.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(
        &agent_file,
        "---\nname: scout\ndescription: Fast recon.\nmodel: fake/m2\ntools: [read]\n---\n",
    )
    .unwrap();
    let launch = LaunchConfig {
        system_prompt: None,
        model: None,
        thinking: None,
        tools: None,
        ..Default::default()
    };
    let (resolved, _, _) = resolve_launch(
        &launch,
        "scout",
        &ctx.catalog,
        ctx.overrides.as_ref(),
        &ctx.space_cwd,
        &[],
        None,
    );
    assert_eq!(
        resolved.model, None,
        "the stale frontmatter model degrades to `None` (the parent model applies downstream)"
    );
    assert_eq!(
        resolved.tools,
        Some(vec!["read".to_string()]),
        "the tools are still filled from the file"
    );
}

/// (ADR 0020) a stale frontmatter `model` WITH a `:<level>` suffix:
/// the suffix is stripped ONLY for the resolvability check (the bare
/// `fake/m2` is not in the catalog — the suffix does not save it)
/// AND `system_prompt` is still filled from the body (the second
/// assertion fails under the verbatim stub).
#[test]
fn resolve_launch_stale_model_with_level_suffix_degrades() {
    let ctx = build_ctx(vec![fake_model("m1")], None);
    let agent_file = ctx.space_cwd.join(".agents/agents/scout.md");
    if let Some(parent) = agent_file.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(
        &agent_file,
        "---\nname: scout\ndescription: Fast recon.\nmodel: fake/m2:high\n---\nYou are a scout.\n",
    )
    .unwrap();
    let launch = LaunchConfig {
        system_prompt: None,
        model: None,
        thinking: None,
        tools: None,
        ..Default::default()
    };
    let (resolved, _, _) = resolve_launch(
        &launch,
        "scout",
        &ctx.catalog,
        ctx.overrides.as_ref(),
        &ctx.space_cwd,
        &[],
        None,
    );
    assert_eq!(
        resolved.model, None,
        "the bare `fake/m2` is not in the catalog — the suffix does not save it"
    );
    assert_eq!(
        resolved.system_prompt,
        Some("You are a scout.".to_string()),
        "the body is still filled from the file"
    );
}

/// (ADR 0020) unknown tool names in the frontmatter are DROPPED (a
/// file hint, not precise intent) — known names are kept.
#[test]
fn resolve_launch_unknown_tool_names_are_dropped() {
    let ctx = build_ctx(vec![fake_model("m1")], None);
    let agent_file = ctx.space_cwd.join(".agents/agents/scout.md");
    if let Some(parent) = agent_file.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(
        &agent_file,
        "---\nname: scout\ndescription: Fast recon.\ntools: [read, bogus_tool]\n---\n",
    )
    .unwrap();
    let launch = LaunchConfig {
        system_prompt: None,
        model: None,
        thinking: None,
        tools: None,
        ..Default::default()
    };
    let (resolved, _, _) = resolve_launch(
        &launch,
        "scout",
        &ctx.catalog,
        ctx.overrides.as_ref(),
        &ctx.space_cwd,
        &[],
        None,
    );
    assert_eq!(
        resolved.tools,
        Some(vec!["read".to_string()]),
        "known names are kept, unknown names are dropped"
    );
}

/// (ADR 0020) a frontmatter `tools` list that empties out after the
/// unknown-name drop is treated as ABSENT (the child is never
/// zeroed out by a stale file) AND `model` (IN the catalog) is
/// still filled from the file (the second assertion fails under the
/// verbatim stub).
#[test]
fn resolve_launch_tools_emptied_out_degrades_to_none() {
    let ctx = build_ctx(vec![fake_model("m1")], None);
    let agent_file = ctx.space_cwd.join(".agents/agents/scout.md");
    if let Some(parent) = agent_file.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(
        &agent_file,
        "---\nname: scout\ndescription: Fast recon.\nmodel: fake/m1\ntools: [bogus_tool]\n---\n",
    )
    .unwrap();
    let launch = LaunchConfig {
        system_prompt: None,
        model: None,
        thinking: None,
        tools: None,
        ..Default::default()
    };
    let (resolved, _, _) = resolve_launch(
        &launch,
        "scout",
        &ctx.catalog,
        ctx.overrides.as_ref(),
        &ctx.space_cwd,
        &[],
        None,
    );
    assert_eq!(
        resolved.tools, None,
        "an emptied-out list degrades to `None` (never an empty allowlist)"
    );
    assert_eq!(
        resolved.model,
        Some("fake/m1".to_string()),
        "the model (in the catalog) is still filled from the file"
    );
}

/// (ADR 0020) a frontmatter `tools` list that holds ONLY the
/// parent-guarded names (`subagent` / `list_agents` — they can never
/// reach the child) is treated as ABSENT (the child is never
/// zeroed out by a stale file) AND `model` (IN the catalog) is
/// still filled from the file (the second assertion fails under a
/// no-op change).
///
/// No `env_lock()` here (intentional): `resolve_launch` reads `HOME`
/// (via `discover_agents` → `user_roots`) concurrently with the
/// `HOME`-mutating tests, but the isolation is safe by construction:
/// (1) the space-level roots are scanned FIRST (first-wins dedupe),
/// so a user-level same-name file can never shadow the space-level
/// definition written below; (2) the mutators' scratch homes contain
/// no agent files. Asserting on a USER-level definition would
/// require `env_lock()` first.
#[test]
fn resolve_launch_guarded_tool_names_in_frontmatter_degrade_to_none() {
    let ctx = build_ctx(vec![fake_model("m1")], None);
    let agent_file = ctx.space_cwd.join(".agents/agents/scout.md");
    if let Some(parent) = agent_file.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(
        &agent_file,
        "---\nname: scout\ndescription: Fast recon.\nmodel: fake/m1\ntools: [subagent, list_agents]\n---\n",
    )
    .unwrap();
    let launch = LaunchConfig {
        system_prompt: None,
        model: None,
        thinking: None,
        tools: None,
        ..Default::default()
    };
    let (resolved, _, _) = resolve_launch(
        &launch,
        "scout",
        &ctx.catalog,
        ctx.overrides.as_ref(),
        &ctx.space_cwd,
        &[],
        None,
    );
    assert_eq!(
        resolved.tools, None,
        "a guarded-only list degrades to `None` (never an empty allowlist)"
    );
    assert_eq!(
        resolved.model,
        Some("fake/m1".to_string()),
        "the model (in the catalog) is still filled from the file"
    );
}

/// (ADR 0020) an EMPTY frontmatter body means "no system prompt" (an
/// `or_else` must not turn it into `Some("")` — `dispatch_native`
/// would prepend an empty message) AND `thinking` is still filled
/// from the file (the second assertion fails under the verbatim
/// stub).
#[test]
fn resolve_launch_empty_body_means_no_system_prompt() {
    let ctx = build_ctx(vec![fake_model("m1")], None);
    let agent_file = ctx.space_cwd.join(".agents/agents/scout.md");
    if let Some(parent) = agent_file.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(
        &agent_file,
        "---\nname: scout\ndescription: Fast recon.\nthinking: low\n---\n",
    )
    .unwrap();
    let launch = LaunchConfig {
        system_prompt: None,
        model: None,
        thinking: None,
        tools: None,
        ..Default::default()
    };
    let (resolved, _, _) = resolve_launch(
        &launch,
        "scout",
        &ctx.catalog,
        ctx.overrides.as_ref(),
        &ctx.space_cwd,
        &[],
        None,
    );
    assert_eq!(
        resolved.system_prompt, None,
        "an empty body means `None` (NOT `Some(\"\")` )"
    );
    assert_eq!(
        resolved.frontmatter_thinking,
        Some("low".to_string()),
        "the thinking is still filled from the file"
    );
}

/// (ADR 0023) a settings `subagentModels` override (RESOLVABLE —
/// in the catalog) beats the frontmatter `model`.
#[test]
fn resolve_launch_settings_override_beats_frontmatter_model() {
    let config_dir = fulcrum_harness_core::test_support::ScratchDir::in_env_temp(
        "harness-resolve-launch-settings-",
        "override-beats-file",
    );
    std::fs::write(
        config_dir.join(FIXTURE_DOCUMENT),
        r#"{ "agentOverrides": { "scout": { "model": "fake/m2" } } }"#,
    )
    .unwrap();
    let home = fulcrum_harness_core::test_support::ScratchDir::in_env_temp(
        "harness-resolve-launch-home-",
        "override-beats-file",
    );
    std::fs::create_dir_all(home.join(".agents/agents")).unwrap();
    std::fs::write(
        home.join(".agents/agents/scout.md"),
        "---\nname: scout\ndescription: Fast recon.\nmodel: fake/m1\n---\nYou are a scout.\n",
    )
    .unwrap();
    let _lock = fulcrum_harness_core::test_support::env_lock();
    let original = std::env::var_os("HOME");
    let _restore = RestoreHome(original.clone());
    // SAFETY: the `ENV_LOCK` is held for the whole set→assert→restore
    // span (the `env_lock` guard); no other thread mutates HOME
    // concurrently.
    unsafe {
        std::env::set_var("HOME", home.path());
    }
    let ctx = build_ctx(vec![fake_model("m1"), fake_model("m2")], Some(&config_dir));
    let (resolved, _, _) = resolve_launch(
        &LaunchConfig::default(),
        "scout",
        &ctx.catalog,
        ctx.overrides.as_ref(),
        &ctx.space_cwd,
        &[],
        None,
    );
    assert_eq!(
        resolved.model,
        Some("fake/m2".to_string()),
        "the settings override beats the frontmatter model"
    );
}

/// (ADR 0023) the EXPLICIT launch param beats the settings override.
#[test]
fn resolve_launch_explicit_param_beats_settings_override() {
    let config_dir = fulcrum_harness_core::test_support::ScratchDir::in_env_temp(
        "harness-resolve-launch-settings-",
        "explicit-beats-override",
    );
    std::fs::write(
        config_dir.join(FIXTURE_DOCUMENT),
        r#"{ "agentOverrides": { "scout": { "model": "fake/m2" } } }"#,
    )
    .unwrap();
    let home = fulcrum_harness_core::test_support::ScratchDir::in_env_temp(
        "harness-resolve-launch-home-",
        "explicit-beats-override",
    );
    std::fs::create_dir_all(home.join(".agents/agents")).unwrap();
    std::fs::write(
        home.join(".agents/agents/scout.md"),
        "---\nname: scout\ndescription: Fast recon.\nmodel: fake/m1\n---\nYou are a scout.\n",
    )
    .unwrap();
    let _lock = fulcrum_harness_core::test_support::env_lock();
    let original = std::env::var_os("HOME");
    let _restore = RestoreHome(original.clone());
    // SAFETY: the `ENV_LOCK` is held for the whole set→assert→restore
    // span (the `env_lock` guard); no other thread mutates HOME
    // concurrently.
    unsafe {
        std::env::set_var("HOME", home.path());
    }
    let ctx = build_ctx(vec![fake_model("m1"), fake_model("m2")], Some(&config_dir));
    let launch = LaunchConfig {
        model: Some("fake/m1".to_string()),
        ..Default::default()
    };
    let (resolved, _, _) = resolve_launch(
        &launch,
        "scout",
        &ctx.catalog,
        ctx.overrides.as_ref(),
        &ctx.space_cwd,
        &[],
        None,
    );
    assert_eq!(
        resolved.model,
        Some("fake/m1".to_string()),
        "the explicit param beats the settings override"
    );
}

/// (ADR 0023) a settings override that resolves to NOTHING (NOT in
/// the catalog — a stale override) degrades SOFT to the frontmatter
/// `model` (never an error, never `None`).
#[test]
fn resolve_launch_stale_override_degrades_to_frontmatter() {
    let config_dir = fulcrum_harness_core::test_support::ScratchDir::in_env_temp(
        "harness-resolve-launch-settings-",
        "stale-override",
    );
    std::fs::write(
        config_dir.join(FIXTURE_DOCUMENT),
        r#"{ "agentOverrides": { "scout": { "model": "fake/nope" } } }"#,
    )
    .unwrap();
    let home = fulcrum_harness_core::test_support::ScratchDir::in_env_temp(
        "harness-resolve-launch-home-",
        "stale-override",
    );
    std::fs::create_dir_all(home.join(".agents/agents")).unwrap();
    std::fs::write(
        home.join(".agents/agents/scout.md"),
        "---\nname: scout\ndescription: Fast recon.\nmodel: fake/m1\n---\nYou are a scout.\n",
    )
    .unwrap();
    let _lock = fulcrum_harness_core::test_support::env_lock();
    let original = std::env::var_os("HOME");
    let _restore = RestoreHome(original.clone());
    // SAFETY: the `ENV_LOCK` is held for the whole set→assert→restore
    // span (the `env_lock` guard); no other thread mutates HOME
    // concurrently.
    unsafe {
        std::env::set_var("HOME", home.path());
    }
    let ctx = build_ctx(vec![fake_model("m1"), fake_model("m2")], Some(&config_dir));
    let (resolved, _, _) = resolve_launch(
        &LaunchConfig::default(),
        "scout",
        &ctx.catalog,
        ctx.overrides.as_ref(),
        &ctx.space_cwd,
        &[],
        None,
    );
    assert_eq!(
        resolved.model,
        Some("fake/m1".to_string()),
        "a stale override degrades to the frontmatter model (soft)"
    );
}

/// (ADR 0023) the override key matches CASE-INSENSITIVELY (a capital
/// settings key `"Scout"` matches the file's `name: scout` + the
/// case-insensitive `agentName` `"Scout"`).
#[test]
fn resolve_launch_case_insensitive_override_key() {
    let config_dir = fulcrum_harness_core::test_support::ScratchDir::in_env_temp(
        "harness-resolve-launch-settings-",
        "case-insensitive-key",
    );
    std::fs::write(
        config_dir.join(FIXTURE_DOCUMENT),
        r#"{ "agentOverrides": { "Scout": { "model": "fake/m2" } } }"#,
    )
    .unwrap();
    let home = fulcrum_harness_core::test_support::ScratchDir::in_env_temp(
        "harness-resolve-launch-home-",
        "case-insensitive-key",
    );
    std::fs::create_dir_all(home.join(".agents/agents")).unwrap();
    std::fs::write(
        home.join(".agents/agents/scout.md"),
        "---\nname: scout\ndescription: Fast recon.\nmodel: fake/m1\n---\nYou are a scout.\n",
    )
    .unwrap();
    let _lock = fulcrum_harness_core::test_support::env_lock();
    let original = std::env::var_os("HOME");
    let _restore = RestoreHome(original.clone());
    // SAFETY: the `ENV_LOCK` is held for the whole set→assert→restore
    // span (the `env_lock` guard); no other thread mutates HOME
    // concurrently.
    unsafe {
        std::env::set_var("HOME", home.path());
    }
    let ctx = build_ctx(vec![fake_model("m1"), fake_model("m2")], Some(&config_dir));
    let (resolved, _, _) = resolve_launch(
        &LaunchConfig::default(),
        "Scout",
        &ctx.catalog,
        ctx.overrides.as_ref(),
        &ctx.space_cwd,
        &[],
        None,
    );
    assert_eq!(
        resolved.model,
        Some("fake/m2".to_string()),
        "the capital settings key matches the lowercase agentName"
    );
}

/// (ADR 0023) a `settings.json` with an EMPTY `subagentModels` map →
/// no override layer → the frontmatter `model` applies (today's
/// behavior).
#[test]
fn resolve_launch_no_override_keeps_the_frontmatter() {
    let config_dir = fulcrum_harness_core::test_support::ScratchDir::in_env_temp(
        "harness-resolve-launch-settings-",
        "no-override",
    );
    std::fs::write(
        config_dir.join(FIXTURE_DOCUMENT),
        r#"{ "agentOverrides": {} }"#,
    )
    .unwrap();
    let home = fulcrum_harness_core::test_support::ScratchDir::in_env_temp(
        "harness-resolve-launch-home-",
        "no-override",
    );
    std::fs::create_dir_all(home.join(".agents/agents")).unwrap();
    std::fs::write(
        home.join(".agents/agents/scout.md"),
        "---\nname: scout\ndescription: Fast recon.\nmodel: fake/m1\n---\nYou are a scout.\n",
    )
    .unwrap();
    let _lock = fulcrum_harness_core::test_support::env_lock();
    let original = std::env::var_os("HOME");
    let _restore = RestoreHome(original.clone());
    // SAFETY: the `ENV_LOCK` is held for the whole set→assert→restore
    // span (the `env_lock` guard); no other thread mutates HOME
    // concurrently.
    unsafe {
        std::env::set_var("HOME", home.path());
    }
    let ctx = build_ctx(vec![fake_model("m1"), fake_model("m2")], Some(&config_dir));
    let (resolved, _, _) = resolve_launch(
        &LaunchConfig::default(),
        "scout",
        &ctx.catalog,
        ctx.overrides.as_ref(),
        &ctx.space_cwd,
        &[],
        None,
    );
    assert_eq!(
        resolved.model,
        Some("fake/m1".to_string()),
        "no override → the frontmatter model applies"
    );
}

/// (ADR 0023 thinking split) the frontmatter's `thinking` moves to
/// its OWN field (`frontmatter_thinking`): `thinking` holds the
/// EXPLICIT param only (`None` here) — the dispatch layers the
/// frontmatter's `thinking` LAST.
#[test]
fn resolve_launch_frontmatter_thinking_migrates_to_its_own_field() {
    let home = fulcrum_harness_core::test_support::ScratchDir::in_env_temp(
        "harness-resolve-launch-home-",
        "thinking-migrates",
    );
    std::fs::create_dir_all(home.join(".agents/agents")).unwrap();
    std::fs::write(
        home.join(".agents/agents/scout.md"),
        "---\nname: scout\ndescription: Fast recon.\nthinking: low\n---\nYou are a scout.\n",
    )
    .unwrap();
    let _lock = fulcrum_harness_core::test_support::env_lock();
    let original = std::env::var_os("HOME");
    let _restore = RestoreHome(original.clone());
    // SAFETY: the `ENV_LOCK` is held for the whole set→assert→restore
    // span (the `env_lock` guard); no other thread mutates HOME
    // concurrently.
    unsafe {
        std::env::set_var("HOME", home.path());
    }
    let ctx = build_ctx(vec![fake_model("m1")], None);
    let (resolved, _, _) = resolve_launch(
        &LaunchConfig::default(),
        "scout",
        &ctx.catalog,
        ctx.overrides.as_ref(),
        &ctx.space_cwd,
        &[],
        None,
    );
    assert_eq!(
        resolved.thinking, None,
        "`thinking` holds the EXPLICIT param only"
    );
    assert_eq!(
        resolved.frontmatter_thinking,
        Some("low".to_string()),
        "the frontmatter's `thinking` moves to its own field"
    );
}

// ── (ADR 0066/0067/0068) The override layer: `explicit > override >
//    frontmatter > parent`, each field resolved independently ──────────

/// (ADR 0066 thinking) A fixture model that ADVERTISES thinking levels.
/// `fake_model` sets `supports_thinking: false` with an empty
/// `thinking_levels` — and an empty set SOFT-PASSES
/// (`catalog::supports_thinking_level_empty_set_soft_passes`), which makes
/// the "the winning model does not advertise the pinned level → demote"
/// rule UNTESTABLE against it. Every thinking-level assertion below uses
/// this model instead.
fn levelled_model(id: &str) -> Model {
    Model {
        thinking_levels: vec!["low".to_string(), "high".to_string()],
        supports_thinking: true,
        ..fake_model(id)
    }
}

/// The two HOME-isolation guards plus the `Ctx` over the settings dir —
/// returned TOGETHER, because the guards must outlive the helper: the
/// assertions run in the caller's body, and `discover_agents` reads `HOME`
/// there (via `user_roots`). Dropping them at the end of a helper would
/// restore the real `~/.agents/agents` mid-test.
struct World {
    /// Declared FIRST so it drops FIRST — the same ordering the existing
    /// tests get from their `let _lock` / `let _restore` sequence, which
    /// `RestoreHome`'s SAFETY comment depends on (the restore happens while
    /// the `ENV_LOCK` is still held).
    _restore: RestoreHome,
    _lock: std::sync::MutexGuard<'static, ()>,
    ctx: Ctx,
    /// The isolated `$HOME` this `World` pointed the process at, and the
    /// settings dir `settings_body` was written into. Fields drop in
    /// DECLARATION order, so these two — declared LAST — drop AFTER `_restore`
    /// and `_lock`: `$HOME` is restored (while the lock is still held) first,
    /// and only then is the dir it named removed. Declaring them before
    /// `_restore` would remove the dir while `$HOME` still pointed at it,
    /// and the lib reads env WITHOUT holding `ENV_LOCK` (see its docs), so
    /// another test could observe that hole.
    ///
    /// (Fulcrum T3) The settings dir is STILL minted and STILL written, even
    /// though `resolve_launch` no longer reads it: it is the fixture's
    /// vocabulary (every case below is written as a settings document), it is
    /// what `build_ctx` folds into `Ctx::overrides`, and
    /// `resolve_launch_ignores_a_settings_file_holding_a_different_override`
    /// needs a real file to prove the read is gone.
    _home: fulcrum_harness_core::test_support::ScratchDir,
    _settings: fulcrum_harness_core::test_support::ScratchDir,
    /// (Fulcrum T3) Where the settings document was written, kept readable so
    /// a test can assert the FILE EXISTS (the non-vacuity precondition of the
    /// "the file is ignored" pin) — the dir itself is owned by `_settings`.
    settings_dir: std::path::PathBuf,
}

/// Write a `settings.json` holding `agentOverrides` for `scout` (ADR 0066)
/// and an isolated HOME holding the `scout.md` definition, and return the
/// `Ctx` over them. Keeps the ADR 0066 tests below from repeating the
/// `env_lock` / `RestoreHome` / scratch-dir dance.
///
/// (Fulcrum T3) The settings document is FOLDED into the packaged map by
/// `build_ctx`; `resolve_launch` reads the map, never the file.
fn write_override_world(settings_body: &str, definition: &str) -> World {
    write_override_world_with_file(definition, Some(settings_body))
}

/// The same fixture with the DEFINITION first and the settings document as an
/// `Option` — the shape the Fulcrum T3 pins need, where "no settings file at
/// all" is itself one of the cases under test (the `None` layer, i.e. the old
/// `config_dir: None` identity). `settings_body: None` mints NO settings dir
/// and leaves `Ctx::overrides` at `None`.
fn write_override_world_with_file(definition: &str, settings_body: Option<&str>) -> World {
    let config_dir = fulcrum_harness_core::test_support::ScratchDir::in_env_temp(
        "harness-resolve-launch-settings-",
        "world",
    );
    if let Some(body) = settings_body {
        std::fs::write(config_dir.join(FIXTURE_DOCUMENT), body).unwrap();
    }
    let home = fulcrum_harness_core::test_support::ScratchDir::in_env_temp(
        "harness-resolve-launch-home-",
        "world",
    );
    std::fs::create_dir_all(home.join(".agents/agents")).unwrap();
    std::fs::write(home.join(".agents/agents/scout.md"), definition).unwrap();
    let lock = fulcrum_harness_core::test_support::env_lock();
    let original = std::env::var_os("HOME");
    let restore = RestoreHome(original.clone());
    // SAFETY: the `ENV_LOCK` is held for the whole set→assert→restore
    // span (the `env_lock` guard the `World` carries); no other thread
    // mutates HOME concurrently.
    unsafe {
        std::env::set_var("HOME", home.path());
    }
    let ctx = build_ctx(
        vec![fake_model("m1"), fake_model("m2"), levelled_model("m3")],
        // A dir with NO `settings.json` folds to an EMPTY map, which is
        // `Some(empty)` — a live layer that says nothing. When this fixture is
        // asked for no file at all, pass `None` so `overrides` is `None` (the
        // layer that cannot speak) and the two causes stay distinguishable.
        settings_body.map(|_| config_dir.path()),
    );
    // Both dirs MOVE INTO the `World`: a helper-local guard would
    // `remove_dir_all` the fixture at the end of this helper, while the
    // caller is still asserting against it.
    World {
        _restore: restore,
        _lock: lock,
        ctx,
        _home: home,
        settings_dir: config_dir.to_path_buf(),
        _settings: config_dir,
    }
}

/// So a test can hold the guards and read the `Ctx` through one binding
/// (`let ctx = write_override_world(..); ctx.catalog`).
impl std::ops::Deref for World {
    type Target = Ctx;
    fn deref(&self) -> &Ctx {
        &self.ctx
    }
}

/// (ADR 0066) The override layer beats the frontmatter for ALL THREE
/// fields at once — the chain is `explicit > override > frontmatter >
/// parent`. Today only the `model` arm of the override exists (ADR 0023's
/// `subagentModels`), so the `thinking` and `tools` assertions are the
/// missing behaviour.
#[test]
fn resolve_launch_the_override_beats_the_frontmatter_for_every_field() {
    let ctx = write_override_world(
        r#"{ "agentOverrides": { "scout": { "model": "fake/m3", "thinking": "high", "tools": ["read"] } } }"#,
        "---\nname: scout\ndescription: Fast recon.\nmodel: fake/m1\nthinking: low\ntools: [bash]\n---\nYou are a scout.\n",
    );
    let (resolved, _, _) = resolve_launch(
        &LaunchConfig::default(),
        "scout",
        &ctx.catalog,
        ctx.overrides.as_ref(),
        &ctx.space_cwd,
        &[],
        None,
    );
    assert_eq!(
        resolved.model,
        Some("fake/m3".to_string()),
        "the override model beats the frontmatter's"
    );
    assert_eq!(
        resolved.thinking,
        Some("high".to_string()),
        "the override thinking beats the frontmatter's (and lands in `thinking`, \
         the TOP rung of the dispatch's chain, so it outranks the model key's suffix)"
    );
    assert_eq!(
        resolved.tools,
        Some(vec!["read".to_string()]),
        "the override tools beat the frontmatter's"
    );
}

/// (ADR 0066) PER-FIELD INDEPENDENCE: an entry pinning ONLY `model` lets
/// thinking and tools keep coming from the file. Each layer supplies each
/// field on its own — the shape that makes an override that says one thing
/// not silently mute the other two.
#[test]
fn resolve_launch_an_override_pinning_only_model_leaves_the_others_with_the_file() {
    let ctx = write_override_world(
        r#"{ "agentOverrides": { "scout": { "model": "fake/m3" } } }"#,
        "---\nname: scout\ndescription: Fast recon.\nmodel: fake/m1\nthinking: low\ntools: [bash]\n---\nYou are a scout.\n",
    );
    let (resolved, _, _) = resolve_launch(
        &LaunchConfig::default(),
        "scout",
        &ctx.catalog,
        ctx.overrides.as_ref(),
        &ctx.space_cwd,
        &[],
        None,
    );
    assert_eq!(resolved.model, Some("fake/m3".to_string()));
    assert_eq!(
        resolved.thinking, None,
        "`thinking` holds only the explicit param / the override — a file value \
         never moves into it"
    );
    assert_eq!(
        resolved.frontmatter_thinking,
        Some("low".to_string()),
        "the file's thinking still travels in its OWN field"
    );
    assert_eq!(
        resolved.tools,
        Some(vec!["bash".to_string()]),
        "the file's tools apply — the override does not speak"
    );
}

/// (ADR 0066) The EXPLICIT param still beats the override for all three
/// fields (the override is a layer UNDER the `subagent` tool params, never
/// over them), and the explicit `tools` stay VERBATIM — unfiltered.
#[test]
fn resolve_launch_the_explicit_param_beats_the_override_for_every_field() {
    let ctx = write_override_world(
        r#"{ "agentOverrides": { "scout": { "model": "fake/m3", "thinking": "high", "tools": ["read"] } } }"#,
        "---\nname: scout\ndescription: Fast recon.\nmodel: fake/m1\n---\nYou are a scout.\n",
    );
    let launch = LaunchConfig {
        model: Some("fake/m1".to_string()),
        thinking: Some("low".to_string()),
        tools: Some(vec!["subagent".to_string()]),
        ..Default::default()
    };
    let (resolved, _, _) = resolve_launch(
        &launch,
        "scout",
        &ctx.catalog,
        ctx.overrides.as_ref(),
        &ctx.space_cwd,
        &[],
        None,
    );
    assert_eq!(resolved.model, Some("fake/m1".to_string()));
    assert_eq!(resolved.thinking, Some("low".to_string()));
    assert_eq!(
        resolved.tools,
        Some(vec!["subagent".to_string()]),
        "an explicit `tools` list is NEVER filtered here (its verbatim semantics \
         belong to `subagent_flow.rs`)"
    );
}

/// (ADR 0067) An override NEVER SPEAKS BY BEING EMPTY: `tools: []` and a
/// list that filters down to nothing both fall through to the file, so no
/// override can hand a **Subagent session** zero tools. `subagent` /
/// `list_agents` are stripped at the override layer too — the recursion
/// guard now applies to every layer, not only the frontmatter's.
#[test]
fn resolve_launch_an_empty_or_filtered_empty_override_tools_list_falls_through() {
    for (label, body) in [
        (
            "an empty list",
            r#"{ "agentOverrides": { "scout": { "tools": [] } } }"#,
        ),
        (
            "a list of unknown names",
            r#"{ "agentOverrides": { "scout": { "tools": ["no-such-tool"] } } }"#,
        ),
        (
            "a list of only the guarded names",
            r#"{ "agentOverrides": { "scout": { "tools": ["subagent", "list_agents"] } } }"#,
        ),
    ] {
        let ctx = write_override_world(
            body,
            "---\nname: scout\ndescription: Fast recon.\ntools: [read, bash]\n---\n",
        );
        let (resolved, _, _) = resolve_launch(
            &LaunchConfig::default(),
            "scout",
            &ctx.catalog,
            ctx.overrides.as_ref(),
            &ctx.space_cwd,
            &[],
            None,
        );
        assert_eq!(
            resolved.tools,
            Some(vec!["read".to_string(), "bash".to_string()]),
            "{label} must fall through to the file, never zero the child out"
        );
    }
}

/// (ADR 0066) A valid NARROWING override wins (the point of the field), and
/// the guarded names are dropped from a list that survives the filter — so
/// an override can never grant a child a delegation route.
#[test]
fn resolve_launch_a_narrowing_override_wins_and_the_guarded_names_are_stripped() {
    let ctx = write_override_world(
        r#"{ "agentOverrides": { "scout": { "tools": ["read", "subagent", "no-such-tool"] } } }"#,
        "---\nname: scout\ndescription: Fast recon.\ntools: [read, bash]\n---\n",
    );
    let (resolved, _, _) = resolve_launch(
        &LaunchConfig::default(),
        "scout",
        &ctx.catalog,
        ctx.overrides.as_ref(),
        &ctx.space_cwd,
        &[],
        None,
    );
    assert_eq!(
        resolved.tools,
        Some(vec!["read".to_string()]),
        "the surviving name wins; `subagent` and the unknown name are dropped"
    );
}

/// (ADR 0066 + the dispatch's validation) An override `thinking` the
/// RESOLVED model does not advertise is not written into `thinking` — the
/// dispatch drops it (`subagent_flow.rs`: `if !model.supports_thinking_level
/// { thinking = None }`), so writing/reporting it would be the ADR 0068 lie.
/// `fake/m3` advertises `low`/`high` only (`levelled_model`), so `xhigh`
/// demotes; the demoted override leaves no trace in `thinking`.
#[test]
fn resolve_launch_an_override_thinking_the_model_lacks_is_demoted() {
    let ctx = write_override_world(
        r#"{ "agentOverrides": { "scout": { "model": "fake/m3", "thinking": "xhigh" } } }"#,
        "---\nname: scout\ndescription: Fast recon.\nmodel: fake/m1\n---\n",
    );
    let (resolved, _, _) = resolve_launch(
        &LaunchConfig::default(),
        "scout",
        &ctx.catalog,
        ctx.overrides.as_ref(),
        &ctx.space_cwd,
        &[],
        None,
    );
    assert_eq!(resolved.model, Some("fake/m3".to_string()));
    assert_eq!(
        resolved.thinking, None,
        "the pinned level is not advertised by the winning model — the dispatch \
         would drop it, so the resolver must not promote it either"
    );
}

/// (ADR 0066) The CASE-INSENSITIVE lookup now happens ONCE for three
/// fields: a capital stored key still selects the whole entry (the ADR 0023
/// `resolve_launch_case_insensitive_override_key` guarantee, widened), and
/// the entry's OTHER fields come along with it.
#[test]
fn resolve_launch_a_capital_override_key_selects_the_whole_entry() {
    let ctx = write_override_world(
        r#"{ "agentOverrides": { "Scout": { "model": "fake/m3", "tools": ["read"] } } }"#,
        "---\nname: scout\ndescription: Fast recon.\nmodel: fake/m1\ntools: [bash]\n---\n",
    );
    let (resolved, _, _) = resolve_launch(
        &LaunchConfig::default(),
        "Scout",
        &ctx.catalog,
        ctx.overrides.as_ref(),
        &ctx.space_cwd,
        &[],
        None,
    );
    assert_eq!(
        resolved.model,
        Some("fake/m3".to_string()),
        "the capital settings key matches the lowercase agent name"
    );
    assert_eq!(resolved.tools, Some(vec!["read".to_string()]));
}

/// (ADR 0066) `config_dir: None` — no settings file at all — is a layer
/// that CANNOT SPEAK (not an empty map), and an EMPTY `agentOverrides` map
/// behaves identically: both leave the frontmatter in charge.
#[test]
fn resolve_launch_no_settings_and_an_empty_map_are_both_a_silent_layer() {
    // (a) no `config_dir` at all.
    let home = fulcrum_harness_core::test_support::ScratchDir::in_env_temp(
        "harness-resolve-launch-home-",
        "no-settings-layer",
    );
    std::fs::create_dir_all(home.join(".agents/agents")).unwrap();
    std::fs::write(
        home.join(".agents/agents/scout.md"),
        "---\nname: scout\ndescription: Fast recon.\nmodel: fake/m1\ntools: [read]\n---\n",
    )
    .unwrap();
    let _lock = fulcrum_harness_core::test_support::env_lock();
    let original = std::env::var_os("HOME");
    let _restore = RestoreHome(original.clone());
    // SAFETY: the `ENV_LOCK` is held for the whole set→assert→restore span.
    unsafe {
        std::env::set_var("HOME", home.path());
    }
    let ctx = build_ctx(vec![fake_model("m1")], None);
    let (resolved, _, _) = resolve_launch(
        &LaunchConfig::default(),
        "scout",
        &ctx.catalog,
        ctx.overrides.as_ref(),
        &ctx.space_cwd,
        &[],
        None,
    );
    assert_eq!(resolved.model, Some("fake/m1".to_string()));
    assert_eq!(resolved.tools, Some(vec!["read".to_string()]));
    drop(_restore);
    drop(_lock);
    // (b) a file whose map is EMPTY — the same outcome.
    let ctx = write_override_world(
        r#"{ "agentOverrides": {} }"#,
        "---\nname: scout\ndescription: Fast recon.\nmodel: fake/m1\ntools: [read]\n---\n",
    );
    let (resolved, _, _) = resolve_launch(
        &LaunchConfig::default(),
        "scout",
        &ctx.catalog,
        ctx.overrides.as_ref(),
        &ctx.space_cwd,
        &[],
        None,
    );
    assert_eq!(
        resolved.model,
        Some("fake/m1".to_string()),
        "an empty map is no layer — the frontmatter applies"
    );
    assert_eq!(resolved.tools, Some(vec!["read".to_string()]));
}

/// (ADR 0023, kept) An override-pinned model missing from the catalog
/// degrades SOFT to the frontmatter (a stale override must never fail the
/// dispatch), while the entry's other fields keep applying — the fields are
/// resolved independently, so a stale model cannot mute a valid tools pin.
#[test]
fn resolve_launch_a_stale_override_model_degrades_and_the_other_fields_survive() {
    let ctx = write_override_world(
        r#"{ "agentOverrides": { "scout": { "model": "fake/nope", "tools": ["read"] } } }"#,
        "---\nname: scout\ndescription: Fast recon.\nmodel: fake/m1\ntools: [bash]\n---\n",
    );
    let (resolved, _, _) = resolve_launch(
        &LaunchConfig::default(),
        "scout",
        &ctx.catalog,
        ctx.overrides.as_ref(),
        &ctx.space_cwd,
        &[],
        None,
    );
    assert_eq!(
        resolved.model,
        Some("fake/m1".to_string()),
        "the stale override model degrades to the frontmatter (soft)"
    );
    assert_eq!(
        resolved.tools,
        Some(vec!["read".to_string()]),
        "the override's tools still apply — per-field independence"
    );
}

// ── The resolver seam itself (`resolve_agent_launch` / `override_layer`) ──
//
// ADR 0068: `list_agent_definition_reports` (Task 2) calls THIS function, so the
// `source` values are the modal's contract, not a debug extra. They are
// asserted here against `AgentDefinition` fixtures — no disk, no `HOME` —
// because the command holds definitions discovery handed it and must be able
// to feed them straight in.

/// A `scout` definition with the given frontmatter fields.
fn def_with(
    model: Option<&str>,
    thinking: Option<&str>,
    tools: Option<&[&str]>,
) -> AgentDefinition {
    AgentDefinition {
        name: "scout".to_string(),
        description: "Fast recon.".to_string(),
        model: model.map(str::to_string),
        thinking: thinking.map(str::to_string),
        tools: tools.map(|t| t.iter().map(|s| s.to_string()).collect()),
        permission: None,
        frontmatter_notes: Vec::new(),
        system_prompt: "You are a scout.".to_string(),
        scope: fulcrum_harness_coding::agents::AgentScope::Space,
        path: "/tmp/scout.md".to_string(),
        shadowed: Vec::new(),
    }
}

/// The packaged override map carrying one entry for `scout`.
fn overrides_with(
    entry: AgentOverrideFields,
) -> std::collections::HashMap<String, AgentOverrideFields> {
    std::collections::HashMap::from([("scout".to_string(), entry)])
}

/// `override_layer` keeps "no file", "no entry" and "entry present" as
/// THREE distinguishable states (a caller cannot collapse them): a `None`
/// map is a layer that cannot speak, exactly like an absent name — and
/// both are different from a present entry.
#[test]
fn override_layer_keeps_no_file_and_no_entry_and_an_entry_apart() {
    // (a) no settings file at all.
    assert!(
        override_layer(None, "scout").global.is_none(),
        "`config_dir: None` is a layer that cannot speak"
    );
    // (b) a file with no entry for the name.
    let empty = std::collections::HashMap::new();
    assert!(override_layer(Some(&empty), "scout").global.is_none());
    // (c) an entry, found CASE-INSENSITIVELY (ADR 0023's scan, moved out of
    // the `model` arm because it now has to find the entry ONCE for three
    // fields), and the STORED KEY is not rewritten.
    let overrides = overrides_with(AgentOverrideFields {
        model: Some("fake/m1".to_string()),
        thinking: None,
        tools: None,
    });
    let layer = override_layer(Some(&overrides), "ScOuT");
    assert_eq!(
        layer.global,
        Some(&AgentOverrideFields {
            model: Some("fake/m1".to_string()),
            thinking: None,
            tools: None,
        }),
        "the entry is returned verbatim for a differently-cased name"
    );
    assert_eq!(
        overrides.keys().collect::<Vec<_>>(),
        vec!["scout"],
        "the selector never rewrites the stored key"
    );
}

/// (ADR 0068) `source` per field names the layer that SUPPLIED it:
/// `override` for the store, `file` for the frontmatter, `parent` when
/// nothing below the explicit param spoke.
#[test]
fn resolve_agent_launch_reports_which_layer_supplied_each_field() {
    let catalog = ModelCatalog {
        models: vec![fake_model("m1"), fake_model("m2")],
        default_model: None,
        compaction: CompactionConfig::default(),
    };
    // (a) the override supplies the model, the file supplies the tools.
    let def = def_with(Some("fake/m1"), None, Some(&["read"]));
    let layer = OverrideLayer {
        global: Some(&AgentOverrideFields {
            model: Some("fake/m2".to_string()),
            thinking: None,
            tools: None,
        }),
    };
    let r = resolve_agent_launch(&LaunchConfig::default(), &def, &layer, &catalog, &[], None);
    assert_eq!(r.launch.model, Some("fake/m2".to_string()));
    assert_eq!(r.model_source, OverrideSource::Override);
    assert_eq!(r.launch.tools, Some(vec!["read".to_string()]));
    assert_eq!(r.tools_source, OverrideSource::File);
    // A demoted / absent thinking is NOT reported as the override's, and the
    // file's value never moves into `thinking` — so `thinking_source` is
    // `Parent` here even though `frontmatter_thinking` carries `low`.
    assert_eq!(r.launch.thinking, None);
    assert_eq!(r.thinking_source, OverrideSource::Parent);
    // (b) NOTHING speaks (no layer, no frontmatter values) → every field is
    // `Parent` = "no layer below the explicit param spoke" (ADR 0068 — the
    // modal labels it `Inherits parent`, and a dispatch that passes the
    // param still overrides it).
    let bare = def_with(None, None, None);
    let r = resolve_agent_launch(
        &LaunchConfig::default(),
        &bare,
        &OverrideLayer { global: None },
        &catalog,
        &[],
        None,
    );
    assert_eq!(r.launch.model, None);
    assert_eq!(r.model_source, OverrideSource::Parent);
    assert_eq!(r.thinking_source, OverrideSource::Parent);
    assert_eq!(r.tools_source, OverrideSource::Parent);
}

/// (issue #101, task05a) A whole-tool `deny` in the file's `permission:`
/// block is CARRIED verbatim into `launch.permission` (this half carries and
/// reports; the gate consumption is task05b's), and it DROPS the denied tool
/// from the resolver-narrowed `launch.tools` — the one live effect this half
/// ships, because `subagent_flow.rs` re-advertises `launch.tools` VERBATIM,
/// so a dropped name is never offered to the child. `permission_source`
/// reports `File` exactly because the file spoke.
#[test]
fn a_whole_tool_deny_drops_the_tool_from_the_resolved_launch() {
    use fulcrum_harness_coding::definition_permission::{Action, PermissionBlock, Rules, ToolKey};
    let catalog = ModelCatalog {
        models: vec![fake_model("m1")],
        default_model: None,
        compaction: CompactionConfig::default(),
    };
    let block = PermissionBlock {
        tools: vec![(ToolKey::Bash, Rules::whole_tool(Action::Deny))],
    };
    let mut def = def_with(None, None, Some(&["bash", "read"]));
    def.permission = Some(block.clone());
    let r = resolve_agent_launch(
        &LaunchConfig::default(),
        &def,
        &OverrideLayer { global: None },
        &catalog,
        &[],
        None,
    );
    assert_eq!(
        r.launch.tools,
        Some(vec!["read".to_string()]),
        "the whole-tool deny drops `bash` from the advertised set"
    );
    assert_eq!(
        r.tools_source,
        OverrideSource::File,
        "the surviving list is still the FILE's rung"
    );
    assert_eq!(
        r.launch.permission.as_deref(),
        Some(&block),
        "the block is carried VERBATIM (report, not verdict)"
    );
    assert_eq!(
        r.permission_source,
        OverrideSource::File,
        "the file spoke about permissions"
    );
}

/// (issue #101, the four-KEY class) The four recognised keys that have an
/// advertised `tool_specs()` twin but NO `POLICIED_TOOLS` entry — `ask`,
/// `read_skill`, `web_search`, `fetch_content` — have a whole-tool `deny` that
/// is a CAPABILITY drop and nothing else: `tool_key_name` names them, so the
/// advertisement route drops the name, while `policed_direction` does not, so
/// the gate route never runs. Pinned here in BOTH directions the class lives or
/// dies by.
///
/// * **The drop fires** for each of the four, exactly as it does for the policed
///   seven (the test above pins `bash`).
/// * **The drop is conditional.** With NO `tools:` key there is no list to
///   filter, so the `deny` does NOTHING. This half is asserted here rather than
///   left to the policed keys' tests because for THESE four it is the whole
///   story: the seven policed names still have the gate verdict waiting behind
///   the missing list and can still be refused at row 4, but these four have NO
///   gate verdict at all — so `tools:` absent means the `deny` is a total no-op
///   at BOTH layers, and a reader cannot tell "narrowed" from "silent" anywhere
///   else. See the TWO HONEST LIMITS comment at the drop in `resolve_agent_launch`.
#[test]
fn a_whole_tool_deny_drops_each_unpoliced_key_that_has_an_advertised_twin() {
    use fulcrum_harness_coding::definition_permission::{Action, PermissionBlock, Rules, ToolKey};
    let catalog = ModelCatalog {
        models: vec![fake_model("m1")],
        default_model: None,
        compaction: CompactionConfig::default(),
    };
    // The set difference: `tool_key_name`'s 11 recognised names MINUS
    // `POLICIED_TOOLS`' 7 policed names. Each pair is (the KEY, the advertised
    // TOOL name it maps onto).
    let four: [(ToolKey, &str); 4] = [
        (ToolKey::Ask, "ask"),
        (ToolKey::ReadSkill, "read_skill"),
        (ToolKey::WebSearch, "web_search"),
        (ToolKey::FetchContent, "fetch_content"),
    ];

    // Named per iteration on purpose: assert per key AND name the key in the
    // failure message, so a silent arm cannot hide behind the loop.
    for (key, key_name) in four {
        let block = PermissionBlock {
            tools: vec![(key.clone(), Rules::whole_tool(Action::Deny))],
        };
        let mut def = def_with(None, None, Some(&["bash", key_name]));
        def.permission = Some(block);
        let r = resolve_agent_launch(
            &LaunchConfig::default(),
            &def,
            &OverrideLayer { global: None },
            &catalog,
            &[],
            None,
        );
        assert_eq!(
            r.launch.tools,
            Some(vec!["bash".to_string()]),
            "`{key_name}`: the whole-tool deny drops `{key_name}` from the \
             advertised set and leaves the untouched name alone"
        );

        // The TWO HONEST LIMITS half: no `tools:` key ⇒ no list to filter.
        let mut bare = def_with(None, None, None);
        bare.permission = Some(PermissionBlock {
            tools: vec![(key, Rules::whole_tool(Action::Deny))],
        });
        let r = resolve_agent_launch(
            &LaunchConfig::default(),
            &bare,
            &OverrideLayer { global: None },
            &catalog,
            &[],
            None,
        );
        assert_eq!(
            r.launch.tools, None,
            "`{key_name}`: with `tools:` ABSENT there is no list to filter, so \
             the deny drops nothing — and because `{key_name}` has NO \
             `policed_direction` entry there is no gate verdict behind it \
             either, so the deny is a no-op at BOTH layers (not a narrowing)"
        );
    }
}

/// (issue #101, task05a) A file that does NOT speak about permissions carries
/// `None` and reports `Parent` — and its tool list is untouched by the drop.
#[test]
fn a_definition_without_permission_carries_none_and_reports_parent() {
    let catalog = ModelCatalog {
        models: vec![fake_model("m1")],
        default_model: None,
        compaction: CompactionConfig::default(),
    };
    let def = def_with(None, None, Some(&["bash", "read"]));
    let r = resolve_agent_launch(
        &LaunchConfig::default(),
        &def,
        &OverrideLayer { global: None },
        &catalog,
        &[],
        None,
    );
    assert_eq!(r.launch.permission, None);
    assert_eq!(r.permission_source, OverrideSource::Parent);
    assert_eq!(
        r.launch.tools,
        Some(vec!["bash".to_string(), "read".to_string()]),
        "no block, no drop"
    );
}

/// (issue #101, task05a, the honest limit) Only a WHOLE-TOOL deny acts on the
/// advertised set: a per-pattern ruleset (which announces itself unsupported)
/// changes NOTHING here — no matcher exists to justify dropping a name.
#[test]
fn per_pattern_permission_rules_never_change_the_advertised_tools() {
    use fulcrum_harness_coding::definition_permission::{
        Action, PermissionBlock, Rule, Rules, ToolKey,
    };
    let catalog = ModelCatalog {
        models: vec![fake_model("m1")],
        default_model: None,
        compaction: CompactionConfig::default(),
    };
    let mut def = def_with(None, None, Some(&["bash", "read"]));
    def.permission = Some(PermissionBlock {
        tools: vec![(
            ToolKey::Bash,
            Rules::per_tool(vec![Rule {
                pattern: "rm *".to_string(),
                action: Action::Deny,
            }]),
        )],
    });
    let r = resolve_agent_launch(
        &LaunchConfig::default(),
        &def,
        &OverrideLayer { global: None },
        &catalog,
        &[],
        None,
    );
    assert_eq!(
        r.launch.tools,
        Some(vec!["bash".to_string(), "read".to_string()]),
        "a per-pattern deny is NOT an advertisement filter"
    );
}

/// (issue #101, the narrowing invariant) A deny that removes the LAST
/// advertised name yields `Some(vec![])` = ZERO tools — NEVER `None`.
///
/// This test used to pin the OPPOSITE (`None`), and that pin was the bug:
/// `subagent_flow.rs`'s three-way rule reads `None` as "the parent's list
/// minus the guard", so a definition whose `permission:` denied its OWN
/// entire `tools:` list handed the child the PARENT'S FULL SET — i.e. adding
/// a deny strictly WIDENED the child's tools, the exact inverse of issue
/// #101's invariant ("a definition can make its own agent stricter … it can
/// never grant past it") and of the acceptance item "drop the tool from the
/// child's `enabled_tools` … so the model is never offered a call it can't
/// make" — precisely in the case where the deny is most total.
///
/// `Some(vec![])` is what the downstream actually means by "no tools" (see
/// the drop site's comment for the three-way rule's quotes), so the empty
/// set is the NARROWER and correct outcome on both rungs tested here: the
/// FILE's list, and the explicit `subagent({tools: […]})` param (where
/// "you may only use bash" + "bash is denied" = nothing, which is still
/// narrower than the parent's set and therefore respects narrowing-only).
#[test]
fn a_deny_that_empties_the_advertised_list_yields_zero_tools_not_the_parent_set() {
    use fulcrum_harness_coding::definition_permission::{Action, PermissionBlock, Rules, ToolKey};
    let catalog = ModelCatalog {
        models: vec![fake_model("m1")],
        default_model: None,
        compaction: CompactionConfig::default(),
    };
    let mut def = def_with(None, None, Some(&["bash"]));
    def.permission = Some(PermissionBlock {
        tools: vec![(ToolKey::Bash, Rules::whole_tool(Action::Deny))],
    });
    let r = resolve_agent_launch(
        &LaunchConfig::default(),
        &def,
        &OverrideLayer { global: None },
        &catalog,
        &[],
        None,
    );
    assert_eq!(
        r.launch.tools,
        Some(vec![]),
        "a deny that empties the list is ZERO tools (`Some(vec![])`), NOT `None` — \
         `None` means 'the parent's list minus the guard', so falling back to it \
         would hand the child MORE tools than the same file without the deny"
    );
    assert_eq!(
        r.launch.permission.as_deref(),
        def.permission.as_ref(),
        "the deny is still CARRIED for task05b's gate"
    );
    assert!(
        r.tools_refused.is_none(),
        "the `deny` path is NOT the `enabled_tools` gate — an intentional zero \
         refuses nothing, so the two emptied causes stay distinguishable"
    );
    // The STRONGER form of that pin: a gate that KEEPS the name and a `deny`
    // that then removes it. The list still ends up `Some(vec![])`, and it is
    // still NOT a refusal — the gate had an opinion and it was "yes", so the
    // zero belongs to the `deny` alone. Without this, a refusal that leaked
    // onto the `deny` tail whenever `enabled_tools` was present would pass.
    let r = resolve_agent_launch(
        &LaunchConfig::default(),
        &def,
        &OverrideLayer { global: None },
        &catalog,
        &[],
        Some(&["bash".to_string()]),
    );
    assert_eq!(
        r.launch.tools,
        Some(vec![]),
        "a gate that keeps the name plus a `deny` that drops it is still ZERO tools"
    );
    assert!(
        r.tools_refused.is_none(),
        "and still not a refusal — the gate emptied nothing, the deny did"
    );
    // The EXPLICIT-PARAM rung, handled honestly: `subagent({tools: ["bash"]})`
    // + a file `bash: deny` = nothing left. Zero tools here is the correct
    // consequence of the two statements, and it is NARROWER than the parent's
    // set, so it respects narrowing-only (a file may restrict the explicit
    // list, never widen it).
    let explicit = LaunchConfig {
        tools: Some(vec!["bash".to_string()]),
        ..Default::default()
    };
    let r = resolve_agent_launch(
        &explicit,
        &def,
        &OverrideLayer { global: None },
        &catalog,
        &[],
        None,
    );
    assert_eq!(
        r.launch.tools,
        Some(vec![]),
        "the explicit `tools: [\"bash\"]` param minus a `bash: deny` is ZERO tools, \
         not a fall-through to the parent's set"
    );
}

/// (issue #101, task05a) The `Box` on `LaunchConfig::permission` (a clippy
/// enum-size measure, documented at the field) is TRANSPARENT to serde: the
/// wire JSON is the B1-pinned block spelling, byte-for-byte what an unboxed
/// field would emit. This matters because the repo has NO wire-contract test
/// and task05b + the TS mirror read these spellings — a box that changed the
/// shape (e.g. a `#[serde(with)]` mishap) would silently hand them a
/// different document.
#[test]
fn the_boxed_permission_field_serializes_as_the_plain_block() {
    use fulcrum_harness_coding::definition_permission::{Action, PermissionBlock, Rules, ToolKey};
    let block = PermissionBlock {
        tools: vec![(ToolKey::Edit, Rules::whole_tool(Action::Ask))],
    };
    let boxed = LaunchConfig {
        permission: Some(Box::new(block.clone())),
        ..Default::default()
    };
    let json = serde_json::to_value(&boxed).unwrap();
    assert_eq!(
        json["permission"],
        serde_json::json!({
            "tools": [["edit", { "patterns": [{ "pattern": "*", "action": "ask" }], "whole_tool": true }]]
        }),
        "the box is a Rust spelling, not a wire name: {json}"
    );
    // And it round-trips back through `Deserialize` (the wire is DECODED in
    // production, so a box that only serialized one way would be a lie).
    let text = serde_json::to_string(&boxed).unwrap();
    let back: LaunchConfig = serde_json::from_str(&text).unwrap();
    assert_eq!(back.permission.as_deref(), Some(&block));
    // An ABSENT key decodes to `None` — the wire-additive promise (a frame
    // written before this field exists still parses). `{}` is the whole
    // promise: every `LaunchConfig` field is `Option`, so a frame missing
    // `permission` entirely is a valid `None`.
    let old: LaunchConfig = serde_json::from_str("{}").unwrap();
    assert_eq!(old.permission, None, "an absent key is `None`");
}

/// (the second half of "only the OVERRIDE value may be written into
/// `thinking`") A `:<level>` SUFFIX on the winning model key is not written
/// into `thinking` either — writing it would promote it above the override
/// and the suffix's own documented position in the dispatch's chain. The
/// suffix stays inside the VERBATIM model string, where `subagent_flow.rs`
/// reads it as the MIDDLE rung.
#[test]
fn resolve_agent_launch_never_writes_the_model_key_suffix_into_thinking() {
    let catalog = ModelCatalog {
        models: vec![levelled_model("m3")],
        default_model: None,
        compaction: CompactionConfig::default(),
    };
    // The override speaks about the MODEL only; the file carries no
    // thinking; the key carries a `:low` suffix.
    let def = def_with(None, None, None);
    let layer = OverrideLayer {
        global: Some(&AgentOverrideFields {
            model: Some("fake/m3:low".to_string()),
            thinking: None,
            tools: None,
        }),
    };
    let r = resolve_agent_launch(&LaunchConfig::default(), &def, &layer, &catalog, &[], None);
    assert_eq!(r.launch.model, Some("fake/m3:low".to_string()));
    assert_eq!(
        r.launch.thinking, None,
        "the suffix is a downstream candidate, not `LaunchConfig::thinking`"
    );
    assert_eq!(
        r.thinking_source,
        OverrideSource::Parent,
        "…and not reported as any layer's effective level"
    );
}

/// (ADR 0068, the lie this feature exists to prevent) An override thinking
/// the winning model does NOT advertise is neither written nor REPORTED —
/// `source` must never read `override` for a value the dispatch drops. No
/// `suppressed_thinking` field exists to carry it: the demotion is fully
/// assertable as `thinking == None` + `source != Override`.
#[test]
fn resolve_agent_launch_never_reports_a_demoted_thinking_as_the_override() {
    // `m3` advertises `low`/`high` only; the pinned `xhigh` is dropped
    // downstream, so it must not appear as effective.
    let catalog = ModelCatalog {
        models: vec![levelled_model("m3")],
        default_model: None,
        compaction: CompactionConfig::default(),
    };
    let def = def_with(None, None, None);
    let layer = OverrideLayer {
        global: Some(&AgentOverrideFields {
            model: Some("fake/m3".to_string()),
            thinking: Some("xhigh".to_string()),
            tools: None,
        }),
    };
    let r = resolve_agent_launch(&LaunchConfig::default(), &def, &layer, &catalog, &[], None);
    assert_eq!(r.launch.model, Some("fake/m3".to_string()));
    assert_eq!(r.launch.thinking, None, "the dropped level is not written");
    assert_ne!(
        r.thinking_source,
        OverrideSource::Override,
        "…and never reported as effective"
    );
    assert_eq!(r.thinking_source, OverrideSource::Parent);
}

/// An advertised override thinking DOES win, and it wins over the model
/// key's `:<level>` SUFFIX — asserted by it landing in `LaunchConfig::
/// thinking`, the TOP rung of the dispatch's chain (`launch.thinking` >
/// suffix > `frontmatter_thinking`, `subagent_flow.rs`). The suffix is left
/// in the VERBATIM model string, untouched.
#[test]
fn resolve_agent_launch_an_advertised_override_thinking_outranks_the_key_suffix() {
    let catalog = ModelCatalog {
        models: vec![levelled_model("m3")],
        default_model: None,
        compaction: CompactionConfig::default(),
    };
    let def = def_with(Some("fake/m3:low"), Some("low"), None);
    let layer = OverrideLayer {
        global: Some(&AgentOverrideFields {
            model: Some("fake/m3:low".to_string()),
            thinking: Some("high".to_string()),
            tools: None,
        }),
    };
    let r = resolve_agent_launch(&LaunchConfig::default(), &def, &layer, &catalog, &[], None);
    assert_eq!(
        r.launch.model,
        Some("fake/m3:low".to_string()),
        "the VERBATIM ref is kept (the suffix is a downstream thinking candidate)"
    );
    assert_eq!(
        r.launch.thinking,
        Some("high".to_string()),
        "`launch.thinking` outranks the suffix in the dispatch's chain"
    );
    assert_eq!(r.thinking_source, OverrideSource::Override);
    assert_eq!(
        r.launch.frontmatter_thinking,
        Some("low".to_string()),
        "`frontmatter_thinking` carries ONLY the frontmatter's own value"
    );
}

/// The explicit param's thinking is NEVER filtered (its verbatim semantics
/// belong to the dispatch) and always outranks the override — and the
/// override's model still applies beside it.
#[test]
fn resolve_agent_launch_an_explicit_thinking_beats_the_override_and_is_unfiltered() {
    let catalog = ModelCatalog {
        models: vec![levelled_model("m3")],
        default_model: None,
        compaction: CompactionConfig::default(),
    };
    let def = def_with(None, Some("low"), None);
    let layer = OverrideLayer {
        global: Some(&AgentOverrideFields {
            model: Some("fake/m3".to_string()),
            thinking: Some("high".to_string()),
            tools: None,
        }),
    };
    let launch = LaunchConfig {
        thinking: Some("bogus".to_string()),
        ..Default::default()
    };
    let r = resolve_agent_launch(&launch, &def, &layer, &catalog, &[], None);
    assert_eq!(
        r.launch.thinking,
        Some("bogus".to_string()),
        "an explicit level is passed through unfiltered — the dispatch's own \
         validation owns it, not the resolver"
    );
    assert_eq!(
        r.thinking_source,
        OverrideSource::Parent,
        "ADR 0068's label space has NO word for the explicit param (no modal can \
         observe a live `subagent` call), so a field the explicit param supplied \
         reports `Parent` — which reads, truthfully, as 'nothing BELOW the explicit \
         param spoke'. Task 2's rows pass an EMPTY `LaunchConfig`, so this case \
         never arises on the wire; the pin exists so a future fourth label cannot \
         be invented for it."
    );
    assert_eq!(
        r.model_source,
        OverrideSource::Override,
        "the other fields resolve independently"
    );
}

/// (ADR 0067) `tools: []` speaks not — asserted at the resolver seam too,
/// where the `source` matters: the row must say `file` / `parent`, never
/// `override`, for a stored-but-empty list.
#[test]
fn resolve_agent_launch_an_empty_override_tools_list_reports_the_layer_that_spoke() {
    let catalog = ModelCatalog {
        models: vec![fake_model("m1")],
        default_model: None,
        compaction: CompactionConfig::default(),
    };
    let def = def_with(None, None, Some(&["read"]));
    let layer = OverrideLayer {
        global: Some(&AgentOverrideFields {
            model: None,
            thinking: None,
            tools: Some(Vec::new()),
        }),
    };
    let r = resolve_agent_launch(&LaunchConfig::default(), &def, &layer, &catalog, &[], None);
    assert_eq!(r.launch.tools, Some(vec!["read".to_string()]));
    assert_eq!(
        r.tools_source,
        OverrideSource::File,
        "an empty stored list is ABSENT (ADR 0067) — the file's list runs"
    );
}

/// An EMPTY `agent_name` short-circuits `resolve_launch` BEFORE any layer
/// or resolver is built — the label-only, config-less case returns the
/// `launch` verbatim, so this test pins that return and NOTHING else.
///
/// Delegation to the shared `resolve_agent_launch` is NOT pinned here (an
/// empty name never reaches it, so this body would stay green with the
/// delegation deleted); it is pinned by the cross-module
/// `commands::agents::tests::agent_definition_reports_and_the_dispatch_resolve_the_same_row`,
/// which calls this real `resolve_launch` and compares its row against the
/// modal's. A same-seam test could not catch seam-internal drift, which is
/// why that pin lives where it does.
#[test]
fn resolve_launch_with_an_empty_agent_name_short_circuits() {
    let ctx = build_ctx(vec![fake_model("m1")], None);
    let launch = LaunchConfig {
        system_prompt: Some("explicit".to_string()),
        ..Default::default()
    };
    // The verbatim return is the SHORT-CIRCUIT's doing, not the resolver's.
    let (resolved, resolution, _) = resolve_launch(
        &launch,
        "",
        &ctx.catalog,
        ctx.overrides.as_ref(),
        &ctx.space_cwd,
        &[],
        None,
    );
    assert_eq!(resolved, launch);
    assert_eq!(
        resolution,
        AgentNameResolution::NoName,
        "an empty name is the DELIBERATE config-less case, never a miss"
    );
}

/// (issue #47) The two whitespace edges of the tri-state, both on the
/// `trim()` short-circuit:
///
/// * a WHITESPACE-ONLY name hits the same short-circuit as `""`, so it is
///   `NoName` and NOT a miss — the UI stays silent for a call that never
///   named anyone;
/// * a PADDED real name still matches its definition, so the trim must not
///   turn a genuine `agentName` into a miss (that would flag a working
///   dispatch).
///
/// Neither case duplicates `resolve_launch_case_insensitive_match`, which
/// pins CASE and not whitespace.
#[test]
fn resolve_launch_a_blank_name_is_no_name_and_a_padded_name_is_a_match() {
    let ctx = build_ctx(vec![fake_model("m1")], None);
    // The user-level roots are ISOLATED (the same pattern as
    // `resolve_launch_unknown_agent_name_returns_the_launch_verbatim`): a
    // developer's real `~/.pi/agent/agents/…` must not answer for the
    // whitespace-only case, and the scratch Space below is the ONLY place
    // `scout` is defined.
    let empty_home = fulcrum_harness_core::test_support::ScratchDir::in_env_temp(
        "harness-resolve-launch-home-",
        "blank-name",
    );
    let _lock = fulcrum_harness_core::test_support::env_lock();
    let original = std::env::var_os("HOME");
    let _restore = RestoreHome(original.clone());
    // SAFETY: the `ENV_LOCK` is held for the whole set→assert→restore
    // span (the `env_lock` guard); no other thread mutates HOME
    // concurrently. The lock is held across BOTH cases below.
    unsafe {
        std::env::set_var("HOME", empty_home.path());
    }
    let launch = LaunchConfig {
        system_prompt: Some("explicit".to_string()),
        ..Default::default()
    };

    // 1. whitespace-only → `NoName` (the `trim()` short-circuit).
    let (resolved, resolution, _) = resolve_launch(
        &launch,
        "   ",
        &ctx.catalog,
        ctx.overrides.as_ref(),
        &ctx.space_cwd,
        &[],
        None,
    );
    assert_eq!(resolved, launch, "a blank name is config-less");
    assert_eq!(
        resolution,
        AgentNameResolution::NoName,
        "a whitespace-only name is the DELIBERATE config-less case, never a miss"
    );

    // 2. a padded real name → `Matched`, with the frontmatter applied.
    let agent_file = ctx.space_cwd.join(".agents/agents/scout.md");
    if let Some(parent) = agent_file.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(
        &agent_file,
        "---\nname: scout\ndescription: Fast recon.\nmodel: fake/m1\nthinking: low\ntools: [read]\n---\nYou are a scout.\n",
    )
    .unwrap();
    let bare = LaunchConfig::default();
    let (resolved, resolution, _) = resolve_launch(
        &bare,
        "  scout  ",
        &ctx.catalog,
        ctx.overrides.as_ref(),
        &ctx.space_cwd,
        &[],
        None,
    );
    assert_eq!(
        resolution,
        AgentNameResolution::Matched,
        "the trim must not turn a real name into a miss"
    );
    assert_eq!(resolved.model, Some("fake/m1".to_string()));
    assert_eq!(resolved.tools, Some(vec!["read".to_string()]));
    assert_eq!(resolved.system_prompt, Some("You are a scout.".to_string()));
}

/// #96: the `Ctx` fixture's `space_cwd` must be OWNED, not a bare `PathBuf`.
/// A green run that leaves its dir behind is what exhausted the per-user
/// temp quota; a per-test assertion is the smallest thing that can prove
/// ownership exists AT ALL (the escaped-panic case — a FAILING test whose
/// guard is a plain local — is pinned by task 09's census, per status doc
/// D10, and cannot be claimed from here).
#[test]
fn the_ctx_removes_its_space_cwd_when_it_is_dropped() {
    let ctx = build_ctx(vec![fake_model("m1")], None);
    let captured = ctx.space_cwd.to_path_buf();
    assert!(captured.is_dir(), "build_ctx created the dir");
    drop(ctx);
    assert!(
        !captured.exists(),
        "the fixture owns its scratch dir — {captured:?} is gone with the `Ctx`"
    );
}

// ── (Fulcrum T3) The PACKAGED override layer ───────────────────────────
//
// `resolve_launch` no longer opens `settings.json`: the ADR 0066 map arrives
// packaged on the parameter (the Worker process must not read desktop config —
// the prerequisite for the `fulcrum-harness` crate split). These three pins hold
// the shape of that change: the packaged map DRIVES the resolve, a file on disk
// no longer does, and the "layer that cannot speak" identity survives one level
// up at the seam.

/// A `scout.md` with a frontmatter model + tools, for the cases below.
const SCOUT_FRONTMATTER: &str =
    "---\nname: scout\ndescription: Fast recon.\nmodel: fake/m1\ntools: [bash]\n---\n";

// (Fulcrum T3) The three states of the PACKAGED parameter, ONE TEST EACH:
//
// * `None` — no layer carried at all (an old envelope, or a fixture with no
//   settings) → "a layer that cannot speak" → the frontmatter applies;
// * `Some(empty)` — a live settings layer that says nothing → the SAME
//   frontmatter outcome, reached through a DIFFERENT cause (the cause itself
//   is pinned by [`the_packaged_map_keeps_no_layer_and_an_empty_map_apart`]);
// * `Some(entry)` — the override WINS over the frontmatter.
//
// The first two are output-identical BY DESIGN (`override_layer` collapses
// "no file" and "no entry" into `global: None`) — what must not collapse is
// the parameter's own `Option`, because after the file read is gone that is
// the only thing left that tells the two causes apart.
//
// THREE tests, not one test with three fixtures, because a `World` holds the
// `ENV_LOCK` guard: `write_override_world_with_file` locks it and the `World`
// releases it only at drop, so a second fixture built while the first is still
// bound re-locks a NON-REENTRANT `std::sync::Mutex` and deadlocks the thread
// (`let world = …` shadowing does not drop the previous binding — the old one
// lives to the end of the block). It hangs a `--test-threads=1` run at the
// second fixture and, since every sibling that mutates `HOME` waits on the same
// lock, takes the whole suite with it. One `World` per `#[test]` is the fix
// that cannot regress: the guard is released when the test function returns,
// between tests rather than inside one.

/// State 1 of the packaged parameter: `None` — the layer cannot speak.
#[test]
fn resolve_launch_with_no_packaged_layer_at_all_uses_the_frontmatter() {
    let world = write_override_world_with_file(SCOUT_FRONTMATTER, None);
    let (resolved, resolution, _) = resolve_launch(
        &LaunchConfig::default(),
        "scout",
        &world.catalog,
        None,
        &world.space_cwd,
        &[],
        None,
    );
    assert_eq!(resolution, AgentNameResolution::Matched);
    assert_eq!(
        resolved.model,
        Some("fake/m1".to_string()),
        "no packaged layer → the frontmatter model"
    );
}

/// State 2 of the packaged parameter: `Some(empty)` — a live layer that says
/// nothing. Same outcome as state 1, reached through a different cause.
#[test]
fn resolve_launch_with_an_empty_packaged_map_uses_the_frontmatter() {
    let world = write_override_world_with_file(SCOUT_FRONTMATTER, None);
    let (resolved, resolution, _) = resolve_launch(
        &LaunchConfig::default(),
        "scout",
        &world.catalog,
        Some(&std::collections::HashMap::new()),
        &world.space_cwd,
        &[],
        None,
    );
    assert_eq!(
        resolution,
        AgentNameResolution::Matched,
        "an empty layer is still a MATCHED name — the silence is about the \
         override, not about the definition"
    );
    assert_eq!(
        resolved.model,
        Some("fake/m1".to_string()),
        "an empty packaged map is no override — the frontmatter applies"
    );
}

/// State 3 of the packaged parameter: `Some(entry)` — the override wins, per
/// field (the frontmatter pins `fake/m1` + `bash`, the entry pins `fake/m3` +
/// `read`, and every field of the entry is what lands).
#[test]
fn resolve_launch_with_a_packaged_entry_overrides_the_frontmatter_per_field() {
    let world = write_override_world_with_file(SCOUT_FRONTMATTER, None);
    let packaged = std::collections::HashMap::from([(
        "scout".to_string(),
        AgentOverrideFields {
            model: Some("fake/m3".to_string()),
            thinking: None,
            tools: Some(vec!["read".to_string()]),
        },
    )]);
    let (resolved, _, _) = resolve_launch(
        &LaunchConfig::default(),
        "scout",
        &world.catalog,
        Some(&packaged),
        &world.space_cwd,
        &[],
        None,
    );
    assert_eq!(resolved.model, Some("fake/m3".to_string()));
    assert_eq!(resolved.tools, Some(vec!["read".to_string()]));
}

// (T5/S5b) `resolve_launch_ignores_a_settings_file_holding_a_different_override`
// used to sit here. It moved to `src-tauri/tests/launch_settings_ignored.rs`,
// because its premise is a REAL `settings.json` on disk disagreeing with the
// packaged map, and from inside this crate there is no real file to write (the
// boundary pin bans the name in crate code — see `FIXTURE_DOCUMENT`) and no
// loader to disagree with. On the desktop side the pin got STRONGER: it writes
// the real file, shows `load_settings` reads `fake/m2` out of it, and shows
// `resolve_launch` still returns `fake/m3`.

/// (Fulcrum T3; narrowed by ADR 0122) The seam identity: `None` and
/// `Some(empty)` both resolve to a silent `OverrideLayer`, and they stay
/// DISTINGUISHABLE — as the INPUTS themselves. `None` is the absence of a
/// layer, `Some(empty)` is a live layer that happens to say nothing, and the
/// identity is now pinned on `resolve_launch`'s own `Option` parameter rather
/// than on a synthetic wrapper that no longer exists. That is the one place the
/// ADR 0066 "no file vs no entry" cause still exists once the file is gone, so
/// it is pinned HERE rather than left to the reader of a one-line `map`.
#[test]
fn the_packaged_map_keeps_no_layer_and_an_empty_map_apart() {
    // (a) `None` = no packaged map at all = "a layer that cannot speak".
    assert!(
        override_layer(None, "scout").global.is_none(),
        "`None` = no packaged map at all = the layer cannot speak"
    );
    // (b) `Some(empty)` = a live layer that happens to say nothing.
    let empty = std::collections::HashMap::new();
    assert!(
        override_layer(Some(&empty), "scout").global.is_none(),
        "`Some(empty)` = a live layer that happens to say nothing"
    );
    // (c) The two are still DISTINGUISHABLE AS INPUTS — held side by side, the
    // parameter's own `Option` is the only thing left that tells the ADR 0066
    // causes apart once the file read is gone.
    let no_layer: Option<&std::collections::HashMap<String, AgentOverrideFields>> = None;
    let live_layer: Option<&std::collections::HashMap<String, AgentOverrideFields>> = Some(&empty);
    assert!(no_layer.is_none(), "`None` is the ABSENCE of a layer");
    assert!(live_layer.is_some(), "`Some(&empty)` is a LIVE layer");
    assert_eq!(
        live_layer.map(|map| map.len()),
        Some(0),
        "and its map is the packaged one, verbatim"
    );
    // (d) And the distinction REACHES THE DISPATCH. The definition below pins
    // NO model of its own, so a `model` on either launch could only have come
    // from the override layer — `None` on both is therefore "no override",
    // asserted through the real dispatch entry point and not just the selector.
    const SCOUT_WITHOUT_A_MODEL: &str = "---\nname: scout\ndescription: Fast recon.\n---\n";
    let world = write_override_world_with_file(SCOUT_WITHOUT_A_MODEL, None);
    let (from_no_layer, resolution, _) = resolve_launch(
        &LaunchConfig::default(),
        "scout",
        &world.catalog,
        no_layer,
        &world.space_cwd,
        &[],
        None,
    );
    assert_eq!(resolution, AgentNameResolution::Matched);
    assert!(
        from_no_layer.model.is_none(),
        "`None` reaches the dispatch as no model override"
    );
    let (from_live_layer, resolution, _) = resolve_launch(
        &LaunchConfig::default(),
        "scout",
        &world.catalog,
        live_layer,
        &world.space_cwd,
        &[],
        None,
    );
    assert_eq!(
        resolution,
        AgentNameResolution::Matched,
        "an empty layer is still a MATCHED name — the silence is about the \
         override, not about the definition"
    );
    assert!(
        from_live_layer.model.is_none(),
        "`Some(&empty)` reaches the dispatch as no model override too"
    );
}

/// The same claim for the two dirs `write_override_world` mints. The `home`
/// path is read back from `$HOME` while the `World` still holds the env lock
/// (so this reads `HOME` under the lock, as the `ENV_LOCK` docs require) and
/// the settings path from the `World`'s own `settings_dir` — no accessor API is
/// added for the test, and neither path is guessed, so the assertion cannot be
/// confused by another test's live dir of the same prefix.
#[test]
fn write_override_world_removes_both_of_its_scratch_dirs() {
    let world = write_override_world(
        r#"{ "agentOverrides": { "scout": { "model": "fake/m1" } } }"#,
        "---\nname: scout\ndescription: Fast recon.\nmodel: fake/m1\n---\n",
    );
    let home = std::path::PathBuf::from(
        std::env::var_os("HOME").expect("write_override_world points HOME at its scratch dir"),
    );
    let settings = world.settings_dir.clone();
    assert!(
        home.is_dir() && settings.is_dir(),
        "both fixtures exist while the `World` is alive"
    );
    drop(world);
    assert!(
        !home.exists(),
        "`$HOME`'s scratch dir goes with the `World` — {home:?}"
    );
    assert!(
        !settings.exists(),
        "the settings dir goes with the `World` — {settings:?}"
    );
}

// ── (ADR 0126) `tools:` may narrow TO a host verb ───────────────────────────
//
// `narrow`'s membership set used to be `tool_specs()` ALONE, and host verbs are
// deliberately not in that table (ADR 0102 — the engine owns 19 names, the host
// sends the rest). So a definition that named only host tools narrowed to
// nothing and ADR 0067's emptied-means-ABSENT rule handed the child the
// PARENT'S WHOLE SET: more tools than the author asked for. A host verb named
// beside an engine name was silently dropped, so the child could not use it.
//
// ADR 0102's Amendment named the fix — "must feed `narrow` the composed set" —
// and the gap was pure threading: `AgentLoop::tool_registry()` already held the
// composed set, `SubagentParent` just did not carry it. These tests pin the
// threaded half; `host_tool_names_names_exactly_the_registry_entries_the_table_
// does_not_carry` in `loop/tests/tools_enabled.rs` pins the source of the list.

/// The hand-built catalog every resolver-seam test in this section uses (no
/// disk, no `HOME` — the same shape as
/// `resolve_agent_launch_reports_which_layer_supplied_each_field`).
fn host_narrow_catalog() -> ModelCatalog {
    ModelCatalog {
        models: vec![fake_model("m1")],
        default_model: None,
        compaction: CompactionConfig::default(),
    }
}

/// The host list the tests below stand in for: two verbs the engine's table
/// does not carry (the shape `StartEnv::host_tools` arrives in).
fn two_host_names() -> Vec<String> {
    vec!["get_artifact".to_string(), "list_board".to_string()]
}

/// THE PRIMARY WITNESS (ADR 0126): a frontmatter `tools:` list naming ONLY host
/// tools narrows TO those verbs instead of emptying. Before the threading it
/// emptied, and `(!known.is_empty()).then_some(known)` — untouched, still the
/// rule — reported ABSENT, which `subagent_flow.rs` reads as "the parent's set",
/// i.e. the child got MORE tools than the definition asked for.
#[test]
fn a_tools_list_naming_only_host_tools_narrows_to_the_host_verbs() {
    let catalog = host_narrow_catalog();
    let def = def_with(None, None, Some(&["get_artifact"]));
    let r = resolve_agent_launch(
        &LaunchConfig::default(),
        &def,
        &OverrideLayer { global: None },
        &catalog,
        &two_host_names(),
        None,
    );
    assert_eq!(
        r.launch.tools,
        Some(vec!["get_artifact".to_string()]),
        "the host verb survives the narrowing — the list is a NARROWING, not a widener"
    );
    assert_eq!(
        r.tools_source,
        OverrideSource::File,
        "and it still reports the rung that supplied it (ADR 0068)"
    );
}

/// A host verb named ALONGSIDE an engine name survives too, and the input order
/// is preserved (`narrow` FILTERS, it does not sort or regroup). This is the
/// half the accepted gap got backwards: the child used to be unable to use the
/// host verb at all, because its `enabled_tools` did not name it.
#[test]
fn a_host_tool_named_beside_an_engine_name_survives_the_narrowing() {
    let catalog = host_narrow_catalog();
    let def = def_with(None, None, Some(&["read", "get_artifact"]));
    let r = resolve_agent_launch(
        &LaunchConfig::default(),
        &def,
        &OverrideLayer { global: None },
        &catalog,
        &two_host_names(),
        None,
    );
    assert_eq!(
        r.launch.tools,
        Some(vec!["read".to_string(), "get_artifact".to_string()]),
        "both survive, IN INPUT ORDER"
    );
    assert_eq!(r.tools_source, OverrideSource::File);
}

/// THE ADR 0067 PIN — the most important test in this section. A list of names
/// found in NEITHER table still empties, and emptied still means ABSENT, so the
/// fix did not convert a typo into a zero-tool child. `narrow` grew a second
/// membership table; it did not grow the courage to hand out an empty allowlist.
#[test]
fn a_list_of_names_in_neither_table_still_widens() {
    let catalog = host_narrow_catalog();
    let def = def_with(None, None, Some(&["bogus_tool"]));
    let r = resolve_agent_launch(
        &LaunchConfig::default(),
        &def,
        &OverrideLayer { global: None },
        &catalog,
        &two_host_names(),
        None,
    );
    assert_eq!(
        r.launch.tools, None,
        "a name in neither table empties the list, and an emptied list is ABSENT — \
         the typo defence is unchanged: a typo must never zero out a child"
    );
    assert_eq!(
        r.tools_source,
        OverrideSource::Parent,
        "and no layer claims to have supplied a list that does not exist"
    );
}

/// The `subagent` / `list_agents` strip stays FIRST and UNCONDITIONAL: it is a
/// guard, not a filter, and it may not depend on what the host list happens to
/// name. A host spec can never legally carry either name (`host_entries` drops
/// an engine-owned name at compose time) — but the strip must not have to know
/// that to hold.
#[test]
fn subagent_and_list_agents_are_stripped_even_when_the_host_list_names_them() {
    let catalog = host_narrow_catalog();
    let def = def_with(None, None, Some(&["subagent", "read"]));
    let r = resolve_agent_launch(
        &LaunchConfig::default(),
        &def,
        &OverrideLayer { global: None },
        &catalog,
        &["subagent".to_string()],
        None,
    );
    assert_eq!(
        r.launch.tools,
        Some(vec!["read".to_string()]),
        "a delegation route is grantable from NEITHER table"
    );
}

/// The `OverrideSource::Override` rung (`settings.json`'s `agentOverrides`)
/// narrows against the SAME composed membership set as the file rung — one
/// `narrow` closure, both call sites already close over it, so there is no way
/// for the two rungs to disagree about what a host name means.
#[test]
fn an_override_list_naming_host_tools_narrows_and_reports_the_override_layer() {
    let catalog = host_narrow_catalog();
    // The file speaks too, so a fall-through to the file would be visible: it
    // would yield `["read"]` and report `File`.
    let def = def_with(None, None, Some(&["read"]));
    let layer = OverrideLayer {
        global: Some(&AgentOverrideFields {
            model: None,
            thinking: None,
            tools: Some(vec!["get_artifact".to_string(), "no-such-tool".to_string()]),
        }),
    };
    let r = resolve_agent_launch(
        &LaunchConfig::default(),
        &def,
        &layer,
        &catalog,
        &two_host_names(),
        None,
    );
    assert_eq!(
        r.launch.tools,
        Some(vec!["get_artifact".to_string()]),
        "the host verb survives on the override rung and the unknown name still drops"
    );
    assert_eq!(
        r.tools_source,
        OverrideSource::Override,
        "…and the override rung is the one that supplied it"
    );
}

/// The DISK path — the one `resolve_launch` (the dispatch) actually takes: the
/// host names must reach `narrow` through `resolve_launch`'s own parameter, not
/// only through the modal's direct `resolve_agent_launch` call. Modelled on
/// `resolve_launch_unknown_tool_names_are_dropped`.
#[test]
fn resolve_launch_threads_the_host_names_to_the_narrowing() {
    let ctx = build_ctx(vec![fake_model("m1")], None);
    let agent_file = ctx.space_cwd.join(".agents/agents/scout.md");
    if let Some(parent) = agent_file.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(
        &agent_file,
        "---\nname: scout\ndescription: Fast recon.\ntools: [get_artifact]\n---\n",
    )
    .unwrap();
    let (resolved, resolution, _) = resolve_launch(
        &LaunchConfig::default(),
        "scout",
        &ctx.catalog,
        ctx.overrides.as_ref(),
        &ctx.space_cwd,
        &two_host_names(),
        None,
    );
    assert_eq!(resolution, AgentNameResolution::Matched);
    assert_eq!(
        resolved.tools,
        Some(vec!["get_artifact".to_string()]),
        "the host name the caller passed as a host tool survives the dispatch path"
    );
    // And the same file with NO host surface is exactly the old behaviour: the
    // name is unknown here, the list empties, ABSENT widens. `&[]` is the honest
    // "this session has no host tools" value, not a placeholder.
    let (without_hosts, _, _) = resolve_launch(
        &LaunchConfig::default(),
        "scout",
        &ctx.catalog,
        ctx.overrides.as_ref(),
        &ctx.space_cwd,
        &[],
        None,
    );
    assert_eq!(
        without_hosts.tools, None,
        "a session with no host tools narrows exactly as it did before"
    );
}

// ── The `enabled_tools` gate on `narrow` (ADR 0084, ADR 0068) ────────────────
//
// The parent's `enabled_tools` is the app's Settings allowlist, and the engine
// already held it at the resolver's call site (`SubagentParent::enabled_tools`,
// fed from `AgentLoop::enabled_tools()`) without consulting it. A definition
// that named a disabled verb therefore asked the child to run a tool the user
// had switched OFF, and the child only found out at call time. `narrow_gated`
// intersects the surviving list with the gate — one rule, both gated rungs.
//
// THE DISTINCTION THESE TESTS EXIST TO KEEP: a list emptied by MEMBERSHIP is
// `None` (ADR 0067's typo defence — an absent list means "the parent's set"),
// and a list emptied by the GATE is `Some(vec![])` (zero tools). The second one
// may never be `None`, because `subagent_flow.rs`'s `None` arm hands the child
// the PARENT'S list minus the guard: there, adding a restriction would have
// granted tools — the exact inversion issue #101's invariant forbids. Every
// refusal test below therefore asserts the resolved `tools` VALUE and not only
// the refusal.

/// The catalog the gate tests use (no disk, no `HOME` — the same shape as
/// `host_narrow_catalog`).
fn gate_catalog() -> ModelCatalog {
    ModelCatalog {
        models: vec![fake_model("m1")],
        default_model: None,
        compaction: CompactionConfig::default(),
    }
}

/// A gate that drops EVERY name the file asked for refuses, by name, and the
/// emptied list SPEAKS with zero tools.
#[test]
fn a_gate_that_drops_every_name_the_file_asked_for_refuses_naming_them() {
    let catalog = gate_catalog();
    let def = def_with(None, None, Some(&["read", "bash"]));
    let r = resolve_agent_launch(
        &LaunchConfig::default(),
        &def,
        &OverrideLayer { global: None },
        &catalog,
        &[],
        Some(&["write".to_string()]),
    );
    let refusal = r
        .tools_refused
        .expect("a list the gate emptied must REFUSE, not silently run zero-tool");
    assert_eq!(
        refusal.dropped,
        vec!["read".to_string(), "bash".to_string()],
        "the refusal names every verb it dropped, in input order"
    );
    assert_eq!(refusal.source, OverrideSource::File);
    assert_eq!(
        r.launch.tools,
        Some(Vec::new()),
        "the gate-emptied rung SPEAKS with ZERO tools — `None` would fall through \
         to the parent's set, i.e. the restriction would have GRANTED tools"
    );
    assert_eq!(
        r.tools_source,
        OverrideSource::File,
        "and the file rung is still the one that supplied the list"
    );
}

/// A gate that keeps SOME names drops the rest and says nothing — a partial
/// narrowing is not a refusal.
#[test]
fn a_gate_that_keeps_some_names_drops_the_rest_and_never_refuses() {
    let catalog = gate_catalog();
    let def = def_with(None, None, Some(&["read", "bash"]));
    let r = resolve_agent_launch(
        &LaunchConfig::default(),
        &def,
        &OverrideLayer { global: None },
        &catalog,
        &[],
        Some(&["read".to_string()]),
    );
    assert_eq!(
        r.launch.tools,
        Some(vec!["read".to_string()]),
        "the surviving verb is kept, in input order"
    );
    assert!(
        r.tools_refused.is_none(),
        "a narrowing that leaves a tool standing is not a refusal, got {:?}",
        r.tools_refused.as_ref().map(|f| &f.dropped)
    );
}

/// The gate is on the RESOLVER, not on one rung: the `Override` rung
/// (`settings.json`'s `agentOverrides`) is gated exactly like the file.
#[test]
fn the_gate_applies_to_the_override_rung_too() {
    let catalog = gate_catalog();
    // The file speaks a DIFFERENT verb, so a fall-through would be visible as
    // `["read"]` + `File` instead of a zero-tool `Override` refusal.
    let def = def_with(None, None, Some(&["read"]));
    let layer = OverrideLayer {
        global: Some(&AgentOverrideFields {
            model: None,
            thinking: None,
            tools: Some(vec!["bash".to_string()]),
        }),
    };
    let r = resolve_agent_launch(
        &LaunchConfig::default(),
        &def,
        &layer,
        &catalog,
        &[],
        Some(&["read".to_string()]),
    );
    let refusal = r
        .tools_refused
        .expect("the override rung is gated too (ADR 0068: one rule, both legs)");
    assert_eq!(refusal.dropped, vec!["bash".to_string()]);
    assert_eq!(refusal.source, OverrideSource::Override);
    assert_eq!(
        r.launch.tools,
        Some(Vec::new()),
        "the emptied override rung SPEAKS with zero tools — it must not fall \
         through to the file rung's list"
    );
    assert_eq!(r.tools_source, OverrideSource::Override);
}

/// THE TEST THAT MAKES THE ADR 0084 INVERSION UNSHIPPABLE. The Override rung is
/// emptied by the gate and the File rung below it supplies a name the gate
/// KEEPS. If the gate returned `None` for its emptied list, `first_speaking`
/// would fall through and the File rung would hand the child `["read"]` — the
/// restriction would have GRANTED a tool. The Override rung speaks, with zero.
#[test]
fn an_override_emptied_by_the_gate_does_not_fall_through_to_the_file_rung() {
    let catalog = gate_catalog();
    let def = def_with(None, None, Some(&["read"]));
    let layer = OverrideLayer {
        global: Some(&AgentOverrideFields {
            model: None,
            thinking: None,
            tools: Some(vec!["bash".to_string()]),
        }),
    };
    let r = resolve_agent_launch(
        &LaunchConfig::default(),
        &def,
        &layer,
        &catalog,
        &[],
        Some(&["read".to_string()]),
    );
    assert_eq!(
        r.tools_source,
        OverrideSource::Override,
        "the Override rung is ABOVE the File rung, so it is the one that speaks \
         — even when what it has to say is nothing"
    );
    assert_eq!(
        r.launch.tools,
        Some(Vec::new()),
        "ZERO tools, not the file's `read`: a gate that empties the winning rung \
         must not let a lower rung back in"
    );
    let refusal = r
        .tools_refused
        .expect("the refusal belongs to the rung that spoke");
    assert_eq!(refusal.source, OverrideSource::Override);
    assert_eq!(refusal.dropped, vec!["bash".to_string()]);
}

/// The explicit `subagent` param is ADR 0067's verbatim rung and is NEVER
/// gated — it is the caller's current intent, not a stored allowlist.
#[test]
fn the_explicit_param_is_never_gated() {
    let catalog = gate_catalog();
    let def = def_with(None, None, None);
    let explicit = LaunchConfig {
        tools: Some(vec!["bash".to_string()]),
        ..Default::default()
    };
    let r = resolve_agent_launch(
        &explicit,
        &def,
        &OverrideLayer { global: None },
        &catalog,
        &[],
        Some(&["read".to_string()]),
    );
    assert_eq!(
        r.launch.tools,
        Some(vec!["bash".to_string()]),
        "the explicit param survives a gate that does not name it, verbatim"
    );
    assert!(
        r.tools_refused.is_none(),
        "the Parent rung cannot refuse — it is never gated"
    );
}

/// `[]` = ALL is the harness convention, so an EMPTY `enabled_tools` is "no
/// opinion" and must not refuse anything.
#[test]
fn an_empty_enabled_tools_list_is_no_opinion_and_never_refuses() {
    let catalog = gate_catalog();
    let def = def_with(None, None, Some(&["read"]));
    let r = resolve_agent_launch(
        &LaunchConfig::default(),
        &def,
        &OverrideLayer { global: None },
        &catalog,
        &[],
        Some(&[][..]),
    );
    assert_eq!(
        r.launch.tools,
        Some(vec!["read".to_string()]),
        "an empty gate narrows nothing — `[]` means ALL enabled"
    );
    assert!(
        r.tools_refused.is_none(),
        "an empty gate has no opinion, so it refuses nothing"
    );
}

/// A list of names in NEITHER membership table empties at MEMBERSHIP, before
/// the gate ever runs — so it stays ABSENT and refuses nothing. ADR 0067's typo
/// defence survives the new gate, and the two emptied CAUSES stay distinguishable
/// (`None` here vs `Some(vec![])` in the gate tests above).
#[test]
fn a_gate_never_turns_a_typo_list_into_a_refusal() {
    let catalog = gate_catalog();
    let def = def_with(None, None, Some(&["no_such_tool"]));
    let r = resolve_agent_launch(
        &LaunchConfig::default(),
        &def,
        &OverrideLayer { global: None },
        &catalog,
        &[],
        Some(&["read".to_string()]),
    );
    assert_eq!(
        r.launch.tools, None,
        "membership empties first, so the rung stays ABSENT and the child falls \
         through to the parent's set (ADR 0067)"
    );
    assert!(
        r.tools_refused.is_none(),
        "a typo is not a disabled tool — refusing here would blame Settings for \
         a name that never existed"
    );
    assert_eq!(r.tools_source, OverrideSource::Parent);
}

/// The recursion guard runs BEFORE the gate: `subagent` is stripped first and
/// unconditionally, so a file naming only `subagent` empties at membership and
/// never reaches the gate at all.
#[test]
fn the_gate_runs_after_the_recursion_guard() {
    let catalog = gate_catalog();
    let def = def_with(None, None, Some(&["subagent"]));
    let r = resolve_agent_launch(
        &LaunchConfig::default(),
        &def,
        &OverrideLayer { global: None },
        &catalog,
        &[],
        Some(&["read".to_string()]),
    );
    assert_eq!(
        r.launch.tools, None,
        "the guard empties the list before the gate is consulted"
    );
    assert!(
        r.tools_refused.is_none(),
        "the guard is not a capability filter — it refuses nothing"
    );
}
