//! THE PIN for the desktop's eager key-helper runner install at startup: `fulcrum_lib`'s
//! `run()` installs the process-wide default runner BEFORE the Tauri runtime starts,
//! so the two `run_budget_tick` callers and `BudgetPoller`'s fallback can run a
//! `!command` provider row at all.
//!
//! # ⚠ READ THIS BEFORE EDITING — the pin is SOURCE TEXT, and that is a measurement
//!
//! A test process never calls `run()`, so a *behavioural* assertion cannot observe an
//! install placed inside it. That was not reasoned, it was run: the behavioural form
//! of this file (resolve a `!echo` row DIRECTLY through
//! `fulcrum_lib::agent::provider_auth::resolve_bearer`, with no install anywhere in
//! it) was run on an UNMUTATED tree — the eager call present, nothing mutated — and
//! it FAILED with `left: None` against `Some("desktop-ok")`. A test that reddens on a
//! correct tree proves nothing about any mutation, so that shape was abandoned here
//! rather than kept as decoration.
//!
//! So the pin reads `lib.rs`'s text instead: the honest form is that the install sits
//! on `run()`'s startup path. It reddens the moment that call is deleted (measured;
//! the failure text is in the commit that added it), and it also reddens when the call
//! survives only inside a comment, because the read strips comment lines. The trade is
//! stated rather than hidden: a source-text assertion proves the call SITE, not the
//! process behaviour, so it cannot catch a runner that is installed but broken. What
//! covers behaviour is `tests/provider_headers.rs`'s premise (core installs nothing on
//! the resolve path, so its own explicit install is what makes its helper row work)
//! and `desktop_runner.rs`'s smoke test, which asserts the helper's stdout really
//! arrives as the bearer.
//!
//! The abandoned behavioural form was not wasted: it is what showed that the task's
//! predicted mutation failure — `None`, from the "no runner installed" arm at
//! `core/src/provider_auth/mod.rs:250-256` — is the failure of an install that never
//! ran in a TEST process at all, not the failure of the eager install being removed.
//!
//! # Why it still lives in `src-tauri/tests/`, and how the sibling-installer
//! # collision turned out not to exist
//!
//! A file under `tests/` is its own test binary — libtest runs it as its own process
//! (`Running tests/<name>.rs (target/debug/deps/<name>-<hash>)`), so it can neither
//! install the runner for itself nor be raced by a sibling in another file. That is
//! the property the plan's D7 is about: `install_default_runner` is FIRST-WINS with
//! the `Result` discarded (`core/src/provider_auth/key_helper.rs:72-74`) and has no
//! reset, so a test sharing a binary with any other installer cannot tell who
//! installed. **There is deliberately no `install_desktop_key_helper_runner()` call
//! in this file** — one would make the assertion unconditional and destroy the pin.
//!
//! The collision the task named — a smoke test in THIS file that has to install the
//! runner explicitly, sitting beside the pin — is dissolved rather than worked
//! around: the smoke test was never here. Task 1 put it inline in
//! `src/agent/provider_auth/desktop_runner.rs`'s own `#[cfg(test)]` module, which is
//! where a lib-level delegation test belongs (it asserts the delegation to
//! `ensure_default_key_helper_runner`, the module's own body), and its doc comment
//! already says it is a smoke test and NOT the pin. So this file has no sibling
//! installer to begin with, and the fresh-process witness its name promises is the
//! only thing in it.
//!
//! # Why `src-tauri/src/lib.rs` and not the binary's `main`
//!
//! The eager install belongs to the LIBRARY's entry point: `fulcrum_lib::run()` is
//! what `main.rs` calls for everything that is not `--worker`, so every consumer of
//! `fulcrum_lib` gets the runner and no second host can forget it. `run_worker()` is
//! a separate entry point and deliberately gets none — nothing in the Worker resolves
//! a bearer today, and its doc comment says so rather than leaving the next reader to
//! "fix" the absence. This pin reads the library, which is also where the install
//! has to be for that property to hold.
//!
//! # What this pin does NOT claim
//!
//! It does not claim the eager call is the only reason a `!command` row works on the
//! resolve path — `session/mod.rs`'s LAZY install at the resolve site covers that, and
//! both installs are deliberate (first-wins makes them non-conflicting). What it
//! claims is that the STARTUP install exists, because the two `run_budget_tick`
//! callers (`provider_auth/refresh.rs:624`, `commands/settings.rs:760`) never reach
//! the resolve site, and `BudgetPoller`'s only path to a runner is the
//! `key_helper::default_runner()` fallback (`core/src/provider_auth/budget.rs:921-924`)
//! — `BudgetPoller::with_key_helper_runner` has zero callers repo-wide. Read
//! `src/agent/provider_auth/desktop_runner.rs`'s header for the whole argument.

