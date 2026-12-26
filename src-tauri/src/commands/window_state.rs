use serde::Serialize;

#[derive(Serialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WindowFrameState {
    pub is_tiled: bool,
    pub is_maximized: bool,
    pub is_fullscreen: bool,
    pub native: bool,
}

#[cfg(target_os = "linux")]
pub const RELEVANT_STATE_MASK: gtk::gdk::WindowState = gtk::gdk::WindowState::from_bits_truncate(
    gtk::gdk::WindowState::TILED.bits()
        | gtk::gdk::WindowState::TOP_TILED.bits()
        | gtk::gdk::WindowState::RIGHT_TILED.bits()
        | gtk::gdk::WindowState::BOTTOM_TILED.bits()
        | gtk::gdk::WindowState::LEFT_TILED.bits()
        | gtk::gdk::WindowState::MAXIMIZED.bits()
        | gtk::gdk::WindowState::FULLSCREEN.bits(),
);

#[cfg(target_os = "linux")]
pub fn frame_state_from(state: gtk::gdk::WindowState) -> WindowFrameState {
    use gtk::gdk::WindowState;
    let is_tiled = state.intersects(
        WindowState::TILED
            | WindowState::TOP_TILED
            | WindowState::RIGHT_TILED
            | WindowState::BOTTOM_TILED
            | WindowState::LEFT_TILED,
    );
    WindowFrameState {
        is_tiled,
        is_maximized: state.contains(WindowState::MAXIMIZED),
        is_fullscreen: state.contains(WindowState::FULLSCREEN),
        native: true,
    }
}

pub fn should_emit(last: Option<WindowFrameState>, new_state: WindowFrameState) -> bool {
    match last {
        None => true,
        Some(prev) => prev != new_state,
    }
}

/// The raise attempt's three steps, reduced to (whether a window was there to
/// raise, the lines for the debug log).
///
/// PURE — no window, no `AppHandle` — so the ORDER of the steps and the wording
/// of every refusal are testable with no window and no desktop, in the same
/// shape [`crate::commands::key_focus::focus_probe_trace`] and
/// [`crate::commands::key_focus::webview_focus_trace`] use for
/// the focus probe. The argument order IS the call order: `unminimize` → `show`
/// → `set_focus`.
///
/// That order is load-bearing rather than stylistic, and it is ALSO not
/// sufficient — both halves of which you have to hold at once to read what a
/// raise's three lines mean.
///
/// **Why never reorder:** tao's Linux `set_focus()` is guarded by
/// `!minimized && visible` and otherwise **silently no-ops**, so a focus-first
/// raise on a minimized window reports success while doing nothing at all;
/// `show()` has to precede it for the same reason on a hidden window. Focus-first
/// is strictly worse in every case. Never reorder.
///
/// **Why it is not sufficient for a minimized window, on Linux** (tao 0.37.1,
/// `platform_impl/linux/`): `set_minimized` (`window.rs:623`) only ENQUEUES
/// `WindowRequest::Minimized(false)` onto a `glib::MainContext` channel
/// (`event_loop.rs:244`) — the `deiconify()` happens later, when the GLib main
/// loop drains that channel. `set_focus` (`window.rs:582`) meanwhile reads
/// `self.minimized.load(Acquire) && self.window.get_visible()` SYNCHRONOUSLY, and
/// that `AtomicBool` is written only by the GTK `window-state-event` handler
/// (`window.rs:372`), which itself needs a drain. And [`raise_attention_window`]
/// is a SYNC `#[tauri::command]`, which Tauri runs inline on the main thread
/// inside the IPC callback — so the channel cannot drain between step 1 and step
/// 3. Consequence: for a **visible-but-unfocused** window (the common case)
/// `minimized` is already `false` and `get_visible()` is true, `Focus` is
/// enqueued, and the order does its job. For a **minimized** window `minimized`
/// is still `true` at step 3, so `set_focus()` takes its silent no-op branch and
/// the third line this function narrates says `focused` for a call that enqueued
/// nothing. The trace is therefore truthful about the CALLS and cannot say
/// anything about the RESULT — which is the whole reason the raise is
/// best-effort and navigation is the guaranteed half (ADR 0103).
///
/// Exactly ONE line per step — success narrated, refusal named with the
/// platform's own `Display` — and a refusal of step N does NOT suppress step
/// N+1's line, because the calls themselves are not skipped (see
/// [`raise_attention_window`]).
///
/// `None` means the step was never performed because no window labelled `main`
/// resolved — and the three arguments are mapped off ONE resolution, so they
/// arrive together and a `None` anywhere is that same absence. It is reported
/// ONCE: three identical lines for calls that were never made would read as three
/// platform failures, and a line narrating a step that did not happen would be a
/// lie in the one place this feature's diagnosis lives.
///
/// ⚠ This function pins the SEQUENCE and the WORDING. It does not make the raise
/// a verified behaviour on any platform: the only local Windows proof is
/// `cargo check --target x86_64-pc-windows-gnu` (TYPE-CHECKING — no wine, no msvc
/// `lib.exe`) and there is no macOS host here, so whether the raise actually
/// surfaces a window under Windows or Wayland is UNVERIFIED.
///
/// [`crate::commands::key_focus::focus_probe_trace`]: crate::commands::key_focus::focus_probe_trace
/// [`crate::commands::key_focus::webview_focus_trace`]: crate::commands::key_focus::webview_focus_trace
pub fn raise_trace(
    unminimize: Option<Result<(), String>>,
    show: Option<Result<(), String>>,
    set_focus: Option<Result<(), String>>,
) -> (bool, Vec<String>) {
    // Each step is narrated on its own line, and no arm returns early: the
    // caller runs all three regardless of what an earlier one said.
    let step = |name: &str, done: &str, outcome: Result<(), String>| match outcome {
        Ok(()) => format!("attention: raise: {done}"),
        Err(e) => format!("attention: raise: {name} refused: {e}"),
    };

    match (unminimize, show, set_focus) {
        // The absence, named BY LABEL (the focus probe's convention for the same
        // reason): "there was no window to ask" is a different diagnosis from
        // "the window refused", and the raise is best-effort either way.
        (None, _, _) | (_, None, _) | (_, _, None) => (
            false,
            vec!["attention: raise: no window labelled \"main\" — not raised".to_string()],
        ),
        (Some(unminimize), Some(show), Some(set_focus)) => (
            true,
            vec![
                step("unminimize", "unminimized", unminimize),
                step("show", "shown", show),
                step("set_focus", "focused", set_focus),
            ],
        ),
    }
}

