//! The launch-at-login decisions, and the reveal on a second launch (card #106).
//!
//! This module's ONE job is to hold the *decisions* this feature makes: should the
//! window stay hidden on a login launch, and should a second launch reveal the
//! running instance? Every one of those decisions is a PURE function — no
//! `AppHandle`, no `hide`/`show`, no settings read — so a truth table can be
//! executed without an app, a tray daemon, a compositor or an OS login entry.
//! The impure half is the three `AppHandle`-taking functions
//! ([`apply`], [`apply_login_launch`], [`reveal_on_second_launch`]) — ABOVE
//! `mod tests`, not after it, because `clippy::items_after_test_module` forbids
//! items after a test module and the truth table has to live in one. So the file
//! runs pure decisions, then these three, then the test module LAST. The reason
//! they live here rather than in `lib.rs` is that a decision and its caller are
//! easier to review side by side than across two files.
//!
//! The traps this module exists to keep out of `lib.rs`:
//!
//! * `LAUNCH_MARKER` is argv ≥ 1 and NEVER argv0. On the AppImage relaunch path
//!   the spawn target is `$APPIMAGE` and argv is forwarded verbatim, so an argv0
//!   marker is re-read by `main.rs` — whose only argv check is
//!   `std::env::args().any(|a| a == "--worker")` — and the "restart" would come
//!   up as a headless Worker with no GUI at all. `LAUNCH_MARKER`'s own test pins
//!   the shape (no path separator) rather than trusting a comment.
//! * The marker is never forwarded to a Worker. The Worker's argv is minted from
//!   a hardcoded literal in the engine crate (`cmd.arg("--worker")`), so the GUI's
//!   marker is invisible to it; the *natural* fix — forwarding the parent's argv —
//!   would put an unknown flag into a process whose only argv check is exact-match.
//! * Every `false` from [`should_hide_at_login`] means "show the window", and that
//!   asymmetry is the whole design: a failure of this feature degrades to "the
//!   feature does nothing", never to "the app is unreachable".
//!
//! ⚠ There are exactly TWO `should_*` predicates here, and that is deliberate. A
//! third would have no non-test caller, and this repo forbids `#[allow(dead_code)]`
//! as the escape hatch — ADR 0141 deleted the helper that carried one, recording
//! that "a helper nothing calls is a `#[allow(dead_code)]` pointing at a wiring
//! that does not exist". The macOS `RunEvent::Reopen` predicate is deliberately
//! NOT one of them: that arm lands in `lib.rs`'s `run_event_callback` and its
//! predicate is `has_visible_windows` read directly — a one-token negation whose
//! truth table a test would only restate.
#![deny(missing_docs)]

use crate::agent::debuglog;

/// The argv marker baked into the OS login entry at build time. argv ≥ 1, NEVER argv0: on the
/// AppImage relaunch path the target is `$APPIMAGE`, so an argv0 marker would be re-read by
/// `main.rs`, which checks `std::env::args().any(|a| a == "--worker")` — and the "restart" would come
/// up as a headless Worker with no GUI at all.
pub(crate) const LAUNCH_MARKER: &str = "--autostart";

/// Should the window STAY hidden on this launch? TRUE only when every clause holds.
///
/// | marker | setting | platform | tray  | hide |
/// |--------|---------|----------|-------|------|
/// | true   | true    | true     | true  | **true** |
/// | false  | true    | true     | true  | false |
/// | true   | false   | true     | true  | false |
/// | true   | true    | false    | true  | false |
/// | true   | true    | true     | false | false |
/// | false  | false   | false    | false | false |
///
/// Every `false` here means "show the window", and that asymmetry is the whole design: a failure of
/// this feature must degrade to "the feature does nothing", never to "the app is unreachable".
/// (ADR 0141's close path already fails toward visible, and
/// `docs/research/tray-presence-feasibility.md` records Unsloth Studio's rule that a marker which
/// cannot be written at worst shows a window that would have stayed hidden.)
pub(crate) fn should_hide_at_login(
    marker_present: bool, // LAUNCH_MARKER is in std::env::args_os()
    setting_on: bool,     // Settings::start_at_login
    platform_ok: bool,    // hidden_launch_supported()
    tray_present: bool,   // the CACHED tray answer (commands::tray::tray_present)
) -> bool {
    marker_present && setting_on && platform_ok && tray_present
}

