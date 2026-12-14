use std::path::PathBuf;

use serde_json::Value;
use tokio_util::sync::CancellationToken;

pub use fulcrum_harness_core::core_types::{ContentBlock, ImageRef, ToolEventSink, ToolResult};

/// The execution context for a tool call: the session's `cwd` (the base of
/// the path-param tools' sandbox), the boundary / policy the executor
/// enforces (ADR 0030), and the cancellation token wired to the tool's
/// AbortSignal.
#[derive(Clone)]
pub struct ToolCtx {
    /// The session's `cwd` — the sandbox boundary.
    pub cwd: PathBuf,
    /// Cancelled when the tool's AbortSignal fires (kills the `bash` child).
    pub cancel: CancellationToken,
    /// The skill roots the `list_skills` / `read_skill` tools resolve
    /// against. `None` (the harness's value) → `discover_skills(Some(cwd))`,
    /// the SAME call the prompt builder makes, so both seams start from the
    /// SAME discovered set. They then filter it DIFFERENTLY, on purpose
    /// (ADR 0036): the ADVERTISED catalog — the `<skills>` prompt section and
    /// `list_skills` — is the `model_visible` subset, while `read_skill`
    /// RESOLVES against the FULL set so it can tell a model-hidden name from
    /// an unknown one and REFUSE it.
    ///
    /// WHAT the seam guarantees is therefore a claim about ONE INSTANT: read at
    /// the same moment, the two catalogs are the same SET — same roots, same
    /// `model_visible()` predicate (`read_skill` resolving the wider set is the
    /// deliberate exception, and it refuses per hit). They are NOT promised to
    /// agree ACROSS time: the `<skills>` section is FROZEN at the transcript's
    /// seq-0 prompt while BOTH skill tools re-discover on EVERY call, so a
    /// session born before a flag flip — or before a skill appeared on disk —
    /// already speaks the tools' live set while its own prompt still carries the
    /// old one. ADR 0036's frozen-vs-live bullet owns that divergence and states
    /// it as accepted; do not restate it here as agreement.
    ///
    /// `Some` pins EXPLICIT roots — the test seam (a
    /// test must never read the real `~/.agents/skills`), mirroring
    /// `skills::discover_in_roots`.
    pub skill_roots: Option<Vec<(PathBuf, crate::skills::SkillScope)>>,
    /// (ADR 0030) The read boundary (frozen at session start; `vec![cwd]` in
    /// tests — hermeticity: NEVER call `boundary::read_roots` here, it reads
    /// `$HOME`).
    pub boundary: Vec<PathBuf>,
    /// (ADR 0030) The policy in force for this call.
    pub file_policy: crate::policy::FilePolicy,
    /// (ADR 0030) The write deny-list (`boundary::protected_dirs()`, frozen
    /// at session start; `vec![]` in tests). Since the permissions spec's
    /// round-3 correction this is the write GUARD-MEMBERSHIP list (the four
    /// agent-definition dirs) — a membership set, NOT a rule set: the guard
    /// hit is an ASK, and this list's only unconditional power left in the
    /// executors is the WORDING of a rule-driven deny.
    pub protected: Vec<PathBuf>,
    /// (T03) The rule list IN FORCE for this call: the concatenated
    /// `default_rules()` FIRST, then the user rules — the CONCATENATION
    /// CONTRACT of [`crate::policy::default_rules`], frozen defaults +
    /// the per-turn user half (ADR 0030 Deviation 4). Every consumer — the
    /// gate's twin in the executors — hands this SAME list to
    /// [`crate::policy::rule_for`], never a partial one, so the gate
    /// and the executor cannot decide differently about one access.
    ///
    /// Hermetic in tests: an EMPTY list means no rules at all — exactly the
    /// semantics `rule_for(&[], …) == None`, i.e. "no rule speaks to this
    /// access", which is the absence of a verdict and never a verdict. With
    /// `default_rules()` EMPTY (the round-3 correction) an empty list is also
    /// what a real session carries until the user writes a rule, so the test
    /// value and the production default agree.
    pub rules: Vec<crate::policy::AccessRule>,
    /// (T03) The home dir `rule_for` expands a leading `~` against — the
    /// crate's `skills::home_dir()` chain, exactly what
    /// `default_rules()`/`protected_dirs()` go through.
    ///
    /// `None` = NO home: `rule_for`'s `expand_rule_path` expands nothing
    /// against `None`, so a `~`-named rule matches NOTHING — a `~` rule is a
    /// SILENT no-op (never wider than the rules actually present). With a
    /// real home the SAME rule matches and decides, and — appended after the
    /// defaults — beats a rule it ties with. The consequence is pinned by
    /// `a_tilde_rule_with_home_none_matches_nothing_and_with_a_real_home_matches_and_decides`.
    ///
    /// `None` is what every direct `ToolCtx` construction in the test
    /// fixtures passes (HERMETIC: the same rule that keeps `boundary` and
    /// `protected` from reading `$HOME` here); only the harness's production
    /// build carries the session's real home.
    pub home: Option<std::path::PathBuf>,
    /// The web tools' configuration for this turn (Task 1). Read once per turn
    /// from `settings.json` + the environment — NOT re-read per call, so a
    /// key added mid-turn lands next turn. `WebConfig::default()` in tests
    /// (HERMETIC: never read `$HOME` here — the same rule as `boundary`).
    pub web: fulcrum_harness_web::config::WebConfig,
    /// Render requester for escalated headless webview fetches (Task 7).
    pub render_requester: Option<std::sync::Arc<dyn fulcrum_harness_web::RenderRequester>>,
    /// (B1) The stream this tool call reports LIVE partial progress to — a
    /// `None` handle (every direct fixture) is a silent no-op. `Arc` so the
    /// derived `Clone` SHARES the sink: the codemode bridge clones the ctx it
    /// was given and the clone must keep streaming.
    pub event_sink: Option<std::sync::Arc<dyn ToolEventSink>>,
}

impl ToolCtx {
    /// (B1) Report one live `tool_execution_update` for THIS call (the
    /// codemode bridge's per-nested-call streaming). No-ops when the ctx
    /// carries no sink (every test fixture). `tool_call_id` is the id the
    /// caller owns — per the frozen contract the bridge passes the PARENT
    /// codemode call's id, the SAME id the normalized `tool_call_update` row
    /// addresses (a nested `<parentCallId>/<n>` id would mint a stray
    /// top-level row — the hazard `normalize.rs` documents at its
    /// `TurnState::announced_tool_calls` field).
    pub fn emit_tool_execution_update(
        &self,
        tool_call_id: impl Into<String>,
        tool_name: impl Into<String>,
        args: Value,
        partial_result: Value,
    ) {
        // `if let`, not `.map(..)`: a unit-returning `map` is
        // `clippy::option_map_unit_fn` and this repo gates on zero clippy
        // warnings. The plan's `map(..)` spelling was cosmetic — the `None`
        // no-op (every harness-free fixture) is identical either way.
        if let Some(sink) = self.event_sink.as_ref() {
            sink.emit_tool_execution_update(
                tool_call_id.into(),
                tool_name.into(),
                args,
                partial_result,
            );
        }
    }
}