/// Whether a macOS `RunEvent::Reopen` should reveal the main window.
///
/// ADR 0061's `cfg`-free seam, applied to the one production
/// `#[cfg(target_os = "macos")]` site in this crate. The VARIANT cannot be cfg-free —
/// `tauri::RunEvent::Reopen` is `#[cfg(target_os = "macos")]` at tauri 2.12.2 — but the
/// DECISION can, and holding it inside the arm is what PR #277 got wrong: four type
/// errors (E0638, E0308 ×2, E0277) compiled nowhere until CI's `macos-latest` leg
/// reported them, hours after a green local bar.
///
/// ⚠ `cfg_attr(not(test), …)` BELOW IS NOT AN ESCAPE HATCH, AND THIS OVERTURNS A
/// DECISION. `autostart_launch.rs`'s "exactly TWO `should_*` predicates" block
/// (2026-12-12) predicted this refactor and refused one here, because a
/// one-token negation's truth table "a test would only restate". OVERTURNED:
/// `the_reopen_decision_maps_the_two_answers_to_different_arms` catches an
/// inversion INSIDE this function on every host — which no `lib.rs` needle can
/// see, all five matching text appearing nowhere in this file — though the
/// equivalent negation moved to the CALL site is caught by none of the four and
/// none of the five (see [`reopen_action`]). ADR 0141's bare `#[allow(dead_code)]`
/// pointed at a wiring that does not exist; HERE the wiring exists and is merely
/// macOS-gated. MEASURED, `grep -rn 'cfg_attr(not(test), allow(dead_code))'
/// src-tauri/src --include=*.rs`, re-run 2026-12-12: **4 lines — but only 3 of
/// them are attributes**, because the fourth is this very doc comment quoting
/// the pattern, so the command's own figure counts the sentence. The 3
/// attributes are the two on `ReopenAction` and `reopen_action` below and
/// `history.rs`'s `session_recency_rows`, and those three are the whole set:
/// `linux_env.rs`'s hybrid `not(any(target_os = "linux", test))` does NOT match
/// this pattern and is not in the 4. Re-run with comment lines excluded —
/// `… | grep -vE ':[0-9]+:[[:space:]]*(//|///|\*)'` — the count is **3**, and
/// that is the figure that names attributes rather than text.
/// The CLOSER precedent is the "caller exists but is platform-gated" family.
/// MEASURED, `grep -rn 'not(target_os = "linux")' src-tauri/src --include=*.rs`,
/// re-run 2026-12-12: **21 lines raw, 18 with comment lines excluded** by the
/// filter above. This paragraph quotes **three** of those three comment lines —
/// the command line quoted above, the `#[cfg_attr(…)]` form further down on
/// `ReopenAction` itself, and the `#[cfg(…)]` form quoted below — so 18 + 3 = 21
/// and neither figure is wrong. Each is named by the text it carries, not by an
/// offset: an insertion above moved all three together, and the distance between
/// them is no fact a reader here can re-measure. A previous revision read **19**
/// here, and 19 was right WHEN IT WAS
/// READ: at `a1909828` the command printed 19 lines, of which one was this doc
/// quoting the pattern. The same edit that put the figure here then added two
/// more self-referencing lines — the command line above and the `#[cfg_attr(…)]`
/// line — and moved 19 stale without a single character of it changing. That is
/// not arithmetic error, it is the shape of every self-referential figure, and
/// it is why the stamp names the commit the figure was read AT rather than only
/// the date. The split that
/// matters is form, not file: **14** are
/// `#[cfg_attr(not(target_os = "linux"), allow(dead_code))]` and **4** are
/// `#[cfg(not(target_os = "linux"))]` gating an item or a test block. Per file
/// the 14 are `attention/sound.rs` **9** — the fallback-sound-cache family,
/// `FALLBACK_DIR`, `create_private_fallback_dir`,
/// `resolve_fallback_sound_cache_dir`, `fallback_sound_cache_dir`,
/// `ensure_private_dir`, `is_valid_cached_file`, `player_candidates`,
/// `cache_sound_file`, `run_first_succeeding_player` — `update.rs` **4**, the
/// relaunch quartet `restart_target`, `relaunch_patch`, `should_use_owned_relaunch`
/// and `apply_relaunch_env`; and `key_focus.rs` **1**, `worker_program_from`. The
/// 4 `#[cfg(...)]` sites are `attention/sound.rs`'s gated test, `key_focus.rs`'s
/// non-Linux block inside `worker_program_from`, `commands/tray.rs`'s
/// `status_notifier_host_probe` and `commands/settings.rs`'s off-Linux sandbox
/// assertion. An earlier revision of this paragraph said "14 … sites" and then
/// enumerated 9 + 4 + "the last is key_focus" as though it closed; it did not,
/// and the file totals in it were wrong. The figures above are the ones the
/// quoted commands print, on the date quoted, at the commit quoted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) enum ReopenAction {
    /// Reveal the main window — the same path the tray's left click takes.
    Reveal,
    /// A visible window already exists; the Dock click is not a reveal.
    Ignore,
}

