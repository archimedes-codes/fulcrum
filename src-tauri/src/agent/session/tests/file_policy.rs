//! The per-TENANT `file_policy` seam (ADR 0135).
//!
//! `establish_worker_session` is the ONE production `StartEnv` construction,
//! and until this seam it put `settings.file_policy` on the wire
//! unconditionally — with `FilePolicy::default()` being all-`Allow`, a tenant
//! that keeps `read` could read `~/.ssh/id_rsa` with no prompt. These two tests
//! are the two halves of the seam: a tenant that NAMES a policy replaces the
//! settings one, and a tenant that names nothing (`None`, every tenant that
//! exists today) passes the settings one through untouched.
//!
//! WHY A CHILD FILE AND NOT the inline `tests/mod.rs` region: that file is
//! ledgered at 3286 code lines, which is exactly what it measures, so it has ZERO
//! slack and these tests do not fit in zero lines. `scripts/check-file-size.sh`
//! counts a whole file including its inline `#[cfg(test)]` region, so the only
//! way to land these pins without a ledger `--update` is the shape ADR 0113
//! established for exactly this — a mirror child beside the `mod` declaration
//! below it (`tests/parent_link.rs` is the sibling this file copies).

use std::sync::Arc;

use serde_json::json;
use tokio::sync::mpsc;

use super::super::SessionStartOverrides;
use crate::agent::events::EventSink;
use crate::agent::policy::{AccessPolicy, FilePolicy};
use crate::config::load_settings;

use super::{
    build_worker_manager, native_test_catalog, temp_config_dir, write_settings_json, TestSink,
};

/// A tenant's tightened policy REPLACES the user's — the security-relevant
/// half of the Chat tenant, and the reason the field exists at all.
///
/// The seeded settings are the all-`Allow` default (a fresh `settings.json`),
/// so `reads: Sandboxed` on the envelope can ONLY come from the override. The
/// other two directions stay `Allow` on purpose: the assertion is that the
/// override REPLACES, and a `writes` that silently inherited the settings value
/// would read identically here if the whole policy were merged field-by-field
/// rather than replaced — so the whole struct is compared, not one field.
#[tokio::test]
async fn a_tenant_file_policy_replaces_the_settings_one_on_the_start_envelope() {
    let dir = temp_config_dir();
    // The all-`Allow` default (the `FilePolicy::default()` a pre-feature file
    // parses to) — the posture this seam exists to tighten.
    write_settings_json(&dir, json!({}));
    let (tx, _rx) = mpsc::unbounded_channel();
    let sink: Arc<dyn EventSink> = Arc::new(TestSink { tx });
    let (manager, wm, _db) = build_worker_manager(&dir, native_test_catalog(), &sink);

    let overrides = SessionStartOverrides {
        // IDENTICAL to `default_main()` in every other field: `file_policy` is
        // the only variable, so a pass that tightens something else by accident
        // cannot be what makes this green.
        system_prompt: None,
        enabled_tools: None,
        subagent_enabled: true,
        file_policy: Some(FilePolicy {
            reads: AccessPolicy::Sandboxed,
            writes: AccessPolicy::Allow,
            shell: AccessPolicy::Allow,
            rules: Vec::new(),
        }),
        ..SessionStartOverrides::default_main()
    };
    let info = manager
        .establish_worker_session(dir.to_path_buf(), None, overrides, &sink)
        .await
        .expect("the tenant session started");

    // Read back from the REGISTRY, not from a local the test built: this is the
    // copy `subagent_flow` builds a child's env from, so it is what ships.
    let fresh_env = wm
        .test_env_for(&info.session_id)
        .expect("the started session is attached");

    assert_eq!(
        fresh_env.file_policy.reads,
        AccessPolicy::Sandboxed,
        "the tenant's read policy replaces the all-`Allow` settings one"
    );
    assert_eq!(
        fresh_env.file_policy.writes,
        AccessPolicy::Allow,
        "the direction the tenant left `Allow` stays `Allow`"
    );
    assert_eq!(
        fresh_env.file_policy,
        FilePolicy {
            reads: AccessPolicy::Sandboxed,
            writes: AccessPolicy::Allow,
            shell: AccessPolicy::Allow,
            rules: Vec::new(),
        },
        "the WHOLE policy is the tenant's — a per-field merge would pass the two \
         assertions above and still leak the user's `shell` posture"
    );

    let _ = manager.close_session(&info.session_id).await;
}

/// The regression pin for EVERY existing tenant (main, Mail, Task Assistant):
/// `file_policy: None` passes `settings.file_policy` through UNCHANGED.
///
/// The seeded policy is deliberately NON-default (`reads: Ask`, `writes:
/// Sandboxed`) — with the all-`Allow` default this test would pass against an
/// implementation that ignored `settings` and hardcoded `FilePolicy::default()`,
/// which is the opposite bug and the one that would silently un-prompt every
/// untrusted-Space read in the app.
#[tokio::test]
async fn the_main_session_still_carries_the_settings_file_policy() {
    let dir = temp_config_dir();
    write_settings_json(
        &dir,
        json!({ "filePolicy": { "reads": "ask", "writes": "sandboxed", "shell": "allow" } }),
    );
    let seeded = load_settings(&dir);
    assert_eq!(
        seeded.file_policy.reads,
        AccessPolicy::Ask,
        "the fixture seeded a NON-default policy (otherwise this test proves nothing)"
    );

    let (tx, _rx) = mpsc::unbounded_channel();
    let sink: Arc<dyn EventSink> = Arc::new(TestSink { tx });
    let (manager, wm, _db) = build_worker_manager(&dir, native_test_catalog(), &sink);

    let info = manager
        .start_session(dir.to_path_buf(), &sink)
        .await
        .expect("the main session started");
    let fresh_env = wm
        .test_env_for(&info.session_id)
        .expect("the started session is attached");

    assert_eq!(
        fresh_env.file_policy, seeded.file_policy,
        "`None` means the user's policy VERBATIM — the whole struct, not one direction"
    );

    let _ = manager.close_session(&info.session_id).await;
}
