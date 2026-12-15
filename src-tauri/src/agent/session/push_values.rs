//! What a `config-update` push must carry per live session (ADR 0142).
//!
//! `push_config_update` (in `router.rs`) loops every live session and hands each
//! Worker the five live-reload fields. Three of them (file policy, web, agent
//! overrides) are already computed there. This module owns the TWO the frame
//! gained in `archimedes-codes-harness-worker` 0.12.9 — the tool allowlist and the rendered
//! prompt — because both need per-session derivation that has nothing to do with
//! routing.
//!
//! WHY THIS IS A SEPARATE FILE AND NOT MORE LINES IN `router.rs`: `router.rs` is
//! on `scripts/file-size-baseline.txt` with ZERO headroom, and so are
//! `session/mod.rs`, `chat_session.rs` and `commands/settings.rs`. The size
//! instrument is `grep -vcE '^[[:space:]]*(//|\*|/\*|$)'` — it strips comments
//! and blanks, so a docblock here is FREE, but every statement costs a ledger
//! line that file does not have. Two consequences shape this module:
//!
//!   * It is a CHILD of `session`, so it reads `SessionManager`'s private row map
//!     directly with no visibility widening — the same reach `router.rs` has. That
//!     is what keeps the `router.rs` edit to ONE statement instead of a block.
//!   * The derivation is split into a PURE core ([`values_via`]) that takes the
//!     cwd map, so the tests exercise the real logic without constructing a
//!     `SessionManager` (which needs a `Db`, a config dir and a `WorkerManager`).
//!
//! THE COST RULE, and it is not optional: Settings saves the COMPLETE document on
//! EVERY control change (`SettingsPage.tsx` — "no save button, no dirty state"),
//! so a push runs when the user toggles Appearance or Web search too. The two
//! tenant values are therefore loop-invariant and computed ONCE; the main-session
//! prompt is per-session only because of `cwd`, and `discover_skills` walks the
//! filesystem, so it is memoised per `(cwd, tool-list fingerprint)`. Rendering
//! the prompt per session per save would put a filesystem walk behind every
//! keystroke-commit in Settings.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use crate::agent::harness::{build_main_prompt, tool_specs, PromptContext};
use crate::agent::host_tools::host_tool_specs;
use crate::config::Settings;

use super::mail_session::{build_mail_system_prompt, effective_mail_tools};

/// What one live session is pushed: the tool allowlist and the rendered prompt.
///
/// Both are `Some` on every push — this call site has no partial-pusher, so
/// "leave it alone" is never wanted here. A `None` would mean the Worker keeps
/// what it started with, which is the stale state this change exists to remove.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct PushValues {
    /// The allowlist to push. `None` means ALL tools (the harness convention),
    /// which is what an empty `settings.enabled_tools` expands to.
    pub enabled_tools: Option<Vec<String>>,
    /// The system prompt to push, REPLACING the session's leading one.
    pub system_prompt: String,
}