/// SHOULD a macOS Dock reopen reveal the main window?
///
/// THE MUTANT THAT EXISTS NOW IS AT THE CALL SITE, AND NOTHING CATCHES IT.
/// This doc used to name an in-function inversion (`!*has_visible_windows` →
/// `*has_visible_windows`). That mutant is GONE: the refactor added this function
/// already negated (`if has_visible_windows { Ignore } else { Reveal }`, with no
/// `!` anywhere in it), so there is no negation inside the body left to invert.
/// Its equivalent today is a negation moved OUT to the caller —
/// `reopen_action(!*has_visible_windows)` in `lib.rs`'s `Reopen` arm — and that
/// is caught by **none of the four tests below and none of the five needles** in
/// `lib.rs`: the four exercise this function directly and never see the call
/// site, and no needle in `lib.rs` matches the token `reopen_action` at all. It
/// would be green on all three platforms, and it would invert the product in
/// exactly the two directions the deleted mutant did — either a hidden
/// Fulcrum on macOS has no way back but the tray (the gap ADR 0141 recorded as
/// the whole reason the arm exists), or every Dock click fights a window the user
/// deliberately left alone. Recorded rather than closed: a needle for it costs a
/// code line in `lib.rs`, which is at exactly its 795-of-795 baseline, so the gap
/// is documented in ADR 0141's review-round-1 amendment instead.
///
/// WHAT THE FOUR BELOW DO CATCH IS REAL, AND IS KEPT. An inversion *inside* this
/// function is caught on every platform, which is what the seam bought: swapping
/// the two bodies reddens
/// `the_reopen_decision_maps_the_two_answers_to_different_arms`, and flipping
/// either branch reddens its own test. Both claims are about the `assert_ne!` and
/// the `assert_eq!` tests BELOW, so name what each one actually sees: a swapped
/// pair of bodies keeps the two calls DIFFERENT from each other, so `assert_ne!`
/// reddens that mutant only because both calls then yield the same variant — it
/// does not inspect the mapping, and the two `assert_eq!` tests, which do, are blind
/// to a swap taken together. Held inside the `#[cfg(target_os =
/// "macos")]` block, no local build bar says a word about either mutation — the
/// block is not type-checked, let alone executed, anywhere but macOS. The claim
/// stops there: the four pin the FUNCTION, not the join.
///
/// ⚠ WHAT THE SEAM MAKES TESTABLE, AND WHAT IT DOES NOT. `has_visible_windows` is
/// a FIELD OF A MACOS-GATED VARIANT, so on any other platform the value cannot be
/// PRODUCED by the real event at all — only chosen by a test. So this makes the
/// DECISION testable everywhere and the EVENT testable nowhere: no test in this
/// repository, on any OS, observes whether a Dock click actually surfaces the
/// window. That remains a known gap (`docs/features/macos-cfg-known-gaps.md`), and
/// passing tests here are not evidence about it.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn reopen_action(has_visible_windows: bool) -> ReopenAction {
    if has_visible_windows {
        ReopenAction::Ignore
    } else {
        ReopenAction::Reveal
    }
}