use std::path::PathBuf;

/// `src-tauri/`, anchored on `CARGO_MANIFEST_DIR` rather than a level-counting
/// `.parent()` chain (the `agent_layering_census.rs` precedent).
fn src_tauri_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// The body of `fulcrum_lib::run()`, up to the point where it hands control to the
/// Tauri `Builder`. Bounded rather than whole-file: an unbounded search would let an
/// install ANYWHERE in `lib.rs` satisfy the assertion, including one nobody's startup
/// path reaches.
fn run_entry_body() -> String {
    let path = src_tauri_dir().join("src/lib.rs");
    let source = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("`{}` must be readable for this pin: {e}", path.display()));

    let start = source
        .find("pub fn run() {")
        .unwrap_or_else(|| panic!("`pub fn run() {{` must be in {}", path.display()));
    let end = source[start..]
        .find("tauri::Builder::default()")
        .map(|at| start + at)
        .unwrap_or_else(|| {
            panic!(
                "`run()` must still build the Tauri app in {}",
                path.display()
            )
        });

    source[start..end].to_string()
}

/// Strip whole-line comments, so an install that only survives in a comment cannot
/// satisfy the assertion (the line classifier the size ratchets use).
fn code_only(body: &str) -> String {
    body.lines()
        .filter(|line| {
            let trimmed = line.trim_start();
            !trimmed.starts_with("//") && !trimmed.is_empty()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// `run()` installs the key-helper runner on its startup path.
///
/// Both halves matter: the CALL has to be present, and it has to be present as
/// executable code rather than as a sentence about itself. The window this reads ends
/// at `tauri::Builder::default()`, i.e. before the runtime starts, which is what makes
/// it a *startup* install rather than one that happens to be somewhere in the file.
#[test]
fn the_supervisor_entry_installs_the_key_helper_runner_at_startup() {
    let body = run_entry_body();
    let code = code_only(&body);

    let calls = code
        .lines()
        .filter(|line| line.contains("install_desktop_key_helper_runner()"))
        .count();

    assert_eq!(
        calls, 1,
        "`fulcrum_lib::run()` must install the key-helper runner EXACTLY once on its \
         startup path (found {calls} executable call(s) before `tauri::Builder::default()`). \
         Zero means every `!command` provider row silently stops working: core maps the \
         \"no runner installed\" `Err` to `None` \
         (`core/src/provider_auth/mod.rs:250-256`) and `BudgetPoller`'s only route to a \
         runner is the `key_helper::default_runner()` fallback it uses because \
         `BudgetPoller::with_key_helper_runner` has zero callers. Two means the pair was \
         duplicated inside one entry point — the engine's installer is first-wins, so \
         the second is dead code that reads like a fix."
    );

    assert!(
        body.contains("run_worker()` GETS NO INSTALL ON PURPOSE"),
        "the `run_worker()` note must survive beside the install. `run_worker()` is a \
         SEPARATE entry point that deliberately gets no install: nothing in the Worker \
         resolves a bearer today, so that is a fact about today and not an oversight. \
         Without the note the next reader sees an entry point missing its neighbour and \
         \"fixes\" it by reflex, adding an install to a Worker that never needed one."
    );
}