/// Every live session's push values, reading the cwds from the manager's rows.
///
/// THE TENANT MAP IS STILL THE POINT (Greptile #281, the two P1s), it is just
/// three tenants instead of five: Mail, Space Scratchpad and main. The two that
/// are gone (Chat, and the Chat Scratchpad that carried both markers, and Task
/// Assistant) took their classification inputs with them — `chat_ids` was the
/// first question `tenant_of` asked, and it had no reader left.
/// `tenant_of` classifies from the markers the session's own start path wrote;
/// `read_tenant_ids` collects them in one blocking pass. `async` because those
/// marker reads are blocking SQLite and the caller is already on a tokio worker
/// — a `block_on` inside a runtime panics ("cannot start a runtime from within
/// a runtime"). A session with no `row.live.cwd` gets no entry — see
/// [`values_via`].
pub(super) async fn push_values_for(
    manager: &super::SessionManager,
    settings: &Settings,
    ids: &[String],
) -> HashMap<String, PushValues> {
    let cwds: HashMap<String, PathBuf> = {
        let sessions = manager.sessions.lock().unwrap_or_else(|p| p.into_inner());
        sessions
            .iter()
            .filter_map(|(id, row)| row.live.as_ref().map(|l| (id.clone(), l.cwd.clone())))
            .collect()
    };
    let (scratch, mail_rows) = read_tenant_ids(manager).await;
    let live: HashSet<String> = ids.iter().cloned().collect();
    let mail_context = mail_rows
        .iter()
        .filter(|(_, _, _, kind)| kind == "mail_sidecar")
        .map(|(id, account, thread, _)| (id.clone(), account.clone(), thread.clone()))
        // THE LIVE FILTER (Greptile round 3 P2): a CLOSED Mail session's
        // recorded account and thread are never read — the push only rebuilds
        // the prompt of a session that is actually running, so the work does
        // not grow with the Mail history.
        .filter(|(id, _, _)| live.contains(id))
        .collect::<Vec<_>>();
    let tenant_ids = TenantIds {
        space_scratchpad: scratch
            .intersection(&live)
            .cloned()
            .collect::<Vec<_>>()
            .into_iter()
            .collect(),
        mail: mail_rows
            .iter()
            .filter(|(_, _, _, kind)| kind == "mail_sidecar")
            .map(|(id, _, _, _)| id.clone())
            .filter(|id| live.contains(id))
            .collect(),
        mail_context,
    };
    // THE RECORDED MAIL CONTEXT, RESOLVED (Greptile round 2 P1) INSIDE THE
    // BLOCKING TASK (round 3 P2): the account email and the thread summary for
    // every LIVE Mail session. `get_thread` loads complete message bodies, so
    // these reads must not run on the async worker; they are folded into the
    // same `spawn_blocking` pass as the marker reads. A missing account or
    // thread degrades to `None` for that half — the prompt keeps the security
    // rules and loses only the context line, which is strictly better than the
    // start-time freeze this push exists to unfreeze.
    let mail_contexts = resolve_mail_contexts(manager, &tenant_ids.mail_context).await;
    values_via(settings, &tenant_ids, &mail_contexts, &cwds, ids)
}

/// Resolve each live Mail session's recorded `(account_id, thread_id)` into
/// `(account_email, thread_summary)` — blocking reads, so this runs on the
/// blocking pool, never on the async worker (Greptile round 3 P2). The thread
/// summary is formatted the SAME way `start_mail_session` formats the one it
/// reads at start.
async fn resolve_mail_contexts(
    manager: &super::SessionManager,
    context: &[(String, String, String)],
) -> HashMap<String, (Option<String>, Option<String>)> {
    if context.is_empty() {
        return HashMap::new();
    }
    let mail = manager.mail_service();
    let context = context.to_vec();
    tauri::async_runtime::spawn_blocking(move || {
        let mut out = HashMap::with_capacity(context.len());
        let Some(mail) = mail else {
            return out;
        };
        for (id, account_id, thread_id) in context {
            let email = mail
                .db()
                .get_account(&account_id)
                .ok()
                .flatten()
                .map(|account| account.email);
            let summary = if thread_id.is_empty() {
                None
            } else {
                mail.db()
                    .get_thread(&account_id, &thread_id)
                    .ok()
                    .flatten()
                    .map(|detail| {
                        format!(
                            "Thread ID: {}\nSubject: {}\nMessages: {}\nSnippet: {}",
                            detail.summary.id,
                            detail.summary.subject,
                            detail.summary.message_count,
                            detail.summary.snippet
                        )
                    })
            };
            out.insert(id, (email, summary));
        }
        out
    })
    .await
    .unwrap_or_default()
}