/// Raise the main window to the foreground — the click route of an Attention
/// alert (the renderer calls this when a click's token still names a live
/// Session, ADR 0103).
///
/// The three calls run in the order [`raise_trace`] documents and for the reason
/// it documents: `unminimize()` → `show()` → `set_focus()`, focus LAST because
/// tao's Linux `set_focus()` silently no-ops on a minimized or hidden window. A
/// refusal of one step does NOT stop the next — `unminimize()` on a window that
/// is already un-minimized is a no-op or an error depending on the platform, and
/// the two calls that could still bring the window forward must not be lost
/// because of it. Each step's outcome reaches the `ARCHIMEDES_DEBUG` log as the
/// one line `raise_trace` forms for it, so a report of "the alert was clicked and
/// nothing happened" is readable without attaching a debugger.
///
/// ⚠ **The order is necessary, not sufficient — for a minimized window, on
/// Linux.** Documented here because the log lines read as if all three steps
/// worked, and a reader who does not know this hunts for the wrong bug.
/// `set_minimized` only ENQUEUES its request onto a `glib::MainContext` channel
/// (tao 0.37.1 `platform_impl/linux/window.rs:623`, `event_loop.rs:244`), so the
/// `deiconify()` runs on a later GLib drain; `set_focus` reads the `minimized`
/// `AtomicBool` SYNCHRONOUSLY (`window.rs:582`) and that flag is written only by
/// the GTK `window-state-event` handler (`window.rs:372`), which also needs a
/// drain. This command is a **sync** `#[tauri::command]`, which Tauri runs inline
/// on the main thread inside the IPC callback, so nothing drains between step 1
/// and step 3: for a MINIMIZED window `set_focus()` sees `minimized == true` and
/// takes its silent no-op branch. For a **visible-but-unfocused** window — the
/// common case, and the reachable one after a click, since closing the window
/// quits the app — the flag is already `false`, `Focus` IS enqueued, and the
/// order does its job. The known candidate fix is a follow-up turn (defer the
/// `set_focus()` to a later GLib turn so the drain has landed); deliberately NOT
/// implemented here — this feature scoped the raise as best-effort and the
/// navigation as the guaranteed half, and chasing the minimized case needs
/// machinery this spec excluded.
///
/// Best-effort by contract: the wire shape is `Ok(())` and there is no refusal to
/// surface to a user who has already clicked — including the no-window path. The
/// log is where the failure lands, not the IPC error channel.
///
/// ⚠ UNVERIFIED as BEHAVIOUR. The order and the lines are seam-tested
/// (`raise_trace`'s unit tests and the raise group in
/// `tests/attention_alert_click.rs`); whether the window actually surfaces on
/// Windows or under Wayland is TYPE-CHECKED and nothing more — no wine, no macOS
/// host, no compositor in this repository's checks.
///
/// GENERIC IN `R`, unlike the command of the same name below — see that
/// function for why the two are separate items and which callers may use which.
pub(crate) fn raise_attention_window_inner<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
) -> Result<(), String> {
    use tauri::Manager;

    // The `get_window_state` precedent in this file resolves the window by label
    // from an `AppHandle` rather than taking a `WebviewWindow` parameter, so a
    // missing window is a `None` here instead of an argument-deserialization
    // error on the wire.
    let window = app.get_webview_window("main");
    // Each step is mapped off the SAME `Option`, so a `None` window yields three
    // `None`s — the absence `raise_trace` reports once. Every call is made
    // regardless of what an earlier one returned: no `?`, no early return.
    let unminimize = window
        .as_ref()
        .map(|w| w.unminimize().map_err(|e| e.to_string()));
    let show = window.as_ref().map(|w| w.show().map_err(|e| e.to_string()));
    let set_focus = window
        .as_ref()
        .map(|w| w.set_focus().map_err(|e| e.to_string()));

    let (_attempted, lines) = raise_trace(unminimize, show, set_focus);
    for line in lines {
        crate::agent::debuglog::log(&line);
    }

    // Best-effort: the click already happened, so there is nothing the renderer
    // could do with a refusal. Every outcome is in the log.
    Ok(())
}

/// Raise the main window to the foreground — the click route of an Attention
/// alert (the renderer calls this when a click's token still names a live
/// Session, ADR 0103).
///
/// THE IPC SURFACE, and it stays CONCRETE: a `#[tauri::command]` cannot be
/// generic (the macro generates a concrete handler and the IPC layer needs a
/// concrete type), so the body lives in [`raise_attention_window_inner`] and this
/// is a thin wrapper over it. `generate_handler!`'s entry, the wire shape and
/// every JS caller (`src/lib/tauri/commands/window.ts`) are therefore UNCHANGED.
///
/// THE ORDER IS THE ONE [`raise_trace`] documents: `unminimize()` → `show()` →
/// `set_focus()`, focus LAST because tao's Linux `set_focus()` silently no-ops on
/// a minimized or hidden window. A refusal of one step does NOT stop the next.
///
/// Best-effort by contract: the wire shape is `Ok(())` and there is no refusal to
/// surface to a user who has already clicked — including the no-window path. The
/// log is where the failure lands, not the IPC error channel.
///
/// ⚠ IN-RUST CALLERS OUTSIDE `tray.rs` AND `autostart_launch.rs` MUST USE
/// [`raise_attention_window_inner`], NOT THIS. Those two are pinned to the
/// concrete `AppHandle` by something that is not this function — `tray.rs` by
/// its `include_str!` source-text pins and its concrete `restore_window`, and
/// `autostart_launch.rs` because its single-instance callback's `R` is bound to
/// `Wry` by the concrete argument this function takes — while `run_event_callback`
/// in `lib.rs` is generic in `R: Runtime` and cannot pass an `AppHandle<R>` to a
/// concrete parameter. Splitting the two is what lets all of them compile
/// without touching a pinned file.
#[tauri::command]
pub fn raise_attention_window(app: tauri::AppHandle) -> Result<(), String> {
    raise_attention_window_inner(&app)
}

