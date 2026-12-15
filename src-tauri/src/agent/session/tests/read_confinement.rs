//! The per-TENANT read confinement Chat relies on (ADR 0135).
//!
//! Chat's whole security story is one clause of one engine function: the
//! tenant starts with `FilePolicy { reads: Sandboxed, .. }` and the engine's
//! `decision_for` refuses a beyond-boundary path access. This file pins that
//! clause DIRECTLY at the engine symbols (both `pub` and reachable from here:
//! `crate::agent::policy::decision_for` and `crate::agent::boundary::read_roots`),
//! and it states the guarantee's REAL extent rather than overselling it.
//!
//! THE EXTENT, PLAINLY. `read_roots(cwd)` is the canonical `cwd` PLUS the
//! skill and agent discovery roots — `~/.agents/skills`, `~/.pi/agent/skills`,
//! `~/.agents/agents`, `~/.pi/agent/agents`, and every ancestor level's
//! `.agents/skills` / `.pi/skills` / `.agents/agents` / `.pi/agents` up to the
//! git root. There is NO engine field for that root set: it is computed inside
//! the crate from the session's `space_cwd` alone. So Chat's `read` is confined
//! to the chat workspace AND THE AGENT'S OWN SKILL/AGENT DEFINITION
//! DIRECTORIES. That is the agent's configuration, not the user's data, and it
//! is an acceptable boundary — but it is NOT "nothing but the chat folder", and
//! ADR 0135 must not promise "reads cannot leave the chat folder". Tightening
//! it further needs an engine release.
//!
//! The read/write asymmetry is deliberate and load-bearing for the same
//! sentence: `write_roots(cwd)` is the canonical `cwd` ONLY, so a `write`
//! cannot follow a `read` out of the workspace.
//!
//! WHY A CHILD FILE AND NOT the inline `tests/mod.rs` region: that file is
//! ledgered at 3286 code lines with ZERO slack, so these pins do
//! not fit inline. `scripts/check-file-size.sh` counts a whole file including
//! its inline `#[cfg(test)]` region, so the only way to land them without a
//! ledger `--update` is ADR 0113's shape — a mirror child beside the `mod`
//! declaration (`file_policy.rs` and `parent_link.rs` are the siblings this
//! file copies).

use std::ffi::OsString;
use std::path::PathBuf;

use crate::agent::boundary::{executor_roots, read_roots, write_roots};
use crate::agent::policy::{decision_for, AccessPolicy, Decision, PolicedTool, RuleDecision};
use crate::test_support::ScratchDir;

/// Restores `HOME` on scope exit (even when an assertion panics mid-test):
/// `Some(v)` → set, `None` → remove. The same guard `commands/agents.rs`'s
/// tests carry, because the same hazard applies: `read_roots` reaches the
/// discovery roots through `skills::home_dir()` (`HOME` → else `USERPROFILE`),
/// and an unpinned `HOME` makes this test read the DEVELOPER's real
/// `~/.agents/skills` — a host-dependent set, which is exactly what a pin must
/// not depend on.
struct RestoreHome(Option<OsString>);

impl Drop for RestoreHome {
    fn drop(&mut self) {
        match self.0.take() {
            // SAFETY: the `env_lock` guard is still held at drop time (this
            // guard is declared after it and outlives it in reverse order); no
            // other thread mutates `HOME` concurrently.
            Some(v) => unsafe {
                std::env::set_var("HOME", v);
            },
            // SAFETY: as above.
            None => unsafe {
                std::env::remove_var("HOME");
            },
        }
    }
}