/// What to do when a SECOND process hands over its argv.
///
/// | args | reveal |
/// |------|--------|
/// | `&[]` | true |
/// | `[.., LAUNCH_MARKER]` | true |
/// | `["--worker", "/some path"]` | true |
///
/// The marker in THAT argv is evidence about a process that exits immediately and never reaches
/// `Builder::run` (`tauri-plugin-single-instance`'s own doc says so), so the answer is TRUE for any
/// argv — but it is a function rather than an inlined `true` for one reason: it makes "the second
/// launch always reveals" a CLAIM WITH A TEST, instead of a comment nobody can check.
/// [`reveal_on_second_launch`] BRANCHES on it, so it has a real caller and the branch is exercised.
pub(crate) fn should_reveal_on_second_launch(args: &[String]) -> bool {
    // `args` is accepted and deliberately not inspected: the second process's argv says nothing
    // about the FIRST process's visibility — it describes a process that handed over and exited
    // before reaching `Builder::run`, so its flags cannot classify THIS process's launch. Kept in
    // the signature because the caller has it and a future origin discriminator would land here,
    // not at the call site.
    let _ = args;
    true
}

/// macOS and Windows only — and on those two the HIDE is what is platform-gated.
/// Linux registers the login entry like any other platform (the plugin's `enable()`
/// is not gated); what Linux never does is hide. Stock GNOME /
/// Ubuntu / i3bar / dwm own no SNI host, so `commands::tray::install` declines and there is no icon,
/// no `RunEvent::Reopen` analogue and no taskbar entry for a hidden window — a hidden launch there is
/// unrecoverable by construction. ADR 0141's Linux presence table is unchanged and is the authority.
pub(crate) fn hidden_launch_supported() -> bool {
    cfg!(any(target_os = "macos", windows))
}

// ═══════════════════════════════════════════════════════════════════════════
// The impure half — the ONLY three functions in this module that touch an OS,
// a settings file or a window. Everything ABOVE is pure and unit-tested; these
// three are wired from `lib.rs` and are what makes the decisions above reach
// anything. They sit BEFORE `mod tests` rather than after it, and that is
// `clippy::items_after_test_module` rather than taste: the lint is on by default
// at this repo's pinned toolchain and CI runs clippy under `-D warnings`, so a
// test module in the middle of a file would redden the build over item order.
//
// ⚠ TWO COMPILE FACTS DECIDE THEIR SHAPE, and getting either wrong is a hard
// failure rather than a style question:
//
// 1. `lib.rs`'s `.setup()` closure binds `&mut App<R>`, NOT `&AppHandle`.
//    `tauri::Builder::setup` is
//    `F: FnOnce(&mut App<R>) -> Result<(), Box<dyn Error>> + Send + 'static`, and
//    `App<R>` / `AppHandle<R>` are unrelated types with NO `Deref` between them,
//    so `&mut App<Wry>` does not coerce to `&AppHandle`. The call site must say
//    `app.handle()`. `commands::tray::install(app)` on the line above it looks
//    identical and works only because ITS parameter is `&App`, so a plain
//    reborrow applies — copying that call shape onto an `&AppHandle` parameter
//    does not compile.
// 2. `use tauri::Manager;` is FUNCTION-LOCAL wherever a `Manager` method is
//    called. `.state::<…>()` and `.get_webview_window(…)` are `Manager` trait
//    methods — neither is an inherent method — so without that import neither
//    resolves at all. Function-local, in the `commands::tray::close_to_tray_setting`
//    shape, because a module-top `use` would widen the trait's reach across this
//    whole file for no reason. [`apply`] is the one body that OMITS it: nothing it
//    calls is a `Manager` method and the import is `unused_imports` — see its own
//    comment for the measurement.
// ═══════════════════════════════════════════════════════════════════════════