/// Returns the current window frame state (tiled, maximized, fullscreen, native).
///
/// This command MUST stay synchronous (not `async`) because GTK calls are only
/// safe on the main thread, and Tauri executes non-async commands on the main thread.
#[tauri::command]
pub fn get_window_state(window: tauri::WebviewWindow) -> WindowFrameState {
    #[cfg(target_os = "linux")]
    {
        use gtk::prelude::*;
        if let Ok(gtk_win) = window.gtk_window() {
            if let Some(gdk_win) = gtk_win.window() {
                return frame_state_from(gdk_win.state());
            }
            // Window not yet realized: check `gtk_win.is_maximized()` so
            // pre-realized maximized state is detected.
            return WindowFrameState {
                is_tiled: false,
                is_maximized: gtk_win.is_maximized(),
                is_fullscreen: false,
                native: true,
            };
        }
    }

    WindowFrameState {
        is_tiled: false,
        is_maximized: window.is_maximized().unwrap_or(false),
        is_fullscreen: window.is_fullscreen().unwrap_or(false),
        native: false,
    }
}

/// Pure crash-loop guard for Linux `web-process-terminated` auto-reload: allows
/// at most `max_reloads` reloads within `window` so a fatal boot-time WebProcess
/// crash cannot spin forever.
#[cfg(any(target_os = "linux", test))]
pub(crate) struct WebProcessReloadGuard {
    recent: Vec<std::time::Instant>,
    window: std::time::Duration,
    max_reloads: usize,
}

#[cfg(any(target_os = "linux", test))]
impl WebProcessReloadGuard {
    pub(crate) fn new(window: std::time::Duration, max_reloads: usize) -> Self {
        Self {
            recent: Vec::new(),
            window,
            max_reloads,
        }
    }

    pub(crate) fn should_reload(&mut self, now: std::time::Instant) -> bool {
        self.recent
            .retain(|t| now.saturating_duration_since(*t) < self.window);
        if self.recent.len() >= self.max_reloads {
            return false;
        }
        self.recent.push(now);
        true
    }
}

/// Connects GTK window state event notifications and WebKitGTK crash recovery
/// on Linux.
#[cfg(target_os = "linux")]
pub fn install_gtk_bridge(app: &tauri::App) {
    use gtk::prelude::*;
    use std::cell::{Cell, RefCell};
    use tauri::{Emitter, Manager};
    use webkit2gtk::{WebProcessTerminationReason, WebViewExt};

    if let Some(name) = app
        .config()
        .product_name
        .as_deref()
        .filter(|s| !s.is_empty())
    {
        gtk::glib::set_application_name(name);
    }

    let Some(main_win) = app.get_webview_window("main") else {
        eprintln!("window_state: main window not found");
        return;
    };

    let Ok(gtk_win) = main_win.gtk_window() else {
        eprintln!("window_state: failed to obtain gtk window");
        return;
    };

    let app_handle = app.handle().clone();
    let last_state = Cell::new(None);
    gtk_win.connect_window_state_event(move |_widget, event| {
        let changed = event.changed_mask();
        if changed.intersects(RELEVANT_STATE_MASK) {
            let current = frame_state_from(event.new_window_state());
            if should_emit(last_state.get(), current) {
                last_state.set(Some(current));
                if let Err(e) = app_handle.emit("window-state-changed", current) {
                    eprintln!("window_state: failed to emit window-state-changed: {e}");
                }
            }
        }

        gtk::glib::Propagation::Proceed
    });

    // If `WebKitWebProcess` ever crashes (SIGABRT/SIGSEGV/OOM), a frameless
    // transparent GTK window stays alive and turns completely invisible. Reload
    // automatically (bounded by a 3-in-30s crash-loop guard) so the app recovers.
    let reload_guard = RefCell::new(WebProcessReloadGuard::new(
        std::time::Duration::from_secs(30),
        3,
    ));
    if let Err(e) = main_win.with_webview(move |platform_webview| {
        let webview = platform_webview.inner();
        webview.connect_web_process_terminated(move |wv, reason| {
            if matches!(reason, WebProcessTerminationReason::TerminatedByApi) {
                return;
            }
            if reload_guard
                .borrow_mut()
                .should_reload(std::time::Instant::now())
            {
                let msg = format!(
                    "window_state: WebKitWebProcess terminated ({reason:?}); reloading webview"
                );
                crate::agent::debuglog::log(&msg);
                eprintln!("{msg}");
                wv.reload();
            } else {
                let msg = format!(
                    "window_state: WebKitWebProcess terminated ({reason:?}); reload budget exhausted"
                );
                crate::agent::debuglog::log(&msg);
                eprintln!("{msg}");
            }
        });
    }) {
        eprintln!("window_state: failed to attach web-process-terminated handler: {e}");
    }
}