/// The posture select, over the matrix that matters for `reads`.
///
/// `beyond` is "the resolved path is outside EVERY root of the direction's
/// boundary" and `trusted` is the Space's trust flag; `PolicedTool::Path` is
/// every path-taking tool (`read` / `find` / `grep` / `ls` / `write` / `edit`).
/// The two `Sandboxed` in-boundary rows are what lets a Chat session read its
/// own workspace at all; the two `Sandboxed` beyond rows are the refusal Chat
/// is buying — a `Deny`, which the harness turns into a tool-result error and
/// NEVER a prompt, and which `trusted` cannot widen (the engine's own comment
/// on that arm says `trusted` "is deliberately unread in this arm").
///
/// The last two rows are the posture Chat REPLACES: with the shipped all-`Allow`
/// default the same beyond-boundary read is a silent `Allow`, which is precisely
/// the hole the tenant's `reads: Sandboxed` closes.
#[test]
fn sandboxed_reads_allow_in_boundary_and_deny_beyond() {
    for trusted in [false, true] {
        // In-boundary: every policy allows — the policy decides ONLY the
        // beyond-boundary case, so `Sandboxed` costs a Chat session nothing
        // inside its own workspace.
        assert_eq!(
            decision_for(AccessPolicy::Sandboxed, false, trusted, PolicedTool::Path),
            Decision::Allow,
            "a Sandboxed read INSIDE the boundary must work (trusted={trusted})"
        );
        // Beyond it: refused, unconditionally.
        assert_eq!(
            decision_for(AccessPolicy::Sandboxed, true, trusted, PolicedTool::Path),
            Decision::Deny,
            "a Sandboxed read BEYOND the boundary is a Deny, never a prompt \
             and never widened by trust (trusted={trusted})"
        );
        // What Chat is replacing: the derived default answers `Allow` to the
        // SAME access.
        assert_eq!(
            decision_for(AccessPolicy::Allow, true, trusted, PolicedTool::Path),
            Decision::Allow,
            "the all-`Allow` default lets the same beyond-boundary read through \
             — this is the gap the tenant's policy closes (trusted={trusted})"
        );
    }
}

/// The boundary's REAL extent, pinned at the engine symbol rather than in prose.
///
/// `roots[0]` is the canonical `cwd` (the relative-path join base) and the set
/// is LONGER than one entry: the extra roots are the skill / agent discovery
/// dirs. Which ones is host-dependent (they only appear if they exist — a root
/// that fails to canonicalize is dropped), which is why this asserts the SHAPE
/// and the presence of one discovery root it creates, never a count or a
/// unix-shaped path. On this Windows host the discovery roots sit under
/// `C:\Users\<user>\…`; the `HOME` pin below makes the fixture's own scratch
/// dirs the ones under test so the assertion does not read the developer's
/// configuration.
///
/// THIS IS WHY ADR 0135 CANNOT PROMISE "reads cannot leave the chat folder":
/// the engine computes the read roots from `space_cwd` alone and there is no
/// field to narrow them. See this file's module docs for the full statement.
#[test]
fn the_read_boundary_includes_the_skill_and_agent_discovery_roots() {
    // Serialize against every other `HOME`-mutating test (the harness runs
    // module tests concurrently; a sibling flipping `HOME` mid-call would
    // change which roots exist).
    let _lock = crate::test_support::env_lock();
    let original = std::env::var_os("HOME");
    let _restore = RestoreHome(original.clone());
    let home = ScratchDir::in_env_temp("read-conf-home-", "home");
    // ONE user-level discovery root, created so it survives `push_roots`'
    // strict canonicalization (a missing dir is dropped from the boundary).
    let skill_root = home.join(".agents/skills");
    std::fs::create_dir_all(&skill_root).expect("the scratch skill discovery root");
    // SAFETY: the `env_lock` guard is held for the whole set→assert→restore
    // span; no other thread mutates `HOME` concurrently.
    unsafe {
        std::env::set_var("HOME", home.path());
    }

    let cwd = ScratchDir::in_env_temp("read-conf-cwd-", "space");
    let canonical_cwd = cwd.canonicalize().expect("the scratch cwd canonicalizes");

    let roots = read_roots(cwd.path());

    assert_eq!(
        roots.first().map(PathBuf::as_path),
        Some(canonical_cwd.as_path()),
        "`roots[0]` is the canonical cwd — it is the relative-path join base"
    );
    assert!(
        roots.len() > 1,
        "the read boundary is LONGER than the workspace: {roots:?}"
    );
    assert!(
        roots
            .iter()
            .any(|r| r == &skill_root.canonicalize().unwrap()),
        "the agent's skill discovery dir is INSIDE the read boundary, which is \
         why the guarantee is 'the workspace plus the agent's own configuration' \
         and not 'the chat folder': {roots:?}"
    );

    // The asymmetry, executed rather than asserted in prose: the WRITE boundary
    // is the canonical `cwd` alone, so whatever a `read` may reach through the
    // discovery roots a `write` cannot touch.
    assert_eq!(
        write_roots(cwd.path()),
        vec![canonical_cwd],
        "`write_roots` is the canonical cwd ONLY — the deliberate read/write \
         asymmetry ADR 0135 repeats"
    );
}