/// Apply the user's `start_at_login` choice to the OS: `enable()` writes the
/// login entry, `disable()` removes it.
///
/// Returns `Err` with a human-readable reason. There is no decision surface here:
/// the ONLY caller is the reconcile inside [`apply_login_launch`], which logs the
/// `Err` and moves on, so nothing inspects it and nothing branches on it. Nor can
/// a failure strand the stored setting — nothing in Rust ever writes
/// `settings.json` (`onSave` writes it from the renderer and never calls `apply()`,
/// and this module only reads `start_at_login`), so a failed `enable()` cannot
/// leave the file saying `true` while the OS says OFF: the setting says what the
/// user chose either way, and the two merely disagree until the next startup
/// reconcile. The design's POSTURE is the same either way, and it is worth naming
/// as a posture because this function does not enforce it: nothing here refuses to
/// invent an OS entry — the failure is returned and the caller logs it — the choice
/// is that a mismatch is logged rather than papered over, since a switch whose UI
/// says ON while the OS says OFF is worse than one whose disagreement is written
/// down where it can be read.
///
/// ⚠ `disable()` is best-effort in one specific way, and no caller is warned
/// because there is no caller that could act on the warning: on Windows an elevated
/// `enable()` writes HKLM, and a later unelevated `disable()` swallows the access
/// denial and leaves the value behind while REPORTING success. That is
/// `auto-launch`'s behaviour, not something to work around here — it is recorded in
/// `docs/features/autostart-into-tray-known-gaps.md` instead of pretending.
pub(crate) fn apply(handle: &tauri::AppHandle, enabled: bool) -> Result<(), String> {
    // ⚠ NO `use tauri::Manager;` HERE, and the absence is measured rather than
    // tidy. `autolaunch()` is `ManagerExt`, blanket-implemented for every
    // `T: Manager<R>` — so it resolves on `&AppHandle` without the trait being
    // named — and `enable`/`disable`/`is_enabled` are INHERENT methods on
    // `AutoLaunchManager`. Neither body below touches a `Manager` method, so the
    // import is `unused_imports` under CI's `-D warnings`. The other two
    // `AppHandle`-taking functions in this module DO open with it, because they
    // call `.state::<…>()` and `.get_webview_window(…)`.
    use tauri_plugin_autostart::ManagerExt;

    // `autolaunch()` resolves because `AutoLaunchManager` is managed by the
    // autostart plugin's own `setup` hook, and plugin `setup` hooks run during
    // `Builder::build` — BEFORE this app's `.setup()` closure. So an executor who
    // hits "state not managed for `AutoLaunchManager`" should know the ordering is
    // already satisfied and the real cause is the missing `use` above.
    let manager = handle.autolaunch();
    if enabled {
        manager.enable().map_err(|e| e.to_string())
    } else {
        manager.disable().map_err(|e| e.to_string())
    }
}