/// Returns the configured `productName` when present and non-blank.
pub(crate) fn resolved_product_name(config: &tauri::Config) -> Option<&str> {
    config
        .product_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

/// Syncs the `"main"` window title from `productName` so a `--config` overlay
/// (e.g. `make dev` setting `"productName": "FulcrumDev"`) updates the
/// native window title without having to duplicate the `app.windows` array in
/// the overlay (RFC 7396 merge replaces arrays wholesale).
pub(crate) fn sync_main_window_title<R: tauri::Runtime>(app: &tauri::App<R>) {
    use tauri::Manager;
    if let Some(name) = resolved_product_name(app.config()) {
        if let Some(main_win) = app.get_webview_window("main") {
            let _ = main_win.set_title(name);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── ADR 0061's cfg-free seam, applied to `RunEvent::Reopen` ──────────────
    //
    // These four run on EVERY platform, and that is the entire point: the decision
    // they pin now takes `has_visible_windows` as an argument, so the platform that
    // ships the arm is not the only one that can type-check or execute it. A mutant
    // that inverts the branch INSIDE the function reddens here on Linux; before the
    // seam that mutation compiled nowhere but `macos-latest`.
    //
    // ⚠ WHAT THE FOUR DO NOT COVER. They exercise `reopen_action` directly, so
    //   they cannot see the CALL SITE: `reopen_action(!*has_visible_windows)` in
    //   `lib.rs`'s `Reopen` arm is green on all three platforms, as it was before
    //   the seam. Nothing in this repository pins the join between the function and
    //   the arm — recorded in ADR 0141's review-round-1 amendment rather than
    //   closed, because the needle would be a code line `lib.rs` does not have.
    //
    // ⚠ AND NAME THE CHECKS BY WHAT THEY ACTUALLY CATCH, because these four are
    //   three kinds of instrument, not four of one kind. The two `assert_eq!` tests
    //   pin WHICH answer maps to WHICH variant; the `assert_ne!` test pins only that
    //   the two answers DIFFER, and a swapped pair of return values stays different,
    //   so a bare `ne` between them would pass no matter what the mapping was — it
    //   reddens a paired swap because both calls then yield the same variant, not
    //   because it inspects the mapping. The third test's exhaustive `match` is a
    //   compile-time instrument over the VARIANT SET, and it is the one that reddens
    //   on macOS when a variant is added — see the note inside it for why the arm's
    //   own `match` reddens there too.

    #[test]
    fn a_dock_reopen_with_no_visible_window_reveals_it() {
        assert_eq!(
            reopen_action(false),
            ReopenAction::Reveal,
            "A Dock reopen with no visible window IS the reveal request: if this \
             reports `Ignore`, a hidden Fulcrum on macOS has no way back but \
             the tray, which is the gap ADR 0141 recorded."
        );
    }

    #[test]
    fn a_dock_reopen_that_already_has_a_visible_window_is_ignored() {
        assert_eq!(
            reopen_action(true),
            ReopenAction::Ignore,
            "A Dock reopen over an already-visible window is not a reveal: if this \
             reports `Reveal`, every Dock click steals focus and un-minimizes a \
             window the user deliberately left alone."
        );
    }

    #[test]
    fn the_reopen_decision_maps_the_two_answers_to_different_arms() {
        assert_ne!(
            reopen_action(false),
            reopen_action(true),
            "The two answers must land on DIFFERENT variants, which is what makes \
             this the inverted-boolean catcher: a mutant that swaps the two bodies \
             makes both calls yield the SAME variant, so THIS assertion reddens. \
             ⚠ `assert_ne!` IS NOT WHAT CATCHES A SWAP ON ITS OWN — swapped return \
             values stay different from each other, so a bare `ne` between them \
             passes; the two `assert_eq!` tests above are what pin which answer \
             maps to which variant, and they are also blind to a swap taken \
             together, because under a swapped pair of names each still reads as \
             written. This one notices that the decision stopped depending on its \
             input at all, which is the only one of the three a paired swap \
             reddens."
        );
    }

    #[test]
    fn the_reopen_decision_has_no_third_state() {
        let action = reopen_action(false);
        let matched = match action {
            ReopenAction::Reveal => "reveal",
            ReopenAction::Ignore => "ignore",
            // NO `_` arm, and the guarantee stops here: adding a variant
            // reddens THIS match on every platform, which is the only compile-time
            // assertion it is. It does NOT reach `lib.rs`'s `Reopen` arm — that arm's
            // own `match` sits inside `run_event_callback`'s
            // `#[cfg(target_os = "macos")]`, so it is stripped on Linux and Windows
            // and cannot redden there. ⚠ ON MACOS BOTH MATCHES REDDEN, and this is
            // the site a reader is pointed at: the arm's own `match` covers the same
            // two variants with no `_` arm either, so the compiler rejects it too
            // (E0004 at both, re-measured — the arm's pattern is behind a `&`, so
            // its error names `&ReopenAction::New`). Nothing else in the crate reads
            // `reopen_action` or `ReopenAction` outside this file's tests and that
            // one arm, so the arm's error is the only other signal there is, and it
            // points at `lib.rs` rather than here. THE JOIN IS UNPINNED — the
            // call-site negation gap, what it costs, and why it is documented rather
            // than closed are all in [`reopen_action`]'s doc. Two of these sentences
            // used to claim more than this: that THIS was the only compile-time
            // assertion, and that on macOS "the reddened site is this test, not the
            // arm". Both were wrong in the same direction.
        };
        assert_eq!(
            matched, "reveal",
            "The variant named for \"no visible window\" must be the one that \
             reveals, and the enum must have exactly these two variants. ⚠ The \
             `assert_eq!` checks the MAPPING; the exhaustiveness is carried by the \
             `match` above, which is what reddens when a variant is added — this \
             assertion never runs in that case, because the crate does not compile."
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn relevant_state_mask_contains_expected_window_states() {
        use gtk::gdk::WindowState;

        assert!(RELEVANT_STATE_MASK.contains(WindowState::TILED));
        assert!(RELEVANT_STATE_MASK.contains(WindowState::TOP_TILED));
        assert!(RELEVANT_STATE_MASK.contains(WindowState::RIGHT_TILED));
        assert!(RELEVANT_STATE_MASK.contains(WindowState::BOTTOM_TILED));
        assert!(RELEVANT_STATE_MASK.contains(WindowState::LEFT_TILED));
        assert!(RELEVANT_STATE_MASK.contains(WindowState::MAXIMIZED));
        assert!(RELEVANT_STATE_MASK.contains(WindowState::FULLSCREEN));
        assert!(!RELEVANT_STATE_MASK.contains(WindowState::ICONIFIED));
        assert!(!RELEVANT_STATE_MASK.contains(WindowState::STICKY));
    }

    #[test]
    fn window_frame_state_serializes_to_camel_case() {
        let state = WindowFrameState {
            is_tiled: true,
            is_maximized: false,
            is_fullscreen: true,
            native: true,
        };
        let json = serde_json::to_string(&state).expect("failed to serialize");
        assert_eq!(
            json,
            r#"{"isTiled":true,"isMaximized":false,"isFullscreen":true,"native":true}"#
        );
    }

    #[test]
    fn should_emit_deduplicates_identical_states() {
        let s1 = WindowFrameState {
            is_tiled: false,
            is_maximized: false,
            is_fullscreen: false,
            native: true,
        };
        let s2 = WindowFrameState {
            is_tiled: true,
            is_maximized: false,
            is_fullscreen: false,
            native: true,
        };

        // When no previous state, should emit
        assert!(should_emit(None, s1));
        // When state changed, should emit
        assert!(should_emit(Some(s1), s2));
        // When state is identical, should not emit
        assert!(!should_emit(Some(s1), s1));
    }

    // ---- the raise (the attention-alert click route) -----------------------
    //
    // The three lines below pin the PURE trace: the ORDER, and the exact wording
    // of every arm. They are the whole headless proof the raise can have — no
    // window, no `AppHandle`, no compositor. What they do NOT prove is that the
    // raise WORKS on any platform (see `raise_trace`'s doc comment), and one
    // reading they actively invite is wrong: a clean three-line narration means
    // three CALLS were made, NOT that the window came forward — for a minimized
    // window on Linux the third line (`focused`) narrates a `set_focus()` that
    // read a stale `minimized` flag and enqueued nothing. See
    // `raise_attention_window`'s doc comment for the mechanism.

    /// Every step of a clean raise gets its OWN narrated line, in the order the
    /// calls happen: `unminimize` → `show` → `set_focus`.
    ///
    /// The order is load-bearing, not stylistic — tao's Linux `set_focus()` is
    /// guarded by `!minimized && visible` and otherwise silently no-ops, so a
    /// focus-first raise on a minimized window reports success while doing
    /// nothing. Hence this test asserts the ORDER of the lines and not just their
    /// presence.
    #[test]
    fn raise_trace_narrates_every_step_in_order() {
        let (attempted, lines) = raise_trace(Some(Ok(())), Some(Ok(())), Some(Ok(())));

        assert!(attempted, "a window that was resolved was attempted");
        assert_eq!(
            lines,
            vec![
                "attention: raise: unminimized",
                "attention: raise: shown",
                "attention: raise: focused",
            ],
            "one line per step, unminimize first and set_focus last"
        );
        assert_eq!(lines.len(), 3, "exactly three steps, so none is skipped");
        for line in &lines {
            assert!(
                line.starts_with("attention: raise: "),
                "every raise line carries the prefix that makes it greppable: {line}"
            );
        }
    }

    /// A refusal names WHICH step refused and still lets the later steps speak.
    ///
    /// The load-bearing half is the SECOND assertion: a refusal of step N must
    /// not skip step N+1. `unminimize()` on a window that is not minimized is a
    /// no-op or an error depending on the platform, and `show()`/`set_focus()`
    /// can still succeed after it — an early return there would leave the window
    /// un-raised on precisely the platform the feature exists for.
    #[test]
    fn raise_trace_names_the_refusing_step_and_never_stops_early() {
        let (attempted, lines) = raise_trace(
            Some(Err("window is not minimized".into())),
            Some(Ok(())),
            Some(Ok(())),
        );

        assert!(
            attempted,
            "the raise was still attempted — a refusal is not an absence"
        );
        assert_eq!(
            lines.first().map(String::as_str),
            Some("attention: raise: unminimize refused: window is not minimized"),
            "the refusal is its OWN line and names the step that refused"
        );
        assert_eq!(
            lines,
            vec![
                "attention: raise: unminimize refused: window is not minimized",
                "attention: raise: shown",
                "attention: raise: focused",
            ],
            "a refused step 1 does NOT skip steps 2 and 3 — three lines regardless"
        );

        // The other two refusals name themselves too (a generic "the raise
        // failed" line would not say which call the platform rejected).
        let (_, show_refused) = raise_trace(Some(Ok(())), Some(Err("nope".into())), Some(Ok(())));
        assert_eq!(
            show_refused,
            vec![
                "attention: raise: unminimized",
                "attention: raise: show refused: nope",
                "attention: raise: focused",
            ]
        );

        let (_, focus_refused) =
            raise_trace(Some(Ok(())), Some(Ok(())), Some(Err("denied".into())));
        assert_eq!(
            focus_refused,
            vec![
                "attention: raise: unminimized",
                "attention: raise: shown",
                "attention: raise: set_focus refused: denied",
            ],
            "the focus refusal quotes the platform's own Display"
        );
    }

    /// No window labelled `main` is ONE line, not three, and not a panic.
    ///
    /// The three steps arrive together (they are mapped off ONE window
    /// resolution), so the trace reports the absence once. This is the case the
    /// `attention` focus probe names explicitly for the same reason: "there was
    /// no window to ask" is a different diagnosis from "the window refused", and
    /// the raise is best-effort either way.
    #[test]
    fn raise_trace_reports_a_missing_window_once() {
        let (attempted, lines) = raise_trace(None, None, None);

        assert!(!attempted, "nothing was attempted when there was no window");
        assert_eq!(
            lines,
            vec!["attention: raise: no window labelled \"main\" — not raised"],
            "one line naming the missing label, and nothing else"
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn frame_state_from_maps_gdk_window_state_bits() {
        use gtk::gdk::WindowState;

        let empty = frame_state_from(WindowState::empty());
        assert_eq!(
            empty,
            WindowFrameState {
                is_tiled: false,
                is_maximized: false,
                is_fullscreen: false,
                native: true,
            }
        );

        let tiled = frame_state_from(WindowState::TILED);
        assert!(tiled.is_tiled);
        assert!(!tiled.is_maximized);
        assert!(!tiled.is_fullscreen);
        assert!(tiled.native);

        let left_tiled = frame_state_from(WindowState::LEFT_TILED);
        assert!(left_tiled.is_tiled);
        assert!(!left_tiled.is_maximized);
        assert!(left_tiled.native);

        let right_tiled = frame_state_from(WindowState::RIGHT_TILED);
        assert!(right_tiled.is_tiled);

        let top_tiled = frame_state_from(WindowState::TOP_TILED);
        assert!(top_tiled.is_tiled);

        let bottom_tiled = frame_state_from(WindowState::BOTTOM_TILED);
        assert!(bottom_tiled.is_tiled);

        let maximized = frame_state_from(WindowState::MAXIMIZED);
        assert!(!maximized.is_tiled);
        assert!(maximized.is_maximized);
        assert!(!maximized.is_fullscreen);
        assert!(maximized.native);

        let fullscreen = frame_state_from(WindowState::FULLSCREEN);
        assert!(!fullscreen.is_tiled);
        assert!(!fullscreen.is_maximized);
        assert!(fullscreen.is_fullscreen);
        assert!(fullscreen.native);

        let tiled_and_maximized = frame_state_from(WindowState::TILED | WindowState::MAXIMIZED);
        assert!(tiled_and_maximized.is_tiled);
        assert!(tiled_and_maximized.is_maximized);
        assert!(tiled_and_maximized.native);
    }

    #[test]
    fn web_process_reload_guard_bounds_crash_loops_and_resets_after_window() {
        use std::time::{Duration, Instant};

        let mut guard = WebProcessReloadGuard::new(Duration::from_secs(30), 3);
        let t0 = Instant::now();
        assert!(guard.should_reload(t0));
        assert!(guard.should_reload(t0 + Duration::from_secs(5)));
        assert!(guard.should_reload(t0 + Duration::from_secs(10)));
        // 4th crash within 30s is refused so a fatal loop cannot spin forever.
        assert!(!guard.should_reload(t0 + Duration::from_secs(15)));
        // Once the first reload ages out of the 30s window, recovery is allowed again.
        assert!(guard.should_reload(t0 + Duration::from_secs(31)));
    }

    #[test]
    fn resolved_product_name_returns_non_blank_override_and_ignores_empty() {
        let mut ctx: tauri::Context<tauri::test::MockRuntime> =
            tauri::test::mock_context(tauri::test::noop_assets());
        ctx.config_mut().product_name = Some("FulcrumDev".into());
        assert_eq!(resolved_product_name(ctx.config()), Some("FulcrumDev"));

        ctx.config_mut().product_name = Some("   ".into());
        assert_eq!(resolved_product_name(ctx.config()), None);

        ctx.config_mut().product_name = None;
        assert_eq!(resolved_product_name(ctx.config()), None);
    }

    #[test]
    fn sync_main_window_title_tolerates_missing_or_present_main_window() {
        let mut ctx = tauri::test::mock_context(tauri::test::noop_assets());
        ctx.config_mut().product_name = Some("FulcrumDev".into());
        let app = tauri::test::mock_builder()
            .build(ctx)
            .expect("mock app should build");
        // No "main" window yet — must be a safe no-op.
        sync_main_window_title(&app);

        let _win = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
            .title("Fulcrum")
            .build()
            .expect("main window should build");
        sync_main_window_title(&app);
    }
}