/// The executor is the SECOND fail-closed layer, and it is the reason the
/// shipped default can read any absolute path.
///
/// `executor_roots(cwd, boundary, Sandboxed)` hands the boundary back untouched
/// (the gate already denied beyond-boundary accesses, so the executor has
/// nothing to widen), while `Ask` / `Allow` append `unrestricted_floor()`: on
/// unix a lone `/`, on Windows every mounted drive root. That widening — not a
/// bug — is what lets an approved or `Allow`-posture `read` take any absolute
/// path today.
#[test]
fn the_executor_reuses_the_boundary_when_sandboxed_and_widens_otherwise() {
    let cwd = ScratchDir::in_env_temp("read-conf-exec-", "space");
    let canonical_cwd = cwd.canonicalize().expect("the scratch cwd canonicalizes");
    let boundary = vec![canonical_cwd.clone()];

    assert_eq!(
        executor_roots(cwd.path(), &boundary, AccessPolicy::Sandboxed),
        boundary,
        "the Sandboxed executor gets the boundary and nothing else"
    );
    for policy in [AccessPolicy::Ask, AccessPolicy::Allow] {
        let roots = executor_roots(cwd.path(), &boundary, policy);
        assert_eq!(
            roots.first().map(PathBuf::as_path),
            Some(canonical_cwd.as_path())
        );
        assert!(
            roots.len() > boundary.len(),
            "`{policy:?}` widens past the boundary (the floor roots) — this is \
             why the all-`Allow` default reaches any absolute path: {roots:?}"
        );
    }
}

/// The spelling pin, and the compile-time proof beside it.
///
/// `AccessPolicy` has NO `Deny` variant: the three postures are `Sandboxed`,
/// `Ask`, `Allow`. A comment anywhere in this feature that says "set reads to
/// `Deny`" is WRONG — the POSTURE is `AccessPolicy::Sandboxed` and the OUTCOME
/// it produces beyond the boundary is `Decision::Deny`; `RuleDecision::Deny` is
/// a third, unrelated spelling (a user rule's decision, which has no `ask`
/// value at all). The exhaustive `match` below is what catches a future engine
/// release that ADDS a variant: it stops compiling here rather than letting the
/// claim rot silently.
#[test]
fn access_policy_has_three_variants_and_none_of_them_is_deny() {
    let spelling = |policy: AccessPolicy| match policy {
        // EXHAUSTIVE on purpose: no `_` arm, so a new variant is a compile
        // error and this pin has to be re-read.
        AccessPolicy::Sandboxed => "sandboxed",
        AccessPolicy::Ask => "ask",
        AccessPolicy::Allow => "allow",
    };
    let postures = [
        AccessPolicy::Sandboxed,
        AccessPolicy::Ask,
        AccessPolicy::Allow,
    ];
    for policy in postures {
        let wire = serde_json::to_string(&policy).unwrap();
        assert_eq!(
            wire,
            format!("\"{}\"", spelling(policy)),
            "the wire spelling is the posture's lowercase name"
        );
    }
    // The derived default is the loosest posture — the thing Chat's override
    // exists to tighten.
    assert_eq!(AccessPolicy::default(), AccessPolicy::Allow);
    // `"deny"` is not a posture.
    assert!(
        serde_json::from_str::<AccessPolicy>("\"deny\"").is_err(),
        "`AccessPolicy` has no `Deny` variant: the posture is `Sandboxed`, the \
         outcome is `Decision::Deny`, and a rule's `RuleDecision::Deny` is a \
         third spelling"
    );
    // The third spelling, named so a reader does not conflate them.
    let rule: RuleDecision = serde_json::from_str("\"deny\"").unwrap();
    assert_eq!(rule, RuleDecision::Deny);
    assert_eq!(
        decision_for(AccessPolicy::Sandboxed, true, false, PolicedTool::Path),
        Decision::Deny,
        "the OUTCOME of the Sandboxed posture beyond the boundary"
    );
}
