---
status: live
last-verified: 2026-12-13
verified-by: >-
  Written against THIS tree on the card (#106) branch, from the code as it stands rather than
  copied from the plan. Every platform claim below was read out of the vendored sources in
  `~/.cargo/registry/src/` at the exact versions this app resolves — `auto-launch` 0.6.1 reached
  through `tauri-plugin-autostart` 2.7.0, and `tauri-plugin-single-instance` 2.5.5 and
  `tauri-plugin-updater` 2.14.0 read directly. The Linux/AppImage half of item 10 was RE-RUN, not
  assumed (see that item). Nothing here is evidence about macOS, Windows or a compositor's
  behaviour: this repository has no macOS host, no wine and no tray daemon, so those halves are
  type-checked and source-read and nothing more.
---

# Launch at login, and the hidden login launch — known gaps

Card #106 shipped `tauri-plugin-autostart` 2.7.0 and `tauri-plugin-single-instance` 2.5.5 behind one
default-OFF `Settings::start_at_login` switch, with a macOS/Windows-only hidden login launch. The
ten items below are what that design does **not** fix. Each one is a decision to leave something,
with the reason. None is an oversight. Item 8's numbering is a later insertion beside item 7 rather
than a renumbering of what used to be 8 and 9, so a citation to either of those two keeps its old
number.

Citation discipline throughout: no `file:line` references to this repository's own files. Anchor on
file + symbol + test name, then an ADR, then a PR.

## 1. Recovery is tray-or-nothing, and on Linux there is nothing

| Platform | Door back from a hidden window | Verdict |
|---|---|---|
| **macOS** | the tray icon, **and** the Dock (`RunEvent::Reopen`) | two doors; both land in this feature |
| **Windows** | the tray icon only | `RunEvent::Reopen` is `#[cfg(target_os = "macos")]` at tauri 2.12.2, so the Dock/second-launch analogue does not exist there |
| **Linux** | **none** | a hidden launch is unrecoverable by construction |

The Linux row is why `hidden_launch_supported()` in `commands/autostart_launch.rs` is
`cfg!(any(target_os = "macos", windows))` and why Linux registers the entry but SHOWS the window.
ADR 0141's presence table is the authority and is unchanged by this feature: stock GNOME / Ubuntu /
i3bar / dwm own no SNI host, `commands::tray::install` declines, there is no `RunEvent::Reopen`
analogue and no taskbar entry for a hidden window — an opt-in that strands its own author.

The macOS half of that table is the door ADR 0141's Known gaps called owed rather than patched:
*"**The tray icon is therefore the ONLY way back on macOS once the window is hidden** — which raises
the stakes of the 'stock GNOME / no host' row above rather than lowering them, and it is the first
thing to build if this feature ever gets real usage. A product decision is owed, not a patch."*
Task 2 made that decision; the `Reopen` arm is in `lib.rs`'s `run_event_callback` and ADR 0141's
Amendment records it. **Windows still has one door**, and it is the tray.

## 2. The macOS entry carries no app identity

`MacosLauncher` has exactly two variants — `LaunchAgent` (`#[default]`) and `AppleScript` — and
neither is `SMAppService`. So macOS gets `~/Library/LaunchAgents/<app_name>.plist`
(`auto-launch`'s `macos.rs` writes it, and `is_enabled` for that mode is literally
`self.get_file()?.exists()`).

Two consequences a user will notice and this design does not hide:

- **Login Items shows the signing cert's team name**, not "Fulcrum", because a plist has no code
  identity to display.
- **The item never appears under "Open at Login"** in System Settings, which lists `SMAppService`
  registrations only. A user who looks there will conclude the switch did nothing.

`auto-launch` 0.6.1 *does* have an `SMAppService` mode and a `smappservice-rs` dependency, but it is
behind a `#[cfg(target_os = "macos")]` edge and `tauri-plugin-autostart`'s public enum does not
expose it — the plugin's `MacosLauncher` is the whole surface this app can reach, and it has two
variants. Switching would mean a plugin change, not a manifest line.

## 3. Windows writes HKLM-then-HKCU, and an unelevated disable can report success

The plugin builds `auto-launch` with `WindowsEnableMode::Dynamic`, whose `enable` tries
`LOCAL_MACHINE` first and falls back to `CURRENT_USER` **only on `E_ACCESSDENIED`**. `is_enabled`
then ORs the two hives (`is_registered(LOCAL_MACHINE)? || is_registered(CURRENT_USER)?`), so an
entry left in either hive reads as ON.

The gap is on the way OFF. An elevated `enable()` wrote HKLM; a later unelevated `disable()` opens
that key for write, is denied, and `disable_with_root_key` swallows everything except
`ERROR_FILE_NOT_FOUND` — so the access denial is not swallowed, but the *value stays* while
`is_enabled` still answers `true` from the HKLM leg. The user sees a switch that turns itself back
on. `AutoLaunchManager::disable` maps only `io::ErrorKind::NotFound` to `Ok(())`, which is the
"already off" case and not this one.

`commands/autostart_launch.rs`'s `apply` docblock states this at the call site rather than working
around it: it is `auto-launch`'s behaviour, and a workaround would mean the app probing its own
elevation to decide which hive to clean.

## 4. The Linux `Exec=` line breaks when the AppImage moves, and a disabled entry reads as ON

`auto-launch`'s `build_xdg_autostart_data` bakes an absolute `Exec=<app_path> <args…>` into
`~/.config/autostart/<app_name>.desktop`. Move or rename the AppImage and the entry launches nothing
— the session tries a path that no longer exists.

Compounding it: `LinuxLaunchMode::XdgAutostart`'s `is_enabled` is
`self.get_xdg_desktop_file()?.exists()`. The file exists whether or not the desktop entry is
*enabled* (a session can disable a `.desktop` file without deleting it), and whether or not its
`Exec=` still resolves. So a Desktop-Entry-disabled or broken entry reads as ON, and this app's
startup reconciliation (item 7) will not correct it — it compares that answer against the stored
setting, finds them equal, and does nothing.

## 5. A stale `visible: false` can hide the app with the setting OFF

`tauri.conf.json` ships `"visible": false` for `main`, and `tauri-plugin-window-state` reveals it.
A hidden login launch that then quits records `visible: false`, so **every later launch comes up
hidden with no marker involved** — the plugin's restore reads the saved state, and this app registers
it with default flags.

The hazard is the unclean death. `kill -9`, a crash or a power loss skips the window-state save, so
a stale `visible: false` survives indefinitely and hides an app whose `start_at_login` is **OFF** —
the four-way conjunction in `should_hide_at_login` is never consulted, because the plugin hides the
window before this app's own decision is the only thing that could show it again.

Recovery must therefore tolerate a hidden launch when the feature is disabled, and it does: the tray
is present on macOS/Windows, `RunEvent::Reopen` answers the Dock, and a second launch reveals through
`reveal_on_second_launch`. On Linux the conjunction keeps `platform_ok` false, so this feature never
*adds* a hide there — but a stale saved state is still reachable through the close-to-tray path ADR
0141 shipped, and that path has the same recovery doors.

## 6. A watcher that appears AFTER launch is still not detected

ADR 0141 deferred this to card #106 on the theory that autostart and the re-probe are both about
state that changes after launch. **This feature does not close it.** The hidden path *reads* the
already-cached `INSTALL_OUTCOME` answer through `commands::tray::tray_install_outcome()` rather than
re-deriving it, which is the whole point of reading a cache that early in startup — but it also means
a panel that starts after the app is still invisible for that process's life.

The danger is lower here than it was, because the cached answer is now one of four conjuncts gating a
hide rather than the only one: a machine where the tray loses the race gets *register-at-login and a
visible window*, which is the safe direction, not a stranded user. **The re-probe remains owed** —
a tray-icon menu open, a `NameOwnerChanged` subscription, or a retry on first close would each be a
trigger, and none is built.

## 7. The switch is not instant — the OS side reconciles at startup

Nothing in the `onSave` path calls `apply()`. The renderer writes `settings.json` through
`useSettingsDocument`'s `patch` → `saveSettings` → `save_settings`, and that is the whole write.

The chosen design reconciles at STARTUP instead: `apply_login_launch` compares the stored setting
against `manager.is_enabled()` and calls `apply()` on a mismatch, logging the reason. It needs no new
IPC, survives a hand-edited `settings.json`, and cannot strand the OS entry when the app fails to
launch at all. **The cost is that the switch takes effect at the next login**, and Task 4's Settings
row copy has to say so.

The rejected alternative was an immediate `apply()` from a new `#[tauri::command]`. It was rejected
because a command registered in `generate_handler!` with no literal `invoke("…")` consumer in `src/`
reddens `scripts/check-commands.sh` by name (its teeth call an IPC surface nobody calls "dead weight
that rots"), and because it would split one decision across two processes.

## 8. The startup reconcile is not gated, so it can remove a login entry nobody in-app added

Item 7 describes the reconcile as comparing the stored setting against `manager.is_enabled()` and
calling `apply()` on a mismatch. It does not say what that comparison reaches, and the difference is
the gap: in `apply_login_launch` the reconcile is gated on **neither** the marker, nor the setting
being on, nor the platform, nor the tray. It runs on EVERY launch, for every user, and it reconciles
the OS toward the STORED value in both directions.

So a user whose stored `start_at_login` is `false` but whose OS login entry EXISTS has that entry
REMOVED at the next launch — including a user who added Fulcrum to their login items by hand and
never touched the switch. There is **no in-app undo** (the switch was never on, so there is nothing
to turn on and off again; restoring the entry means re-adding it in the OS's own login-items UI, or
flipping the switch and flipping it back), and **no uninstall path cleans it** — nothing this app
writes on that launch says "removed", so the next launch re-reads the same two answers and repeats
the removal rather than leaving a record behind.

**WHY the behaviour is kept rather than narrowed.** Never removing is the worse failure: it is the
"leftover login item" one this whole design exists to avoid — an entry the app cannot explain and
the user cannot turn off from inside the app, which is item 3's stuck-switch shape from the other
side. And gating the removal on a stored marker is the consumed-marker design the plan explicitly
rejected: the marker is a build-time argv contract with the OS login entry (see the closing section
below), not a ledger of what the app has written, so a marker-gated removal would trade one stale
state for another. Reconciling toward the stored setting is the direction that degrades to "the OS
matches what the user last chose", and that is the call recorded here.

What item 5's recovery argument did NOT cover, stated plainly so the reasoning does not read as
wider than it is: item 5 justifies tolerating a hidden launch when the setting is OFF by leaning on
three recovery doors, one of which is "a second launch reveals". Item 9 made that door UNCONDITIONAL
for every user — `should_reveal_on_second_launch` answers `true` for any argv — so the reveal no
longer distinguishes a hidden-login-launch user from anyone else and cannot be cited as the
justification item 5 leaned on. Item 5's other two doors (the tray, `RunEvent::Reopen`) are
unaffected and still carry that argument.

## 9. Single-instance is a global behaviour change

A second launch now reveals the running instance and exits, **for every user, whether or not
autostart is on**. The lock is not gated on the setting — the product instruction was *"there is only
ever a single instance. never multiple instances."*

What changes for someone who never opened the new switch: a Start Menu click, a second desktop-icon
double-click, or a shell re-invocation no longer forks a second window. It reaches the running
process, which logs `autostart: a second launch handed over N arg(s) — revealing the running
instance` and calls `commands::window_state::raise_attention_window`. The marker in the *second*
process's argv is deliberately not inspected — it describes a process that never reached
`Builder::run`, so it carries no information about this one — and `should_reveal_on_second_launch`
returns `true` for any argv, which is a tested claim rather than a comment.

## 10. The Windows update-relaunch lock gap — recorded, not fixable here

`tauri-plugin-single-instance` stores its lock in the app's **resource table**
(`manage_instance_lock` → `manager.resources_table().add(lock)`), and the lock is released by
`AppHandle::cleanup_before_exit` tearing down those tables. Tauri runs that right before exit or
restart, *after* the `RunEvent::Exit` handler returns. The plugin's own doc names the failure mode:
*"Call it manually to release the lock earlier, or before terminating the process through means that
skip `AppHandle::cleanup_before_exit`, such as `std::process::exit`, so a future instance of the app
isn't mistaken for a still-running one."*

**Windows / NSIS — a gap, and not this repo's to close.** `commands/update.rs` documents it
verbatim: *"**On Windows this future never resolves.** `install_inner` launches the NSIS installer
and calls `std::process::exit(0)` once `ShellExecuteW` succeeds, so the `Ok(())`/`Err(…)` arm below
is not reached on that platform on the happy path."* The cited line was re-read at this HEAD:
`tauri-plugin-updater-2.14.0/src/updater.rs` has `std::process::exit(0);` immediately after the
`ShellExecuteW` result check. That exit is **inside the updater crate**, so `destroy()` cannot be
reached from here, and the lock is dropped by process teardown rather than by
`cleanup_before_exit`.

⚠ **The consequence of that is INFERENCE, not a measurement.** Whether the NSIS *successor* can
start before the predecessor's lock teardown completes was not measured on any machine available for
this work — no such ordering measurement exists in this repository. If the race is real, the symptom
is an update relaunch that silently does nothing: the successor sees itself as a second instance,
reveals the (already-exiting) predecessor's window request, and exits.

**Linux / AppImage — verified ALREADY CLOSED, and no code was added for it.** `relaunch_through_the_mount`
in `commands/update.rs` ends in `std::process::exit(0)`, which runs no destructors — but the owned
path **replays the teardown by hand**, and step (3) of that replay is `app.cleanup_before_exit()`,
called explicitly and before the spawn. That ordering is not incidental: it is pinned by a
source-text assertion in `the_relaunch_path_drains_the_batch_before_it_exits`
(`.expect("the teardown still replays \`cleanup_before_exit\`")`), and the function's own comment
records why the replay exists — *"`cleanup_before_exit()` alone (… tray icons + resource tables) is
therefore NOT the teardown being bypassed."*

Re-confirmed at this HEAD, by running that pin: it passes. So the resource tables are torn down
before the successor spawns, the lock is dropped with them, and **`tauri_plugin_single_instance::destroy()`
is deliberately NOT called on this path** — adding one would be redundant code justified by a hazard
that is already handled.

## Where the ordering risk lives, and why no test covers it

`lib.rs`'s own comment refuses to claim an ordering that does not hold: *"⚠ Do NOT also claim it is
ordered after the window-state plugin's reveal: the plugin's `on_window_ready` goes through
`run_on_main_thread`, which executes inline, so that ordering is a coincidence of the inline queue
and not a guarantee."* A `hide()` inside `setup()` may therefore be overridden by the plugin's queued
`show()` on a first login launch (the one case where the plugin shows a window with no saved state).

Two rules follow, and both are honoured rather than worked around:

- **No `hide()` was added to `RunEvent::Ready`** as a workaround. That arm drives
  `grab_webview_key_focus`, and `lib.rs` records that tauri's macOS `Webview::focus()` runs
  `self.webview.window().unwrap()` before `makeFirstResponder` — so a hidden or detached webview
  makes that a panic inside the event-loop callback.
- **The testable contract is the decision function, not the window.** ADR 0141 is explicit: *"No test
  asserts the app hides, and there cannot be one that means anything."* What `cargo test` exercises
  is `should_hide_at_login`'s truth table (one true tuple, four single-clause falsifications, and the
  all-false case), `should_reveal_on_second_launch` against three argv shapes, and `LAUNCH_MARKER`'s
  shape. **A green suite here is not evidence the app hides.**

The marker's shape is the one property with a mechanical pin, because its failure mode is the worst
in the feature: `LAUNCH_MARKER` must be argv ≥ 1 and never argv0. On the AppImage relaunch path the
spawn target is `$APPIMAGE` and argv is forwarded verbatim, so an argv0 marker would be re-read by
`main.rs` — whose only argv check is `std::env::args().any(|a| a == "--worker")` — and the "restart"
would come up as a headless Worker with no GUI at all.