/// Startup reconciliation plus the hide — and the reconcile is NOT gated on
/// [`LAUNCH_MARKER`], so it runs on EVERY launch, not only on a marked login launch.
/// Two consequences are intended, and both are visible to a user who never touched
/// the setting: someone who added Fulcrum to their login items BY HAND and never
/// enabled the switch gets that entry REMOVED at the next launch (stored `false`,
/// OS says `true` → reconcile to stored), and someone whose stored `true` disagrees
/// with the OS gets it RE-ENABLED. Neither is a bug — that is startup reconciliation,
/// and it is known-gaps item 7 in
/// `docs/features/autostart-into-tray-known-gaps.md`, which records the whole design
/// and the cost that comes with it (the switch takes effect at the next login).
/// Only the HIDE is gated on the marker, and then on three more clauses.
///
/// The three reads, then the hide — and the hide is the LAST
/// statement, gated on [`should_hide_at_login`] and on nothing else:
///
/// * the marker — `LAUNCH_MARKER` present in `std::env::args_os()`;
/// * the setting — `Settings::start_at_login`, read from the config dir that
///   MANAGED STATE carries, exactly as `commands::tray::close_to_tray_setting`
///   reads it. Never `dirs::config_dir`: that call carries a pin asserting its
///   absence, and the two resolvers would have to agree forever;
/// * the tray — the CACHED [`crate::commands::tray::tray_install_outcome`] answer,
///   re-derived never. Re-probing is the gap ADR 0141 deferred and this design
///   leaves open; reading the cache is what makes the answer available at all this
///   early in startup.
///
/// ⚠ ORDERING, and it is the one thing here that can go wrong in a way no test in
/// this repository can see. The window-state plugin's reveal goes through
/// `run_on_main_thread`, which executes inline, so a `hide()` inside `setup()` may
/// be overridden by a queued `show()` — and the ordering that would prevent it is
/// the coincidence `lib.rs` already refuses to call a guarantee. The two rules that
/// follow are honoured rather than worked around: NO `hide()` in `RunEvent::Ready`
/// (that hands `grab_webview_key_focus` a hidden webview, which `lib.rs`'s comment
/// identifies as a panic path on macOS), and the testable contract is the DECISION
/// function, not the window. ADR 0141 is explicit that no test can assert the app
/// hides: *"No test asserts the app hides, and there cannot be one that means
/// anything."* The risk is written down in `docs/features/` instead.
pub(crate) fn apply_login_launch(handle: &tauri::AppHandle) {
    use tauri::Manager;
    use tauri_plugin_autostart::ManagerExt;

    // 1. THE MARKER. `args_os`, not `args`: a non-UTF-8 argv must not turn a login
    //    launch into a panic.
    let marker_present = std::env::args_os().any(|a| a == LAUNCH_MARKER);

    // 2. THE SETTING, from the config dir managed state carries.
    let config_dir = handle
        .state::<std::sync::Arc<crate::agent::SessionManager>>()
        .config_dir()
        .clone();
    let setting_on = crate::config::load_settings(&config_dir).start_at_login;

    // 3. THE OS SIDE, reconciled against the stored setting. This is STARTUP-time
    //    rather than toggle-time on purpose: `onSave` writes `settings.json` and
    //    never calls `apply()`, and the alternative — an immediate `apply()` behind
    //    a new `#[tauri::command]` — would add an IPC entry with no `invoke("…")`
    //    consumer, which `scripts/check-commands.sh` refuses by name. The cost is
    //    that the switch takes effect at the next login, and the Settings row copy
    //    has to say so.
    let manager = handle.autolaunch();
    // `unwrap_or(false)` is fail-toward-OFF, and that is the safe direction: an
    // error here is NOT read as "already enabled", so the reconcile writes the
    // stored answer rather than trusting a probe that refused.
    let os_enabled = manager.is_enabled().unwrap_or(false);
    if setting_on != os_enabled {
        debuglog::log(&format!(
            "autostart: settings.json says start_at_login={setting_on} but the OS says \
             {os_enabled} — reconciling the OS entry to the stored setting"
        ));
        // NAMED on the way out, not only in the mismatch notice above: when the
        // STORED answer is `false` this call REMOVES an OS login entry, and it
        // does so on every launch — the reconcile is gated on neither the marker
        // nor the setting, so a user who added Fulcrum to their login items by
        // hand and never opened the switch has that entry deleted here. That is
        // the recorded decision, not a bug (item 8 of
        // `docs/features/autostart-into-tray-known-gaps.md`), and this is the line
        // that makes it discoverable in the log.
        if !setting_on {
            debuglog::log(
                "autostart: removing the OS login entry — the stored setting is \
                 start_at_login=false, so a hand-added login item is taken back too",
            );
        }
        if let Err(reason) = apply(handle, setting_on) {
            debuglog::log(&format!(
                "autostart: could not reconcile the OS entry to {setting_on} ({reason}) — \
                 the Settings switch takes effect at the next login, if at all"
            ));
        }
    }

    // 4. THE HIDE. The conjunction is the ONLY gate on it: with the tray declined,
    //    `should_hide_at_login` is false and this `hide()` is unreachable.
    let tray = crate::commands::tray::tray_present(
        // DATA, not a `#[cfg]` — the same split `install` and `tray_host_present`
        // use, and for the same reason: `tray_present`'s `(false, _) => false` arm
        // is fail-closed on non-Linux, so a hard-coded `true` would silently
        // invert the platform half on macOS and a hard-coded `false` is wrong on
        // Linux.
        cfg!(target_os = "linux"),
        crate::commands::tray::tray_install_outcome(),
    );
    let platform_ok = hidden_launch_supported();
    if !should_hide_at_login(marker_present, setting_on, platform_ok, tray) {
        return;
    }
    match handle.get_webview_window("main") {
        Some(window) => match window.hide() {
            Ok(()) => debuglog::log(
                "autostart: login launch with the marker present — the window is hidden \
                 into the tray",
            ),
            Err(e) => debuglog::log(&format!(
                "autostart: could not hide the window on a login launch ({e}) — the window \
                 stays visible, which is the safe direction"
            )),
        },
        None => debuglog::log(
            "autostart: no `main` window to hide on a login launch — nothing was hidden",
        ),
    }
}