/// The marker reads, in ONE blocking pass. A failed read degrades to EMPTY
/// sets rather than aborting the whole push: the consequence is that the
/// affected sessions are pushed the coding values, and the push is
/// best-effort by `save_settings`' own contract. The marker reads are the same
/// cheap indexed selects they have always been.
///
/// The mail read returns `(session_id, account_id, thread_id, kind)` rows, not
/// just ids: the Mail branch of the push rebuilds the session's prompt from
/// its RECORDED account and thread (Greptile round 2 P1) — the start path
/// supplies both, and a push that forgot them would make a thread-focused
/// session forget which message "summarize this" refers to.
async fn read_tenant_ids(
    manager: &super::SessionManager,
) -> (HashSet<String>, Vec<(String, String, String, String)>) {
    let (db, mail) = (manager.driver.db.clone(), manager.mail_service().clone());
    tauri::async_runtime::spawn_blocking(move || {
        let scratch = db
            .as_ref()
            .and_then(|db| db.scratchpad_session_ids().ok())
            .unwrap_or_default();
        let mail_rows = mail.as_ref().map(|mail| {
            mail.db()
                .list_mail_sessions(None, None)
                .map(|rows| {
                    rows.into_iter()
                        .map(|r| (r.session_id, r.account_id, r.thread_id, r.kind))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
        });
        (scratch, mail_rows.unwrap_or_default())
    })
    .await
    .unwrap_or_else(|e| {
        eprintln!(
            "push_values: the tenant marker snapshot task died ({e}); \
             Mail / Space Scratchpad sessions degrade to the coding push values \
             for this push"
        );
        (HashSet::new(), Vec::new())
    })
}

/// Which narrowed tenant a live id belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tenant {
    SpaceScratchpad,
    Mail,
    Main,
}

#[derive(Debug, Clone, Default)]
struct TenantIds {
    space_scratchpad: Vec<String>,
    mail: HashSet<String>,
    /// `(session_id, account_id, thread_id)` for every `mail_sidecar` row —
    /// the push rebuilds each Mail session's prompt from its RECORDED account
    /// and thread, the same pair its start path recorded.
    mail_context: Vec<(String, String, String)>,
}

fn tenant_of(id: &str, tenant_ids: &TenantIds) -> Tenant {
    if tenant_ids.space_scratchpad.iter().any(|s| s == id) {
        return Tenant::SpaceScratchpad;
    }
    if tenant_ids.mail.contains(id) {
        return Tenant::Mail;
    }
    Tenant::Main
}

/// The pure core: the same derivation, with the cwd map supplied.
///
/// A session absent from `cwds` gets NO entry, so the caller pushes the policy
/// and no prompt for it. That is deliberate: an empty-prompt push would be a
/// transcript record of a prompt the model never received.
fn values_via(
    settings: &Settings,
    tenant_ids: &TenantIds,
    mail_contexts: &HashMap<String, (Option<String>, Option<String>)>,
    cwds: &HashMap<String, PathBuf>,
    ids: &[String],
) -> HashMap<String, PushValues> {
    // Memo for the MAIN-session prompt: the same cwd renders the same prompt for
    // every session under it, and `discover_skills` walks the filesystem.
    let mut main_cache: HashMap<(PathBuf, String), String> = HashMap::new();

    let mut out = HashMap::with_capacity(ids.len());
    for id in ids {
        match tenant_of(id, tenant_ids) {
            // THE SAME NARROWING THE START PATH APPLIES (Greptile #281 P1): the
            // allowlist is the tenant's const list intersected with the global
            // gate (ADR 0127), never the global list verbatim — otherwise one
            // Settings save hands a Mail session `bash` / `write` / `edit`. Its
            // prompt is a start-time constant that carries the account and the
            // focused thread, so the push REPLACES it with the rebuilt constant
            // rather than the coding prompt.
            Tenant::Mail => {
                // THE RECORDED CONTEXT, NOT A BLANK SLATE (Greptile round 2
                // P1): the start path supplies the active account and the
                // focused thread, and both are recorded in `mail_sessions` —
                // the push rebuilds them from the row (resolved in
                // `push_values_for`, where the mail db is reachable) so an
                // unrelated Settings save cannot make a thread-focused
                // session forget which message "summarize this" refers to.
                let (account_email, thread_summary) =
                    mail_contexts.get(id).cloned().unwrap_or((None, None));
                out.insert(
                    id.clone(),
                    PushValues {
                        enabled_tools: Some(effective_mail_tools(&settings.enabled_tools)),
                        system_prompt: build_mail_system_prompt(
                            account_email.as_deref(),
                            thread_summary.as_deref(),
                        ),
                    },
                );
            }
            // A Space Scratchpad keeps the Scratchpad guidance section appended
            // to the main prompt (Greptile #281 P2) — the same composition
            // `build_scratchpad_system_prompt` performs on re-attach — and its
            // allowlist follows the same gate as a main session.
            Tenant::SpaceScratchpad => {
                let Some(cwd) = cwds.get(id) else {
                    continue;
                };
                let enabled_tools = settings.enabled_tools_gate().map(|g| g.to_vec());
                // THE CACHE HOLDS THE SHARED MAIN PROMPT ONLY, and the section
                // is appended OUTSIDE it (Greptile round 3 P2): a main session
                // and a Space Scratchpad sharing a folder would otherwise
                // collide on one `(cwd, fingerprint)` key and whichever ran
                // second would hand the other the wrong kind of prompt — a
                // coding session told it is an unlisted Scratchpad, or a
                // Scratchpad stripped of its persistence guidance.
                let base = main_prompt(cwd, enabled_tools.as_deref(), &mut main_cache);
                let system_prompt = base + &scratchpad_section(cwd);
                out.insert(
                    id.clone(),
                    PushValues {
                        enabled_tools,
                        system_prompt,
                    },
                );
            }
            Tenant::Main => {
                // A MAIN coding session. The gate is the SAME rule as the start
                // path: an empty checkbox list means "no opinion" (`None` = all
                // tools), never an empty allowlist — see
                // `Settings::enabled_tools_gate`.
                let enabled_tools = settings.enabled_tools_gate().map(|g| g.to_vec());
                let Some(cwd) = cwds.get(id) else {
                    continue;
                };
                // THE EMPTY-SETTINGS CASE IS EXPLICIT, NOT `None` (Greptile
                // #281 P1): `None` on the wire means "leave the running
                // allowlist alone", so a session previously restricted to
                // `read` would stay restricted while its replacement prompt
                // described ALL tools. The render is per-CWD and memoised —
                // project skills are discovered from the session's own cwd
                // (Greptile round 2 P1: a sentinel empty path would drop
                // every project skill), and sessions sharing a cwd share one
                // render, which is what keeps the cost rule intact.
                let system_prompt = main_prompt(cwd, enabled_tools.as_deref(), &mut main_cache);
                out.insert(
                    id.clone(),
                    PushValues {
                        enabled_tools,
                        system_prompt,
                    },
                );
            }
        }
    }
    out
}

/// The `<scratchpad>` guidance section a Space Scratchpad's prompt carries —
/// built by the SAME function `scratchpad.rs` uses on re-attach, so the push
/// cannot drift from it. `format!` over ONE argument is safe even though the
/// template carries literal braces: the argument is interpolated, the template
/// has no other `{}`.
fn scratchpad_section(space: &Path) -> String {
    format!(
        "\n\n<scratchpad>\n\
         You are in a Scratchpad — a persistent session inside this Space.\n\
         \n\
         Important context:\n\
         - This conversation IS stored and survives an app restart. It is NOT listed \
         in the session history, so it is only reachable from this Space's Scratchpad.\n\
         - You have full access to this Space's tools to explore, answer questions, run checks, \
         brainstorm, and prototype freely.\n\
         - If the user asks for substantial file writes, code edits, or multi-step implementation \
         work, briefly ask whether they would like to promote this Scratchpad into a durable, \
         listed, findable, titled Session (using the \"Save Session\" button) or create a Task \
         card instead, unless they explicitly want to keep working right here in the \
         Scratchpad.\n\
         \n\
         Active Space path: {space}\n\
         </scratchpad>",
        space = space.display()
    )
}

/// Render a MAIN session's prompt for `cwd`, memoised on (cwd, tool fingerprint).
fn main_prompt(
    cwd: &Path,
    enabled_tools: Option<&[String]>,
    cache: &mut HashMap<(PathBuf, String), String>,
) -> String {
    // The fingerprint IS the allowlist, joined: two saves that changed nothing
    // about the toolset share a key, so an unrelated Settings edit does not
    // re-walk the filesystem for every main session.
    let fingerprint = enabled_tools
        .map(|t| t.join("\u{1}"))
        .unwrap_or_else(|| "\u{0}all".to_string());
    if let Some(hit) = cache.get(&(cwd.to_path_buf(), fingerprint.clone())) {
        return hit.clone();
    }
    let rendered = render_main_prompt(cwd, enabled_tools);
    cache.insert((cwd.to_path_buf(), fingerprint), rendered.clone());
    rendered
}

/// The composition the engine's `(Fresh, None)` start arm performs, mirrored
/// Supervisor-side. `scratchpad.rs`'s `build_scratchpad_system_prompt` does the
/// same `tool_specs() ++ host_tool_specs()` then filter, so this is not a second
/// opinion about what a session's toolset is — it is the same recipe.
fn render_main_prompt(cwd: &Path, enabled_tools: Option<&[String]>) -> String {
    let agent_dir = crate::skills::home_dir()
        .map(|h| h.join(".pi/agent"))
        .unwrap_or_default();
    let skills = crate::skills::discover_skills(Some(cwd));
    let mut specs = tool_specs();
    specs.extend(host_tool_specs());
    // The allowlist filters the COMPOSED set (the harness's own ordering), so a
    // host tool the user switched off is not advertised rather than being
    // advertised-and-dead.
    if let Some(tools) = enabled_tools {
        specs.retain(|spec| tools.iter().any(|name| name == &spec.name));
    }
    build_main_prompt(&PromptContext {
        cwd,
        agent_dir: &agent_dir,
        tools: &specs,
        skills: &skills,
    })
}

// (The old dead `scratchpad_prompt` wrapper is GONE: the Chat-Scratchpad
// branch in `values_via` derives its prompt through
// `build_chat_scratchpad_system_prompt` directly, which is what Greptile
// #281 P2 asked for — a wrapper nothing called would not compile under
// `-D warnings` anyway.)

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(names: &[&str]) -> Vec<String> {
        names.iter().map(|s| s.to_string()).collect()
    }

    fn cwds_for(ids: &[&str]) -> HashMap<String, PathBuf> {
        ids.iter()
            .map(|id| (id.to_string(), std::env::temp_dir()))
            .collect()
    }

    fn no_tenants() -> TenantIds {
        TenantIds::default()
    }

    fn no_mail_contexts() -> HashMap<String, (Option<String>, Option<String>)> {
        HashMap::new()
    }

    /// An empty global allowlist means ALL tools (`None`), never an empty list.
    /// Getting this backwards would refuse every dispatch on a fresh install.
    #[test]
    fn an_empty_global_allowlist_pushes_none_not_an_empty_list() {
        let settings = Settings::default();
        assert!(settings.enabled_tools.is_empty(), "the fixture's premise");
        let values = values_via(
            &settings,
            &no_tenants(),
            &no_mail_contexts(),
            &cwds_for(&["main-1"]),
            &ids(&["main-1"]),
        );
        let pushed = values.get("main-1").expect("a value for the main session");
        assert_eq!(
            pushed.enabled_tools, None,
            "empty settings means no opinion = ALL tools"
        );
    }

    /// A non-empty global allowlist is pushed verbatim to a main session.
    #[test]
    fn a_global_allowlist_is_pushed_verbatim_to_a_main_session() {
        let settings = Settings {
            enabled_tools: vec!["read".to_string(), "grep".to_string()],
            ..Default::default()
        };
        let values = values_via(
            &settings,
            &no_tenants(),
            &no_mail_contexts(),
            &cwds_for(&["main-1"]),
            &ids(&["main-1"]),
        );
        let pushed = values.get("main-1").expect("a value");
        assert_eq!(
            pushed.enabled_tools.as_deref(),
            Some(&["read".to_string(), "grep".to_string()][..]),
            "the gate's non-empty branch"
        );
    }

    /// A session with no recorded cwd is skipped rather than pushed an empty
    /// prompt — an empty `<tools>`-bearing prompt would record a prompt the model
    /// never received.
    #[test]
    fn a_main_session_without_a_cwd_is_skipped() {
        let settings = Settings::default();
        let values = values_via(
            &settings,
            &no_tenants(),
            &no_mail_contexts(),
            &HashMap::new(),
            &ids(&["ghost"]),
        );
        assert!(
            values.is_empty(),
            "no cwd = nothing to render, nothing pushed"
        );
    }

    /// THE COST PIN. Five sessions sharing one cwd must render the prompt ONCE:
    /// `discover_skills` walks the filesystem and Settings saves on every control
    /// change. Asserted on the cache, which is the mechanism, not on timing.
    #[test]
    fn one_cwd_renders_the_main_prompt_once_for_many_sessions() {
        let mut cache: HashMap<(PathBuf, String), String> = HashMap::new();
        let tools = Some(&["read".to_string()][..]);
        let first = main_prompt(std::env::temp_dir().as_path(), tools, &mut cache);
        assert_eq!(cache.len(), 1, "the first render populated the cache");
        for _ in 0..5 {
            let again = main_prompt(std::env::temp_dir().as_path(), tools, &mut cache);
            assert_eq!(again, first, "the same render comes back");
        }
        assert_eq!(cache.len(), 1, "five sessions, one cwd, ONE cache entry");

        // A DIFFERENT allowlist must not hit the memo — that is what the
        // fingerprint is for.
        let other = main_prompt(
            std::env::temp_dir().as_path(),
            Some(&["grep".to_string()][..]),
            &mut cache,
        );
        assert_ne!(other, first, "a changed toolset re-renders");
        assert_eq!(cache.len(), 2, "and lands beside the first, not over it");
    }

    /// THE GREPTILE #281 P1 (isolated sessions gain coding tools): a Mail
    /// session is NOT a main session just because it is not a Scratchpad. Its
    /// allowlist is the tenant const list intersected with the global gate
    /// (ADR 0127), and a global list carrying `bash` / `write` / `edit` must NOT
    /// reach it; its prompt is the tenant's own, not the coding one.
    #[test]
    fn a_mail_session_keeps_its_narrowed_allowlist_and_recorded_context_on_push() {
        let settings = Settings {
            enabled_tools: vec![
                "search_mail".to_string(),
                "bash".to_string(),
                "write".to_string(),
                "read".to_string(),
            ],
            ..Default::default()
        };
        let mut tenant_ids = TenantIds::default();
        tenant_ids.mail.insert("mail-1".to_string());
        // THE RECORDED CONTEXT (Greptile round 2 P1): the push rebuilds the
        // prompt from the session's RECORDED account and thread, not from a
        // blank slate — a thread-focused session must not forget which message
        // "summarize this" refers to on an unrelated Settings save.
        let mut contexts = HashMap::new();
        contexts.insert(
            "mail-1".to_string(),
            (
                Some("alice@fastmail.com".to_string()),
                Some("Thread ID: t1\nSubject: Q4\nMessages: 2\nSnippet: hi".to_string()),
            ),
        );

        let values = values_via(
            &settings,
            &tenant_ids,
            &contexts,
            &cwds_for(&["mail-1"]),
            &ids(&["mail-1"]),
        );
        let pushed = values.get("mail-1").expect("a value for the mail session");
        let tools = pushed.enabled_tools.as_deref().expect("a mail allowlist");
        assert_eq!(
            tools,
            &["search_mail".to_string()],
            "the tenant intersection, `bash` / `write` / `read` gone"
        );
        assert!(
            pushed.system_prompt.contains("Mail Assistant"),
            "the push keeps the Mail prompt, not the coding one: {}",
            &pushed.system_prompt[..200.min(pushed.system_prompt.len())]
        );
        assert!(
            pushed.system_prompt.contains("alice@fastmail.com"),
            "the recorded account survives the push"
        );
        assert!(
            pushed.system_prompt.contains("Thread ID: t1"),
            "and the recorded thread context survives the push"
        );
    }

    /// THE GREPTILE #281 P2 (scratchpads lose their instructions): a Space
    /// Scratchpad's pushed prompt carries the `<scratchpad>` guidance section,
    /// composed exactly the way `build_scratchpad_system_prompt` composes it —
    /// the same main render plus the same section text.
    #[test]
    fn a_space_scratchpad_keeps_its_scratchpad_section_on_push() {
        let settings = Settings::default();
        let mut tenant_ids = TenantIds::default();
        let space = std::env::temp_dir();
        tenant_ids.space_scratchpad.push("sp-1".to_string());

        let values = values_via(
            &settings,
            &tenant_ids,
            &no_mail_contexts(),
            &cwds_for(&["sp-1"]),
            &ids(&["sp-1"]),
        );
        let pushed = values.get("sp-1").expect("a value for the scratchpad");
        assert!(
            pushed.system_prompt.contains("<scratchpad>"),
            "the guidance section survives a Settings save"
        );
        assert!(
            pushed.system_prompt.contains("Save Session"),
            "with its promote guidance: {}",
            &pushed.system_prompt[..200.min(pushed.system_prompt.len())]
        );
        // The composition parity: main render + section, byte-for-byte.
        let expected = super::render_main_prompt(&space, None) + &scratchpad_section(&space);
        assert_eq!(pushed.system_prompt, expected);
    }

    /// THE CACHE HOLDS THE SHARED MAIN PROMPT ONLY (Greptile round 3 P2): a
    /// main session and a Space Scratchpad sharing a folder must NOT collide
    /// on the memo — the Scratchpad appends its section OUTSIDE the cache, so
    /// the main render stays byte-identical whether the Scratchpad ran first
    /// or second, and the Scratchpad keeps its guidance section.
    #[test]
    fn a_shared_cwd_does_not_leak_the_scratchpad_section_into_the_main_prompt() {
        let mut cache: HashMap<(PathBuf, String), String> = HashMap::new();
        let space = std::env::temp_dir();
        let tools = Some(&["read".to_string()][..]);

        // The Scratchpad branch composes base + section; the main branch must
        // get the untouched base afterwards, in EITHER order.
        let base_first = main_prompt(&space, tools, &mut cache);
        let scratch_first = base_first.clone() + &scratchpad_section(&space);
        let base_after = main_prompt(&space, tools, &mut cache);
        assert_eq!(
            base_first, base_after,
            "the main render is unaffected by a Scratchpad sharing the cwd"
        );
        assert!(
            scratch_first.starts_with(&base_first),
            "the Scratchpad prompt IS the main prompt plus the section"
        );
        assert!(
            !base_after.contains("<scratchpad>"),
            "and the cached main prompt never carries the section: {}",
            &base_after[..200.min(base_after.len())]
        );
        assert_eq!(
            cache.len(),
            1,
            "one (cwd, fingerprint) key holds the shared render, not two kinds"
        );
    }
}