/// What a SECOND process handed over means for the running one: show the window.
///
/// The callback arrives from `tauri_plugin_single_instance::init`, whose bound is
/// `FnMut(&AppHandle<R>, Vec<String>, String)` — so the argv is an OWNED
/// `Vec<String>` at the call site and the slice is spelled `&args[..]`.
///
/// It BRANCHES on [`should_reveal_on_second_launch`] rather than ignoring its
/// answer, which is what gives that predicate a real caller and makes "the second
/// launch always reveals" a claim a test exercises rather than a comment.
pub(crate) fn reveal_on_second_launch(handle: &tauri::AppHandle, args: &[String]) {
    debuglog::log(&format!(
        "autostart: a second launch handed over {} arg(s) — revealing the running instance",
        args.len()
    ));
    if !should_reveal_on_second_launch(args) {
        return;
    }
    // The same reveal path the tray's left click and the macOS Dock `Reopen` arm
    // use, so the three doors cannot disagree about what "show the window" means.
    match crate::commands::window_state::raise_attention_window(handle.clone()) {
        Ok(()) => {}
        // Defensive, and UNREACHABLE today: `raise_attention_window` returns
        // `Ok(())` unconditionally — best-effort by contract — and logs each step
        // itself through `raise_trace`, so a reveal that fails is already in the
        // log and no `Err` can arrive here. Do not read this arm as evidence that
        // reveal failures are logged; it would only fire if that command became
        // fallible.
        Err(e) => debuglog::log(&format!("autostart: could not reveal ({e})")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── `should_hide_at_login`'s truth table ────────────────────────────────
    //
    // ONE input hides, and the four single-clause falsifications are FOUR
    // separate assertions rather than one loop: a future edit that drops a clause
    // must be named by the test that caught it, and a loop over four tuples names
    // only the tuple it failed on — not the clause that stopped holding.

    #[test]
    fn the_one_tuple_that_hides_has_all_four_clauses_true() {
        assert!(
            should_hide_at_login(true, true, true, true),
            "a marked login launch, the setting on, a supported platform and a tray \
             that is provably there are the only conditions under which the window stays hidden"
        );
    }

    #[test]
    fn no_marker_in_argv_shows_the_window() {
        assert!(
            !should_hide_at_login(false, true, true, true),
            "argv without LAUNCH_MARKER is a human launch — showing it is the whole point"
        );
    }

    #[test]
    fn the_setting_off_shows_the_window() {
        assert!(
            !should_hide_at_login(true, false, true, true),
            "the setting is default-OFF, so a marked launch on a machine that never \
             opted in must still show a window"
        );
    }

    #[test]
    fn an_unsupported_platform_shows_the_window() {
        assert!(
            !should_hide_at_login(true, true, false, true),
            "Linux registers the entry and SHOWS: a hidden launch there has no icon, \
             no Reopen analogue and no taskbar entry (ADR 0141)"
        );
    }

    #[test]
    fn no_tray_shows_the_window() {
        assert!(
            !should_hide_at_login(true, true, true, false),
            "hiding with no tray to come back to is the stranded user ADR 0141 \
             describes — the marker rule says a doubtful case shows"
        );
    }

    /// The false answer is TOTAL, not merely "one clause can be false": all four
    /// false is false, so nobody can read "every clause disagrees" as "hide
    /// anyway".
    #[test]
    fn all_four_false_is_not_a_hide() {
        assert!(
            !should_hide_at_login(false, false, false, false),
            "all four clauses false must show the window too — there is no reading \
             of this conjunction in which a bare absence hides anything"
        );
    }

    // ── `should_reveal_on_second_launch` ────────────────────────────────────
    //
    // Three argv shapes, so "the second launch always reveals" is a tested claim
    // rather than a comment. The third one is deliberately hostile: a
    // `--worker`-carrying argv must NOT change the answer, because the second
    // process's argv says nothing about the first process's visibility.

    #[test]
    fn an_empty_argv_still_reveals() {
        assert!(
            should_reveal_on_second_launch(&[]),
            "no argv is no reason to leave a human looking at nothing"
        );
    }

    #[test]
    fn a_marked_argv_still_reveals() {
        let args = vec!["/usr/bin/archimedes".to_string(), LAUNCH_MARKER.to_string()];
        assert!(
            should_reveal_on_second_launch(&args),
            "the marker in the SECOND process's argv describes a process that never \
             reached `Builder::run`, so it carries no information about this one"
        );
    }

    #[test]
    fn an_unrelated_argv_still_reveals() {
        let args = vec!["--worker".to_string(), "/some path/空间".to_string()];
        assert!(
            should_reveal_on_second_launch(&args),
            "a foreign flag must not change the answer — that is the discriminator \
             this design explicitly does not claim to have"
        );
    }

    // ── `LAUNCH_MARKER`'s shape ─────────────────────────────────────────────
    //
    // Not its value: the value is a build-time contract with the OS login entry,
    // and the shape is the invariant that keeps the AppImage failure impossible.

    #[test]
    fn the_marker_is_a_flag_and_never_a_path() {
        assert!(!LAUNCH_MARKER.is_empty());
        assert!(
            LAUNCH_MARKER.starts_with("--"),
            "a long-form flag, the shape `main.rs`'s own `--worker` check uses"
        );
        // The AppImage failure, pinned: an argv0-shaped marker (a path) would be
        // re-read by `main.rs` after a relaunch, because that path spawns
        // `$APPIMAGE` with argv forwarded verbatim.
        assert!(
            !LAUNCH_MARKER.contains('/') && !LAUNCH_MARKER.contains('\\'),
            "no path separator: an argv0-shaped marker comes back as a headless \
             Worker after an AppImage relaunch"
        );
    }

    // ── `hidden_launch_supported` ───────────────────────────────────────────
    //
    // Its value IS a fact about the host, so it is asserted per host rather than
    // as one number: the `cfg!` pair makes the test host-independent — it asserts
    // the right answer wherever it runs, so it runs everywhere — and each answer
    // comes from a `#[cfg]` attribute rather than from the predicate's own `cfg!`,
    // so inverting that `cfg!` reddens the test instead of quietly agreeing with
    // itself. (The type is still pinned too, which is what makes the two
    // attributes exhaustive rather than merely checked on the two platforms named
    // here.)
    //
    // ⚠ WHAT THIS DOES **NOT** COVER: the truth-table tests above feed
    // `platform_ok` as a PARAMETER, so they constrain `should_hide_at_login`'s
    // conjunction and say nothing about this function's return value. They cannot
    // be cited as covering it, and before the assertion below existed nothing in
    // this file reddened if the predicate inverted.

    #[test]
    fn the_platform_answer_is_a_boolean_and_nothing_else() {
        let _: bool = hidden_launch_supported();

        #[cfg(any(target_os = "macos", windows))]
        assert!(
            hidden_launch_supported(),
            "macOS and Windows are the two platforms the hidden login launch is \
             built for: a tray icon exists to come back to, so the conjunction's \
             platform clause is TRUE here"
        );
        #[cfg(not(any(target_os = "macos", windows)))]
        assert!(
            !hidden_launch_supported(),
            "Linux registers the login entry and SHOWS: stock GNOME / Ubuntu / \
             i3bar / dwm own no SNI host, so a hidden launch there is \
             unrecoverable by construction (ADR 0141)"
        );
    }
}
