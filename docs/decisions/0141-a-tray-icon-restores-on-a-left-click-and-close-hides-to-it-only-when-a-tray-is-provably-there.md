---
status: accepted
date: 2026-12-11
superseded-by:
---

# A tray icon whose left click restores on all three platforms, a Close-to-tray switch that is default-OFF and fail-closed, and a Linux presence table read from source rather than from a session

There was no tray in this app, in any form. There is now one: `commands::tray::install(app)` is its
**only** construction site, called from `lib.rs`'s `.setup()` — never before `Builder::run`, because
`tray-icon`'s docs require the event loop to be running and tauri#11462 reports an icon created
asynchronously that "does not react to mouse at all". A **left click restores the main window** on
macOS, Windows and Linux; on macOS and Windows the menu also opens on **left**-click unless
`.show_menu_on_left_click(false)` holds it back, so that call is what leaves **right**-click as the
menu's only trigger there, while on Linux the menu is unreachable by click at all; Close quits
**unless** the user has turned on a new `Settings → General` switch
**and** a tray is provably present, in which case Close hides.

Four things this ADR records, each for a reason a reader would otherwise have to re-derive: the
**interaction model and why the left click is worth its platform forks** (§*The interaction model*);
the **default-OFF and fail-closed Close gate**, including a documented **deviation from Microsoft's
own Notification Area guidance** and an answer to the strongest argument against the feature
(§*Close-to-tray*); **what it does to three existing decisions** — ADR 0021's no-invisible-app
guarantee becomes first-run-only, ADR 0038's exemption is silent about a hidden window, and ADR 0056's
"no tray" premise is now false (§*Interactions*); and the **gaps, stated rather than discovered**
(§*Known gaps*), which include the two that look like bugs and are not.

Every platform claim below is **source-read against the pinned crates**, not observed at runtime:
this repo's checks contain no macOS host and no tray daemon. §*Verification* says what is measured,
what is inferred, and what nobody has driven.

## The interaction model, and why the left click is worth its platform forks

**The decision: left-click restores, on all three platforms.** The owner asked for click-to-restore
and it is measured as cheap now — a direct `tray-icon` edge with `features = ["ksni"]` buys a click
event on Linux, which the AppIndicator backend cannot. The alternatives considered were menu-only
(rejected: it makes every restore a two-step and it is what Seelen-UI's removal argument describes —
see §*Close-to-tray*) and the libappindicator route (rejected upstream: the FFI table that
`tray-icon`'s GTK backend loads contains **no `activate` symbol**, `grep -c activate` over the safe
crate returns 0, so there is nothing for a left click to land on, and
`libayatana-appindicator` — the library that later added it — is marked OBSOLETE in favour of
`libayatana-appindicator-glib`). The honest framing is "not reachable through **libappindicator**,
and that route is deprecated upstream", never "Linux can't do it": the SNI spec has had `Activate`
since the protocol's first published revision and KDE Plasma and Waybar send it.

**The menu's click model is `.show_menu_on_left_click(false)`, and the flag is load-bearing on both
platforms that read it.** This is the fact most likely to be written down wrong, because the
*default* (`true`) is not what the build does — "menu on every click" describes `tray-icon`, not this
app. Measured at `tray-icon-0.25.1`, the two platforms reach the **same** user-visible outcome by
**different** routes — and reading the difference as a difference in outcome is exactly how the macOS
row below got written wrong the first time:

| | With the flag at its `true` default | Why |
|---|---|---|
| **macOS** | the window is restored **and a menu pops over it** | `mouseDown:` sends `Click { Left, Down }` and **then** calls `on_tray_click`, which runs the nested `ns_button.performClick` on the `menu_on_left_click` branch (`platform_impl/macos/mod.rs`, ~:319-330). `mouseUp:` (~:332-346) sends `Click { Left, Up }` — and `send_mouse_event` turns that into `TrayIconEvent::Click { button_state: Up, .. }` (~:534-545). `on_tray_click` (~:468-494) contains **no** `send`; the only one is in `send_mouse_event`. So `is_restore_click`'s `Left`+`Up` filter matches: **restore happens either way**, and what the flag costs is the MENU model — the nested `performClick` — not the click. |
| **Windows** | the window is restored **and a menu pops over it** | `TrayIconEvent::send(event)` **precedes** the `menu_on_left_click` branch (`platform_impl/windows/mod.rs`), so the event is delivered first and the menu is then shown. |

⚠ **The macOS row was written down wrong, and in the one direction that is dangerous — it retracted a
capability that works.** An earlier version of this table, and the orchestration note the implementer
was handed, claimed the macOS left click reached neither the app nor a menu. Neither half is true: the
`Up` half of the click reaches this app, `is_restore_click` matches it, and **restore works on macOS
with the flag at its `true` default too.** The word that got written down for this — that the click was
swallowed before any `send` — belongs to `on_tray_click`'s body alone, which genuinely holds no `send`;
`send_mouse_event`, a different function, holds the only one and `mouseUp:` calls it. Nothing here
depends on the flag for the restore; it depends on it for the menu. A future "cleanup" that dropped
`.show_menu_on_left_click(false)` would therefore not break the restore on any platform — it would
restore the doubled menu, on both. That is a smaller loss than the one this row originally claimed, and
the row is corrected rather than defended.

So the same one-line flag fixes two different defects, and neither defect is "the menu is doubled".
`.show_menu_on_left_click(false)` is therefore **not** cosmetic: on macOS and on Windows it is the
difference between a menu that opens on every click and one that waits for the right button — with the
restore intact on both platforms in either state.

**On Linux the flag does nothing, and the reason differs between the two entry points — worth stating
precisely so nobody deletes the call.** The **runtime setter** `set_show_menu_on_left_click` is gated on
`any(target_os = "macos", target_os = "windows")` and discards its argument elsewhere
(`tray-icon-0.25.1/src/lib.rs:527-531` — documented "**Linux:** Unsupported"), so there is genuinely no
compiled code on Linux that could act on it. The **builder** method is not gated: `with_menu_on_left_click`
(`lib.rs:353`) forwards to the same attribute and stores `menu_on_left_click` unconditionally. The
attribute is therefore *present* on Linux and simply **never read** there. Same observable result — a
no-op — by two different mechanisms, and only one of them is `cfg`. On Linux ksni's click path is
separate from its menu anyway, so there is nothing to suppress. **Do not "clean it up" as dead code and
do not rely on it there.**

**With the flag off, the menu opens on right-click on macOS and Windows.** `menu_on_right_click` is
left at its default, and that default is `true` — `TrayIconAttributes::default()` in
`tray-icon-0.25.1/src/lib.rs` sets `menu_on_left_click: true` and `menu_on_right_click: true`, and
this builder overrides only the left one. (That it is honoured is a property of the two platforms, not
a pin in this app: nothing in `tray.rs` calls `with_menu_on_right_click` or
`set_show_menu_on_right_click`, and the module's source-text pin checks the left flag, the template
flag and the plain-item Quit only.)

**The result, per platform:** left-click restores on all three; the menu is right-click on macOS and
Windows; **on Linux the menu is unreachable by mouse click** — it is openable through the desktop
environment's own affordance (a keyboard-invoked item activation on GTK panels) and through nothing
else. That is a real limitation of the shipped shape, it is a consequence of `ksni` delivering click
and menu on separate paths, and it is recorded rather than smoothed over.

Two traps in the same code, both of which a next reader should not have to rediscover:

- **The Windows left-click `Up` filter is not optional.** A left click fires **both** `Down` and `Up`,
  and acting on `Down` flickers the window (tauri#8869). `is_restore_click` therefore matches
  `Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. }` and nothing else —
  right and middle buttons, `Enter`/`Move`/`Leave` and Windows' `DoubleClick` are all ignored, because
  the left-click-up *is* the whole interaction this tray has.
- **Quit is a plain `MenuItem::with_id`, never a `PredefinedMenuItem`.** ksni renders predefined items
  **permanently disabled**, so a predefined Quit is dead grey text on Linux. Re-anchored by content
  rather than by the line reference a plan carried: the fact lives at
  **`ksni-0.3.8/src/service.rs`**, in the comment that reads *"both major SNI watcher implementations
  hardcode `IsStatusNotifierHostRegistered = true` and never meaningfully call
  `RegisterStatusNotifierHost`, so `WontShow` cannot occur in practice"* — and the `enabled: false`
  the plan meant is ksni's own `StandardItem` in `ksni-0.3.8/src/menu/mod.rs`. The plan cited
  `ksni/menu.rs:76-84`; that file does not exist at this pin. **The fact held; the citation did not.**
  A pin that makes the `///`-style line reference rot is exactly what ADR 0125 warns about, so the
  module's comment names the file and quotes the sentence instead of the line number.

**The menu exists at all because Linux needs it, not because the interaction is menu-shaped.**
`tauri-2.12.2/src/tray/mod.rs` documents "Sometimes the icon won't be visible unless a menu is set"
on the builder, so the two items — a Show/Hide whose label is swapped at runtime, and Quit — are the
price of an icon that appears on Linux.

## The tray asset: a corrected `magick` command, and a white square the plan nearly shipped

The icon is a **white glyph on transparency**, 36×36, generated from the bundle master
`src-tauri/icons/icon.png`. **The command a plan carried for this was defective and is not repeated
here**: it produced `colors=1 unique=1 alpha_mean=1` — a **solid opaque square with no glyph** —
because the master is a white-on-dark badge and `-negate` plus `-channel A -evaluate set 100%` fight
each other. A tray icon reads **alpha**, so forcing every pixel's alpha to 100 % destroys the only
channel that carries the mark. What shipped, and what the source comment records:

```text
magick src-tauri/icons/icon.png -colorspace Gray -threshold 50% \
       -bordercolor none -border 6 -resize 36x36 \
       -channel RGB -fill white -colorize 100 PNG32:src-tauri/icons/tray-icon.png
```

Measured at this HEAD, `magick identify` on `src-tauri/icons/tray-icon.png` → **`36x36`,
`colors=143`, `alpha_mean=0.119284`, `corner=srgba(0,0,0,0)`, `centre=srgba(255,255,255,1)`**. Two
coverage numbers answer different questions and only one is ~12 %: the **mean alpha** over the canvas
is `0.119284` (what `magick` reports, and what a tray that scales the mask reads) while the fraction
of pixels with **any** alpha is `0.2207` — the edge is anti-aliased, and a partly-inked pixel still
counts. (Re-measured at the review HEAD with `magick src-tauri/icons/tray-icon.png -alpha extract
-threshold 0 -format '%[fx:mean]' info:`; an earlier draft rounded it to `0.221`, and the first
fully-opaque pixel on any row is `x=17`.) `tray.rs`'s
`the_tray_asset_decodes_to_a_36_by_36_rgba_glyph_on_transparency` pins both through the decode path
the builder actually uses.

The asset is **not** `bundle.icon` and is deliberately not derived from `32x32.png`: that resolution
is a full-bleed zero-padded badge (measured `Colors: 164`, `Alpha: mean 200.5`) illegible at the
**18 px** height macOS forces (`tray-icon-0.25.1/src/platform_impl/macos/mod.rs`, `icon_height`), and
registering it in `bundle.icon` would emit a spurious hicolor grid entry on Linux and turn this into a
bundle-surface change.

**`.icon_as_template(true)` is set, and a research report's claim that it is unreachable from Rust is
wrong at this pin.** The chain is
`TrayIconBuilder::icon_as_template` (`tauri-2.12.2/src/tray/mod.rs`) →
`tray_icon::TrayIconBuilder::with_icon_as_template` → `attrs.icon_is_template`
(`tray-icon-0.25.1/src/platform_impl/macos/mod.rs`, default `false`) → `nsimage.setTemplate(..)`.
macOS inverts the alpha mask against the menu bar's light/dark mode; **Linux and Windows ignore the
flag**, which is why the call stays un-gated rather than becoming a `cfg`'d builder. A plan that forked
on this (fixed black glyph vs. regenerate as an alpha-only mask) was facing a **false fork**: a fixed
black glyph is illegible on a dark macOS menu bar, and the "regenerate" branch is a no-op because the
corrected command above already produces exactly that shape. **One answer shipped.**

⚠ **The narrow true statement, which is what any later badge work must be written against:**
`TrayIcon::set_icon` **at runtime** hardcodes `icon_is_template = false`
(`platform_impl/macos/mod.rs`, `set_icon` →
`set_icon_for_ns_status_item_button(.., false, ..)`, re-read at this HEAD), so any *later* `set_icon`
call **silently destroys macOS template rendering**. A badge must go through
`set_icon_with_as_template`. The builder is not the trap; the runtime setter is.

## The Linux probe: name presence, because the protocol's own answer is a lie

A tray is built on Linux **only if something owns `org.kde.StatusNotifierWatcher` on the SESSION
bus** — `NameHasOwner` through `zbus`, read at install time, inside a
`#[cfg(target_os = "linux")]` pair (the constant is gated too: ungated it is `dead_code` on
Windows, and `zbus` is a Linux-target dependency so an ungated *call* is `E0433` elsewhere).

**`IsStatusNotifierHostRegistered` is never called, and that is the reason the probe exists.** KDE
Plasma and GNOME's AppIndicator extension both hardcode it `true` — the comment quoted above, at
`ksni-0.3.8/src/service.rs`, says so and links both implementations. It answers "yes" on exactly the
desktops where it is wrong. Name presence is the honest question, and it is the same question ksni
itself asks of `NameOwnerChanged`.

**The decision is fail-closed in all four input shapes**, and the platform enters as *data* rather
than as a `cfg`'d `match` — the shape `commands::key_focus::key_focus_grab_needed(cfg!(windows), ..)`
already uses, for the same `E0433` reason:

| `cfg_linux` | probe | answer | why |
|---|---|---|---|
| `false` | anything | no tray | no D-Bus session bus to ask |
| `true` | `Some(Ok(()))` | tray | a watcher owns its bus name |
| `true` | `Some(Err(_))` | **no tray** | **fail closed**: an unknown host is no host |
| `true` | `None` | no tray | no probe ran (the non-Linux sibling) |

⚠ `Some(Err(_))` deliberately carries **two different facts** and the table does not separate them,
because the answer is the same for both: the bus refused to answer (**unknown**), or `NameHasOwner`
answered `false` (**measured absence** — a desktop with no watcher). The fold is the pure
`host_answer_to_outcome(owned: bool) -> Result<(), String>`, which turns `false` into `Err` rather than
adding a fifth shape; the reason string keeps the two apart for whoever reads the log, and the decision
does not need to.

That fold is not decoration, it is the second half of a 🔴 fix. `zbus`'s signature is
`fn name_has_owner(&self, name: BusName<'_>) -> Result<bool>`, and **an unowned name answers `Ok(false)`
and never errors** — so an earlier revision that ended the probe with `.map(|_| ())` threw the answer
away, and `Ok(())` came to mean "the D-Bus call worked" rather than "a watcher owns the name". The
consequence was that the probe reported **host present on every desktop with a session bus at all**,
including the stock-GNOME row below whose whole point is that the host is absent. With the `bool` bound
and handed to a named function the discarded-answer shape no longer type-checks: `.map(|_| ())` in that
chain is now `E0308: expected bool, found ()`. **The shipped bug was a silent wrong answer; the same
edit today is a compile error.** Note what this did and did not change: **this table is unchanged** —
only the values that arrive at it are, which is why the user-visible rows below never looked wrong even
while the mechanism was.

The cost of guessing wrong is asymmetric and that is why the direction is chosen rather than
inherited: a tray that should not have been built is a broken icon, while a tray that should have
been built is a missing feature the user can work around by opening the window. Both shipped
directions exist in the wild (Atomic-Chat probes at close time and exits on any failure; cinny uses
`unwrap_or(false)`; jellyfin-mpv-shim fails **open** on a read error), so this is a judgement and is
recorded as one.

⚠ **What is re-read at CLOSE time, and what is not — the two halves of the gate do NOT behave the
same way, and an earlier version of this paragraph conflated them.**

**The SETTING is re-read at every close.** `handle_close_requested` calls `close_to_tray_setting`,
which calls `crate::config::load_settings(..).close_to_tray` against the live `settings.json`. There is
no boot cache on that side and there must not be: a person who just flipped the switch expects the
**next** close to obey it. That half of the sentence is true, and it is the half worth the care.

**The TRAY-PRESENCE answer is `install`'s, and it is cached for the process's lifetime.**
`status_notifier_host_probe()` has exactly ONE call site — inside `install`, at
`tray_host_present(cfg!(target_os = "linux"), status_notifier_host_probe())`. What close reads is
`tray_install_outcome()`, a `thread_local` `INSTALL_OUTCOME` that `install` wrote once at boot and
nothing rewrites. `ProbeOutcome::from_install(cfg!(target_os = "linux"), tray_install_outcome())` is
therefore re-*derived* at close time, not re-*probed*: the fold re-runs, the D-Bus question is not
asked twice.

**The consequence is a known gap, not a solved problem.** A watcher that appears *after* launch is
still invisible: on a host-less desktop the tray was never built, so there is no icon to appear, and
the memo still holds boot's `Err` at the only moment that can act on it. The bug class this ADR cites
as the reason not to cache — Chromium #580998950 ("apps started at login have no tray icon") and
tray-icon #372, both fixed for ksni — is **not** addressed by this design. It is recorded in
§*Known gaps* rather than smoothed over. **Re-probing on a later trigger is the right eventual fix and
is deliberately deferred**: it pairs with autostart, because both are about state that changes after
launch, and neither is decided on this branch.

### Linux presence, per desktop — **source-read, not runtime-observed**

⚠ **No Linux desktop session was driven during this work.** This table is read from
`tray-icon-0.25.1`, `ksni-0.3.8`, `libappindicator-sys-0.9.0` and the SNI/watcher sources, plus the
shipped-app reports recorded in `docs/research/tray-presence-feasibility.md`. It is documentation of
what the code does on each desktop, not a transcript of what was seen. A reader who drives one of
these and finds a difference should correct this table, not the code.

| Desktop | What happens | Why |
|---|---|---|
| **Stock GNOME** (Wayland or X11; Fedora, Debian) | **Nothing. No icon, no error, no log line.** | No SNI host exists — GNOME dropped the legacy tray in 3.26 — so the probe says "absent" and `install` declines **before** building. `tray-icon`'s error enum has four variants (`OsError`, `PngEncodingError`, `NotMainThread`, `Ksni`) and **none of them can express "no host"**, so there is nothing to surface even if we wanted to. |
| **Ubuntu GNOME** | Nothing **until `gnome-shell-extension-appindicator` is installed AND the user logs out and back in.** Wayland does not honour Alt+F2 `r`. | The extension supplies the watcher; `libayatana-appindicator3-1` ships on Ubuntu by default, so the *library* is not the blocker there — the host is. |
| **KDE Plasma** | Icon appears **(inferred: Plasma runs an SNI watcher and owns its bus name; not observed here)**. | Plasma runs an SNI watcher. One caveat: Plasma 6/Wayland has an open registration bug (tray-icon#336, reported against 0.21.3 — **unverified at 0.25.1**). |
| **XFCE** | Icon appears **(inferred: `xfce4-panel`'s systray plugin is an SNI watcher; not observed here)**. | `xfce4-panel`'s systray plugin is an SNI host; a known parsing regression exists in 4.20+. |
| **i3bar / dwm / wlroots / bare Xvfb** | **Silently invisible.** | XEmbed-only panels, or no host at all. |

⚠ **The stock-GNOME mechanism above was FALSE for a while, and is true again — read this before you
trust or "correct" that cell.** While the probe ended in `.map(|_| ())`, `name_has_owner`'s `bool`
answer was **discarded**: a missing name answers `Ok(false)` and never errors, so `Ok(())` meant "the
D-Bus call worked" and the probe said **present** on *every* desktop with a session bus. GNOME's cell
therefore described behaviour the code did not have — `install` attempted the build and the decline
came later, from ksni's registration failure, with an error on the way. The fix folds measured absence
into the `Err` arm through the pure `host_answer_to_outcome(owned: bool) -> Result<(), String>`, so
`Some(Err(_))` now carries "refused" **and** "measured absent" and the cell's "declines **before**
building" is what actually happens. [`tray_host_present`]'s four-shape table is unchanged; only what
reaches it changed. **The user-visible column ("Nothing. No icon, no error, no log line.") was right
the whole time**, which is why the wrong mechanism survived review — and it is the reason this note
exists rather than a silent edit.

**"Silently invisible" is a normal state, not a failure**, and `install` is written that way: an
`Err` is "no tray", logged and swallowed by `lib.rs`, never fatal — a desktop with no watcher owns no
tray icon and the app must still run and still be reachable by its window. The construction is also
wrapped in `catch_unwind`, because `libappindicator-sys` resolves its `.so` through `libloading` at
**runtime** (it ships no `build.rs`) and panics inside a `Lazy` initialiser when neither ayatana nor
the legacy library is present — **exit 101, not a graceful degradation**. Selecting `ksni` on Linux
means that branch does not fire, but the wrap stays: tauri's OWN `tray-icon` edge still enables
`libappindicator`, so the crate is LINKED either way.

⚠ **Every `tray:` log line is opt-in, so "no log line" is only literally true with the debug log
off.** `debuglog::log` is a no-op unless `FULCRUM_DEBUG=1` (`debuglog::init_from_env`, called from
`lib.rs`; `=1` enables, anything else disables), and the log lands in the platform data dir joined
with `archimedes`. So on a stock GNOME desktop the default install produces **nothing at all** — no
icon, no error, no line — while a supporter who sets `FULCRUM_DEBUG=1` gets exactly one line:
*"tray: no StatusNotifier host owns its bus name on the session bus — no tray icon (the app is
unaffected)"*. **That is the diagnostic for this whole feature**: if the icon is missing, that line
is either absent (the probe never ran, so the tray was never attempted) or present (the desktop has no
host and nothing is broken).

## Close-to-tray: default-OFF, fail-closed, and a documented deviation

**Hide is reachable by exactly ONE pair of inputs.** `commands::tray::close_action` is pure — no
`App`, no window, no bus, no settings file — so the whole contract is unit-tested:

| `close_to_tray` setting | tray | action | why |
|---|---|---|---|
| `false` | anything | **Quit** | the DEFAULT: today's behaviour, unchanged |
| `true` | `Absent` | **Quit** | hiding would strand the user with no way back |
| `true` | `Failed(reason)` | **Quit** | **FAIL CLOSED** — "the probe refused" is not "there is a tray" |
| `true` | `Present` | **Hide** | the one pair that hides |

The shape is deliberate: the other three pairs are what the app does today, so **a bug in any of them
ships the status quo rather than a broken app**. The cost of guessing wrong toward `Hide` is a user
with no window and no tray icon; the cost of guessing wrong toward `Quit` is a window that closed.
`ProbeOutcome` is a three-way enum rather than a `bool` precisely so the fail-closed arm stays
distinguishable from "there is none" and stays testable; `ProbeOutcome::from_install` folds, and folds
conservatively — `None` (install never ran) is `Failed`, not `Absent`, because "we never asked" must
not masquerade as "we know there is none".

**The setting ships OFF**, as `closeToTray: false` / `pub close_to_tray: bool` with
`#[serde(default)]`, LAST in both the Rust `Settings` struct and the TS `AppSettings` interface (key
order is contractual between those two files), with a Switch in **Settings → General's main card** —
the setting is cross-platform, so it is not in the Linux-only card. A serde `default` is consulted
**only for a MISSING key**, so it can never override a stored `true`: the default governs exactly one
population, people who never touched the switch. The pin
`close_to_tray_ships_off_so_a_pre_feature_file_keeps_quitting_on_close` carries all three claims —
`Settings::default()` is false, a `settings.json` without the key reads as false, and a stored `true`
survives a round trip and beats the default.

**The read is fresh at every close, and its failure mode is the default.** `close_to_tray_setting`
calls `crate::config::load_settings(&config_dir).close_to_tray` through the managed
`Arc<SessionManager>`'s config dir — the same path `commands::settings::get_settings` takes, so the
switch and the read cannot disagree about which file is authoritative. There is no boot cache: a
person who just flipped the switch expects the **next** close to obey it. And `load_settings` never
returns `Result` — a missing file is written with `Settings::default()` and a malformed one degrades
to defaults rather than failing the load — so **an unreadable settings file can never switch the
behaviour ON**. That is the same fail-closed direction as the probe, arriving from the other side.

**Two mechanics that are load-bearing and easy to get backwards:**

- **`prevent_close()` must precede `hide()`.** `on_close_requested`
  (`tauri-runtime-wry-2.12.1/src/lib.rs`) signals the `CloseRequestApi` channel and then, **unless it
  received `true`**, drops the window out of the store — so a hide issued after the close is allowed
  through races a window that is already leaving. The channel carries a **single `bool` with no way to
  distinguish two refusals**, so a second `prevent_close` would be silent rather than loud.
- **There is no competing auto-prevent.** tauri refuses a close only when the JS side registered a
  `tauri://window-close-requested` listener (`tauri-2.12.2/src/manager/window.rs`,
  `has_js_listener(WINDOW_CLOSE_REQUESTED_EVENT)`), and neither `src-tauri/src` nor `src/` contains
  that string — re-verified at this HEAD by grep, the only hit being the comment in `tray.rs` that
  explains it.

And **the hide path emits no `RunEvent::Exit`, which is the point**: ADR 0021's plugin saves geometry
only on that event, so a hide that looked like a quit would commit the hidden window's geometry over
the real one AND run the quit flush, the Worker reap and the mail shutdown against a live process that
is still taking prompts. `quit_app` from the tray is the opposite case — `app.exit(0)`, the only shape
that runs the full teardown in order. The three alternatives are each a documented data-loss path:
`window.close()` re-enters the hide handler (so the app would never quit at all), `destroy()` bypasses
`CloseRequested` **and** only quits when the window store empties (unreliable here — the app spawns
`web-fetch-render-*` windows), and `std::process::exit` skips `RunEvent::Exit` entirely, losing the
flush, the reap, the geometry save and the tray cleanup.

### The deviation from Microsoft's guidance, recorded rather than hidden

Microsoft's own Notification Area guidance says minimise-to-tray **"is no longer recommended"**, that
doing so must be **"optional and users must opt in"**, and — decisively — *"Use the Minimize button
on the application's title bar, not the Close button."* **Close-to-tray is a documented deviation from
those guidelines, not an implementation of them.** The setting satisfies the opt-in half completely
(default-OFF, a Switch, remembered). It does **not** satisfy the button half, and the deviation is
recorded here rather than quietly absorbed, because a user *will* notice the button: the Spotify
feedback mega-thread contains someone "perfectly happy with minimise to tray" who objected that
Spotify did it "by clicking the x rather than the minimise icon". The mitigation is that the window's
own **Minimize** button is untouched and remains the way to minimise without hiding; Close is a
separate, opt-in behaviour.

### The strongest argument against the feature, and the answer

Seelen-UI **removed its tray outright** on 2025-10-01 (issue #1037): *"In most cases, tray icons just
open the main application — the same functionality you get from launching from Start Menu or
Taskbar."* That is the same test Microsoft applies ("Is the icon primarily to launch a program? … the
notification area isn't intended for quick program or command access"), and **if Fulcrum' tray were
mostly a Show button, this would be the argument that ends the feature.**

**The answer is that this tray is not a launcher.** The window already has a Dock entry on macOS and a
taskbar presence on Windows; nobody needs a tray icon to reach an app that is visible. The tray's job
is the **restore path for a window that has been hidden and is not otherwise reachable** — the case
Seelen-UI's sentence does not describe, because an app that never hides never needs this. The left
click is the restore path, not an app-launch gesture, and the icon's second item (Quit) exists because
a hidden app otherwise has no in-app way to end its own process.

## Interactions with three existing decisions

### ADR 0021 — the guarantee becomes **first-run-only**

Quoting the sentence being narrowed, verbatim, before anything else is said about it
(`docs/decisions/0021-window-state-plugin.md:13`, inside *Considered Options*, option A):

> "Verified from the plugin source that a `visible: false` window is reliably shown on first run (no
> saved state), so there is no "invisible app" risk."

**Every word of that is still true, and it is now false as a description of the app.** It was already
scoped — "on first run (no saved state)" — but it was read, and reasonably read, as the app's answer
to "can this app come up with no window?". After a hide-to-tray, it cannot. The scope of the claim is
unchanged; what changed is that the app can now CREATE the state the claim never contemplated.

**Geometry survives; visibility does not.**

- **Size, position and maximized survive a hide → quit → relaunch.** A hidden window reports its
  *real* last geometry on all three platforms: macOS `orderOut:` leaves the `NSView` frame intact;
  Windows `GetClientRect`/`GetWindowRect` are valid on a hidden HWND and `IsIconic` is false. **The
  Linux half is inference from source, not measurement**: tao caches geometry in atomics written only
  by `connect_configure_event`, which `hide()` does not generate.
- **The app then relaunches HIDDEN.** `StateFlags::all()` includes `VISIBLE`
  (`tauri-plugin-window-state-2.4.0/src/lib.rs:56`, re-read at this HEAD), this app registers the
  plugin with default flags (`.with_filter(should_track_label)` only, at `lib.rs`'s `.plugin(..)`
  chain — `visible: false` in `tauri.conf.json` stays, and ADR 0021 relies on the plugin to reveal
  it), `should_show = state.visible` (`:227`), and `show()` is gated on it (`:262`). A saved
  `visible: false` therefore comes back hidden.
- **Flag surgery is the wrong fix and must not be attempted.** Dropping `VISIBLE` from the flags would
  make the plugin **never** `show()` on restore — and the config ships `"visible": false`, so
  "always visible on relaunch" needs an app-side show, not a smaller flag set. `tray.rs`'s
  `hide_to_tray` comment says this in place, so the next reader does not "fix" the interaction by
  narrowing the flags.

**ADR 0021's version numbers are not restated here and must not be copied forward.** It is written
against tauri **2.11.5** and escalates to plugin **2.5.0**; this tree ships tauri **2.12.2** and
`tauri-plugin-window-state` **2.4.0** (both read from `Cargo.lock` at this HEAD). The interaction
above was verified against **2.4.0's** source, not 2.5.0's.

### ADR 0038 — the exemption, in visibility terms, and a hidden window still alerts

ADR 0038's attention gate reads `is_focused()` and suppresses an alert whose delay elapses while the
window is focused. Two sentences close what it never says:

- **A tray click is neither attention nor exempt.** ADR 0038's exemption is scoped to the window
  controls' DOM container, and the attention listener is window-level capture-phase
  `pointerdown`/`keydown`/`wheel`. **A tray click produces no DOM event at all**, so it never reaches
  that listener: it cannot disarm a pending alert and it cannot count as attention. It is outside the
  exemption's subject matter rather than inside it, and that is correct — the exemption exists to stop
  a click on the app's own chrome from reading as "the user came back" when the pointer is in fact
  somewhere else.
- **A hidden window reports not-focused on every platform**, because the probe is `is_focused()` and
  nothing else. **So attention alerts still fire while the window is hidden** — which is intended
  (`lib.rs`'s comment on the gate: a hidden window is this feature's whole customer), and it is worth
  writing down because it is the one behaviour of a hidden app that a reader would otherwise expect
  to be broken.

### ADR 0056 — the "no tray" premise, amended

`docs/decisions/0056-the-webview-grabs-its-own-key-focus-on-every-focus-in.md:27` states the honest
safety statement for the key-focus re-assert arm as: the re-assert "moves focus between **widgets of
the same GTK window**, and this app has exactly one (`decorations: false`, no native menu bar, **no
tray**)." **A tray with a menu is precisely what that sentence names as the breaking change**, so the
clause is false and an amendment is owed. It is appended to that file as an `## Amendment` section
rather than edited here, per ADR 0140's Consequences (outside the fold, *"amendments remain the only
sanctioned instrument for changing a merged body"*) and in the form `0113`'s two amendments already
use. **The amendment is recorded in that file; this ADR does not restate it**, so there is one copy of
the correction.

What the amendment says, in one line: **the premise is re-stated, not deleted** — the tray menu is a
focusable surface *outside* the GTK window, the re-assert arm is *window-scoped* (`KeyFocusTrigger`
has exactly two variants, `Ready` and `WindowFocused(bool, label)`, so no tray event can reach it),
and the residual risk is a **hide-then-restore** path that never produces a `Focused(true)` event.

## The deviations, the corrections, and the instrument findings

These are recorded because each one is a place where the plan was wrong or incomplete, and the next
reader will meet the same shape.

1. **`default-features = false` on the direct `tray-icon` edge was necessary and the plan did not
   predict it.** `features = ["ksni"]` alone pulls `tray-icon`'s `default` =
   `["muda-libxdo", "libappindicator"]` → `muda/libxdo` → **`libxdo` 0.6**, whose `build.rs` is a bare
   `cargo:rustc-link-lib=xdo`. This host has no `libxdo`: the test binary died at LINK with
   `rust-lld: error: unable to find library -lxdo`. The fix matches how tauri itself declares the
   dependency (`tauri-2.12.2/Cargo.toml`: `default-features = false` +
   `features = ["serde", "libappindicator"]`). **Consequence: `libxdo`/`libxdo-sys` never arrived** —
   the plan predicted seven new packages and `Cargo.lock` gained **five** (`ksni 0.3.8`, `pastey
   0.2.3`, `task-local 0.1.1`, `arc-swap 1.9.5`, `crossbeam-queue 0.3.14`), with zero version changes
   and zero removals.

2. **The `image-png` feature on the `tauri` line bought nothing, and the reason it was kept for a while
   is a measurement that could not be reproduced.** The original note said `Image::from_bytes` is
   feature-gated and that the fallback (`png` 0.18) mis-decodes this asset's alpha, so the feature was
   load-bearing. **Both halves no longer hold.**

   - **What the code actually does.** The decode is
     `image::load_from_memory(..).to_rgba8()` against the app's OWN
     `image = { version = "0.25", features = ["png"] }` edge. `tauri::image::Image::from_bytes` — the
     gated function the justification was about — is never called; `grep -n "Image::from_bytes"` over
     `commands/tray.rs` returns one hit, in a comment explaining why the module does NOT use it.
     `new_owned`, `rgba()`, `width()` and `height()`, the four the module uses, are ungated
     (`tauri-2.12.2/src/image/mod.rs:215`). So the feature was inert on the shipped path, and it has
     since been **DROPPED** from `src-tauri/Cargo.toml`: `tauri = { version = "2", features =
     ["tray-icon"] }`. The measured cost of dropping it is `cargo check --all-targets` green, all 735
     packages still in the lock, the `image` PACKAGE unchanged (still reachable through
     `tray-icon` → `tauri`), and one lockfile line lost — `"image",` off tauri's own dependency list,
     because tauri's `[dependencies.image]` is `optional = true` and this feature is what made that
     edge non-optional.
   - **The alpha figure in the original note is ATTRIBUTED, not measured by review.** ⚠ It was
     labelled `measured` here and it should not have been. It is reported as: **the implementing
     session of the tray work, 2026-12-11, at this same HEAD** — an agent run on this branch, whose
     output is the only record, with no artefact committed and no command line preserved that a later
     reader could re-execute.
     A subsequent review **checked the mechanism in `png`'s source and did not corroborate it**: under
     `Transformations::IDENTITY` — the default — for an RGBA source it should have decoded correctly,
     `output_color_type()` returning the source colour type verbatim and `normalize_to_color8()`'s
     `EXPAND` adding alpha only for non-RGBA sources. Compiling `png` to test it exceeded that
     reviewer's budget, so the discrepancy is **unresolved**, and the claim is downgraded to attributed
     rather than repeated as fact or deleted as disproved. Anyone who can still reproduce it should say
     which of the two is wrong; until then no load-bearing decision may rest on it.
   - **The three figures that WERE reproduced, and are solid:** the shipped asset's mean alpha
     **`0.119284`**, the fraction of pixels carrying **any** alpha **`0.2207`**, and the first
     fully-opaque pixel at **`x=17`**. Re-run them yourself —
     `magick identify -format '%wx%h colors=%k alpha_mean=%[fx:mean.a]' src-tauri/icons/tray-icon.png`
     for the first, `magick src-tauri/icons/tray-icon.png -alpha extract -threshold 0 -format
     '%[fx:mean]' info:` for the second. They are what `the_tray_asset_decodes_to_a_36_by_36_rgba_glyph_on_transparency`
     pins, and they are the reason the corrected `magick` command in §*The tray asset* is the one it is.
   - ⚠ **The `tauri-codegen` warning is downgraded with the rest of it.** It was carried by the same
     mis-decode claim: if that claim is wrong, the "live hazard" statement is wrong too. The residual
     advice stands on its own and needs no measurement — anyone who adds an alpha-bearing icon should
     `magick identify` the output rather than assume the decoder preserved the mask — but the specific
     "this crate mis-decodes alpha" sentence does not survive review.

3. **The direct `tray-icon` edge is NOT needed for the re-exports the plan claimed.** The plan said
   tauri re-exports `TrayIconEvent`/`MouseButton`/`MouseButtonState`; it does not — tauri
   **re-declares** them in `tauri-2.12.2/src/tray/mod.rs` and re-exports only `TrayIconId`, so the
   filter would compile against tauri's copies either way. The edge's real value is (a) version-locking
   this manifest to the tray engine tauri drives, so a tauri bump that changes an enum shape reddens
   **here** rather than mismatching silently at runtime, and (b) giving `ksni` a manifest home.
   `src-tauri/Cargo.toml`'s comment already says this; **this ADR agrees with the manifest rather than
   restating the plan.**

4. **The required-key ratchet needed a THIRD grep spelling, and its enumerated list was both
   over- and under-inclusive.** The plan named **ten** `TS2739` sites; `pnpm build` reported **nine**.
   The plan's two greps (`": AppSettings = {"` and `"): AppSettings =>"`) **miss
   `src/lib/settings.test.ts` entirely**, because that fixture is
   `function settingsFixture(overrides: Partial<AppSettings> = {}): AppSettings {` — a *block* body
   matching neither spelling. A third spelling is needed: **`grep -rn "AppSettings =" src/`**.
   Conversely `WebSearchSection.test.tsx:229` and `OnboardingFlow.test.tsx:217` were *listed* and never
   reddened. **`pnpm build` is the authority; the enumerated list is not.** Recorded so the next
   field-adder does not trust a list.

5. **A documented figure nobody re-measures drifts silently — and this repo already had the proof.**
   `settings_types.rs`'s `//!` contract block claimed "28 fields, 27 serialized, 26 required" while the
   struct actually held **30** fields. Task 3 re-measured and rewrote it as **31 / 30 / 28**, and added
   the **measurement procedure** (field count = `pub ` lines between the `Settings` braces; serialized
   = that minus `skip_serializing`; required = the interface's keys minus its `?`-marked ones) so the
   next reader recomputes instead of incrementing. The tray facts in this ADR are subject to the same
   rule: the crate versions above were read from `Cargo.lock` at this HEAD, the asset figures from
   `magick identify` on the committed file, and the platform behaviours from the vendored sources at
   the paths named — **re-run the instrument, do not inherit the sentence.**

6. **`TMPDIR` export reddens four UNRELATED Rust tests, deterministically** — and that is the
   mechanism behind `AGENTS.md`'s "export `TMPDIR` for the frontend command only". The four
   "no ancestor repository" tests (`commands::files::tests::completion::completion_dir_treats_a_gitignore_as_inert_without_an_ancestor_repository`,
   two in `space_walk`, and `commands::git::tests::non_git_directory_returns_none`) **pass with
   `TMPDIR` unset and fail deterministically with it set anywhere**, including a fresh directory on
   the same disk. Cause: the `ignore` crate's `require_git` walk consults a parent chain that can
   resolve outside `/tmp`. Verified by running
   `cargo test --lib non_git_directory_returns_none` with `TMPDIR` set → FAILED, exit 101. **A known
   gap, not a code change**: it is a test-environment trap, and it is recorded here because a tray
   branch is where someone will first hit it and misattribute it.

## Known gaps, stated not hidden

Each of these is a decision to leave something, with the reason. None is an oversight.

- **A watcher appearing AFTER launch is not detected, and the ADR used to claim otherwise.** The
  tray's presence answer is written once, by `install`, into the `INSTALL_OUTCOME` thread-local;
  `status_notifier_host_probe()` has a single call site and it is inside `install`. So a desktop where
  the SNI host starts *after* the app — a panel that loads late, a session where the watcher's D-Bus
  name is claimed by something that starts slower than `.setup()` — gets no tray for the whole life of
  that process, and the close gate keeps reading the boot answer. **This is exactly the bug class this
  ADR cites against caching** (Chromium #580998950, tray-icon #372), and the design does not fix it;
  the sentence that said it did has been corrected (§*The Linux probe*). The fix is a re-probe on a
  later trigger — a tray-icon menu open, a `NameOwnerChanged` subscription, or a retry on first close.
  **Deferred, not forgotten**: it pairs with autostart below, because both are about state that changes
  after launch, and doing them separately would build the same invalidation path twice.
- **`RunEvent::Reopen` is unhandled, so the macOS Dock door is dead for a hidden app.** Dock-click on
  a hidden app emits `RunEvent::Reopen`; `grep -rn 'RunEvent::Reopen' src-tauri/src` returns **zero**
  (re-verified at this HEAD). A user who hides to tray on macOS and then clicks the Dock icon gets
  nothing. **The tray icon is therefore the ONLY way back on macOS once the window is hidden** — which
  raises the stakes of the "stock GNOME / no host" row above rather than lowering them, and it is the
  first thing to build if this feature ever gets real usage. A product decision is owed, not a patch.
- **Linux tray invisibility on stock GNOME is real and is NOT a bug in this app.** No SNI host exists
  there, and `tray-icon`'s error enum cannot express "no host", so there is nothing to log and nothing
  to show. Do not file it, and do not "fix" it by probing harder.
- **The transparent-frameless hide/show flash is unmeasured on all three platforms.** Nothing in this
  work drove a compositor. A frameless, undecorated window hiding and re-showing may or may not flash
  on any given platform; the claim is untested in **both** directions and is recorded as untested.
- **The `tray-icon` `set_icon` template trap.** `TrayIcon::set_icon` hardcodes
  `icon_is_template = false` at runtime, so any future badge work that uses it will silently destroy
  macOS template rendering. Use `set_icon_with_as_template`. (§*The tray asset*.)
- **The macOS/Windows left-click asymmetry is a MENU asymmetry, not a restore asymmetry.** With
  `menu_on_left_click` at its default, BOTH platforms deliver the click to this app and BOTH then open
  a menu over the restored window; the difference is only which side of the menu the send sits on
  (Windows sends then menus in one pass, macOS sends the `Up` from `mouseUp:` and separately runs
  `performClick`). `.show_menu_on_left_click(false)` is honoured on both and is inert on Linux (§*The
  interaction model* for why the two entry points differ). **Not a bug** — the flag is what keeps the
  menu on right-click — but a reader who removes it as redundant will get a menu on every click on two
  platforms. ⚠ The restore is NOT at stake in either state; an earlier version of this bullet claimed
  macOS "consumes" the click, and that was wrong.
- **The Linux middle click is a deliberate no-op.** The ksni backend maps `secondary_activate` to
  `Click { button: MouseButton::Middle, .. }` (`tray-icon-0.25.1/src/platform_impl/ksni/mod.rs`,
  `emit_click`); `is_restore_click`'s `MouseButton::Left` filter ignores it, on purpose. A middle
  click does nothing and should not be reported as broken.
- **The show direction has no separate entry point, and that is settled rather than deferred.** An
  earlier draft of this ADR recorded a `restore_to_tray` helper held as dead code (`#[allow(dead_code)]`)
  on the argument that routing the tray menu through it would desynchronise `toggle_window_visibility`'s
  Show/Hide label. **It has been deleted**, because the argument described work that never happened:
  the tray's left click already restores via `restore_window`, the menu already drives
  `toggle_window_visibility`, and a helper nothing calls is a `#[allow(dead_code)]` pointing at a
  wiring that does not exist. Its unit assertion went with it, and that pairing was the point — the
  assertion sliced its own function by name, so once the function was gone the slice ran past the
  assert and `contains("restore_window(")` matched the assert's own literal, leaving a test green while
  asserting nothing. The show direction is `restore_window` alone.
- **No runtime verification of any of it.** No macOS host and no tray daemon exist in this repo's
  checks. Whether the icon appears, and **whether a left click restores a MINIMIZED window on Linux**,
  are unverified. The minimized-window caveat is inherited from `raise_attention_window`: on Linux
  `set_minimized` only **enqueues** onto the window's event queue while `set_focus` reads the
  `minimized` atomic synchronously, so for a minimized window the restore may log three successes and
  leave the window minimized. The reachable case after a tray click is a hidden or unfocused window,
  where the order does its job.
- **No test asserts the app hides, and there cannot be one that means anything.** There is no tray
  daemon in this repo's checks, so such a test would assert something nobody can observe. What IS
  tested is the decision table (`close_hides_only_when_the_setting_is_on_and_a_tray_is_provably_there`),
  the fail-closed install shapes, the left-click-`Up` filter, the plain-item Quit and
  `show_menu_on_left_click(false)` builder pins, the seam's completed contract, the absence of a
  `RunEvent::Exit` on the hide path, the field's defaulting, and the asset's decoded alpha. **A green
  suite here is not evidence the tray appears.**
- **Autostart (launch at login, window hidden) is a separate, later change and is NOT decided here.**
  It is the only part of the tray picture with an irreversible OS side effect, it has no first-party
  hidden-at-launch mechanism in tauri 2.12.2, and it inherits an argv-forwarding hazard through both
  existing relaunch paths. Its interaction with the `VISIBLE` flag above is exactly the case that
  makes "app-side show" the likely shape. Nothing in this branch may be read as having settled it.

## Considered options

- **Menu-only, no left-click restore (rejected).** Cheapest, and it is what the libappindicator
  backend would have forced. Rejected because the owner asked for click-to-restore and `ksni` makes it
  cheap — and because a tray whose only affordance is "open the main application" is precisely the
  thing Seelen-UI removed.
- **Fail-open on the probe (rejected).** A tray built on speculation is a broken icon on a desktop
  with no host; the shipped apps that fail open are also the ones carrying lockout bug reports. The
  asymmetry (§*The Linux probe*) decides it.
- **Default-ON close-to-tray (rejected).** Microsoft's guidance requires opt-in, and a default-ON hide
  is the failure mode with no recovery: a user who closes the window on stock GNOME gets a window
  that is gone and no icon to bring it back. Default-OFF means the feature cannot hurt a default
  install at all.
- **`window_state` flag surgery instead of an app-side show (rejected).** Dropping `VISIBLE` from the
  plugin's flags would stop the plugin ever showing the window on restore, which breaks ADR 0021's
  actual job. The gap is real and is left open with the reason (§*ADR 0021*).
- **A fixed black tray glyph instead of a template (rejected).** Illegible on a dark macOS menu bar.
  The alpha-mask + `icon_as_template(true)` shape is the one answer, and the plan's two-branch fork
  on it was a false fork (§*The tray asset*).

## Consequences

- **A default install is byte-for-byte today's behaviour.** `closeToTray: false` means Close quits;
  the tray adds an icon and a click-to-restore, and nothing else. That is what makes the change
  shippable without a migration.
- **`docs/decisions/0056-…md` gains an `## Amendment` section and its line 27 is untouched.** The
  amendment is the sanctioned instrument for changing a merged body (ADR 0140's Consequences keeps the
  append-only habit in force outside the fold), and one copy of the correction lives in that file
  rather than being restated here.
- **ADR 0021's guarantee is narrowed to first-run-only and ADR 0038's silence about visibility is
  filled — by this ADR, not by editing either file.** A reader debugging "the app came up with no
  window" should read §*ADR 0021* first.
- **The next field-adder inherits three instruments, not one list:** `pnpm build` for the required-key
  ratchet (with the third grep spelling), `magick identify` for any new icon asset, and a re-measured
  count rather than an incremented one for the settings contract block.
- **The Linux presence table is a claim about source, and it is wrong-able.** If someone drives KDE,
  XFCE, GNOME-with-the-extension or a wlroots session, the correction belongs in that table with what
  they observed. It has already needed one correction from inside this branch — the stock-GNOME
  mechanism was stated in the present tense while the probe underneath it was discarding its answer
  (§*The Linux presence, per desktop*) — so treat a mechanism sentence in that table as provisional
  until someone drives the desktop.
- **A review finding that could not be reproduced is downgraded, not deleted.** One figure in this ADR
  carried a `measured` label a second reader could not corroborate; it is now `attributed`, with who
  measured it, when, and what the mechanism check found instead (§*The deviations*, item 2;
  §*Verification*). The alternative — striking it because nobody can re-run it — would have destroyed
  the only record that the discrepancy exists.
- **Rollback is one revert of the three commits** (`tray.rs` + the icon + the manifest edges, the
  `CloseRequested` arm, the setting + switch), and after it the app has no tray and Close quits, which
  is the pre-existing behaviour. No user data is written by any of them: the only persisted change is
  an optional `settings.json` key that a pre-feature file does not have and that reads as `false`.

**What ships, named so a reader can find it rather than grep for it.** The three commits are
`f6efbd4b` (the icon, `commands/tray.rs`, the manifest edges — **evidence for a claim, not the
citation**: ADR 0125 forbids a branch-local hash as the anchor, so every fact above is anchored by
file + symbol + test name instead), `930d7e82` (the `CloseRequested` arm, `close_action`,
`ProbeOutcome`), and `a2cc1dfd` (the setting, the Switch, and the completed read). The durable
instruments are: `commands::tray` (`install`, `build`, `build_menu_for`, `is_restore_click`,
`restore_window`, `toggle_window_visibility`, `set_toggle_label`, `quit_app`, `tray_host_present`,
`tray_present`, `close_action`, `ProbeOutcome`, `close_to_tray_setting`, `handle_close_requested`,
`hide_to_tray`, `tray_icon_image`), `run_event_callback`'s `CloseRequested` arm in
`lib.rs`, `Settings::close_to_tray` and `AppSettings.closeToTray`, the General-section row labelled
"Hide to tray instead of quitting", and the ten unit tests in `commands/tray.rs`'s `mod tests` plus
`config/settings_types.rs`'s `close_to_tray_ships_off_so_a_pre_feature_file_keeps_quitting_on_close`
and `src/test/fixtures.test.ts`'s `toHaveLength(28)`.

## Verification

What was actually measured, so a reader can tell measurement from inference:

- **Re-run at this HEAD:** `magick identify -format '%wx%h colors=%k alpha_mean=%[fx:mean.a]
  corner=%[pixel:p{0,0}] centre=%[pixel:p{18,18}]' src-tauri/icons/tray-icon.png` → `36x36`,
  `colors=143`, `alpha_mean=0.119284`, `corner=srgba(0,0,0,0)`, `centre=srgba(255,255,255,1)`;
  `magick src-tauri/icons/tray-icon.png -alpha extract -threshold 0 -format '%[fx:mean]' info:` →
  `0.220679` (the any-alpha fraction, `0.2207`), and the first fully-opaque pixel at `x=17`.
- **Re-read at this HEAD, in the vendored crate sources:** `tray-icon-0.25.1`
  (`platform_impl/macos/mod.rs` — `set_icon`'s hardcoded `false`, **and** the click chain: `mouseDown:`
  ~:319-330 → `on_tray_click` ~:468-494 (no `send` inside it) with `send_mouse_event` ~:520-562 holding
  the only `TrayIconEvent::send` and mapping `MouseClickEvent.state` straight into
  `button_state`; `mouseUp:` ~:332-346 sending `Left`+`Up`; `platform_impl/windows/mod.rs` —
  `TrayIconEvent::send` at :499 before the menu branch at :501-506; `platform_impl/ksni/mod.rs` —
  `secondary_activate` → `MouseButton::Middle`; `src/lib.rs` — the gated runtime setter :527-531 and
  the ungated builder method :353), `ksni-0.3.8/src/service.rs` (the hardcoded-registration comment),
  `tauri-plugin-window-state-2.4.0/src/lib.rs` (`StateFlags::VISIBLE`, `should_show`, the gated
  `show()`), and `Cargo.lock` (tauri 2.12.2, `tauri-plugin-window-state` 2.4.0, the five added
  packages, no `libxdo`, no new `image`).
- **Inference, labelled as such wherever it appears:** the Linux geometry-survives-a-hide claim (tao
  caches geometry in atomics written by `connect_configure_event`, which `hide()` does not generate);
  the whole Linux presence table (no session was driven); the `catch_unwind` rationale (the
  `libappindicator-sys` panic path was read, not triggered); and the macOS/Windows click chains, which
  are read out of the vendored sources with symbols and line ranges rather than driven.
- **Attributed, and NOT corroborated by a second reader — do not treat as measured:** the `png` 0.18
  alpha mis-decode figure (mean alpha `1.0000`). It is reported by the implementing session of the
  tray work, 2026-12-11, at this HEAD; a later review read `png`'s source and found the mechanism
  should not fire for an RGBA source under the default `Transformations::IDENTITY`, and did not compile
  `png` to settle it. The claim is downgraded rather than deleted because the discrepancy is unresolved
  (§*The deviations*, item 2). **A `measured` label on it was an overstatement and has been removed.**
- **Not measured, and not claimable:** anything observed at runtime on macOS, Windows or a Linux
  desktop. **No tray daemon and no macOS host exist in this repository's checks**, and the checks that
  do run are type-checks plus the pure decision functions named in §*Known gaps*.

## Amendment (2026-12-12) — the `RunEvent::Reopen` Known gap is closed, on macOS only

The bullet this amends, quoted verbatim **before** the correction so the claim survives even if the
object moves (§*Known gaps, stated not hidden*):

> - **`RunEvent::Reopen` is unhandled, so the macOS Dock door is dead for a hidden app.** Dock-click on
>   a hidden app emits `RunEvent::Reopen`; `grep -rn 'RunEvent::Reopen' src-tauri/src` returns **zero**
>   (re-verified at this HEAD). A user who hides to tray on macOS and then clicks the Dock icon gets
>   nothing. **The tray icon is therefore the ONLY way back on macOS once the window is hidden** — which
>   raises the stakes of the "stock GNOME / no host" row above rather than lowering them, and it is the
>   first thing to build if this feature ever gets real usage. A product decision is owed, not a patch.

⚠ Read "this HEAD" in the quoted bullet as **the tree ADR 0141 was written in**, not the amended one:
the quote above is verbatim and so still says `grep -rn 'RunEvent::Reopen' src-tauri/src` returns
**zero**, and that was true of its own tree. At the amended tree the same grep returns **hits** —
`run_event_callback` in `src-tauri/src/lib.rs` now matches, because this very feature added the arm
below — so a reader who takes the quoted "zero" for the current state will draw exactly the wrong
conclusion from it. The bullet's zero is a fact about the past, not a claim about here.

**The decision that was owed is now made, and the bullet is closed.** `run_event_callback` in
`src-tauri/src/lib.rs` handles the event: a new `if let` arm reveals the window when
`has_visible_windows` is false, through
`crate::commands::window_state::raise_attention_window` — the same reveal the tray's left click uses,
so the two doors cannot disagree about what "show the window" means.
`run_event_callback_handles_reopen_and_does_not_move_the_exit_arm` pins the arm's existence, its
`&event` binding, its reveal path, its placement between the `CloseRequested` and `Exit` blocks, and
the absence of the two forbidden helpers.

### Closed on macOS only, and why that is the whole of the fix

`RunEvent::Reopen` carries `#[cfg(target_os = "macos")]` at tauri 2.12.2 (`tauri-2.12.2/src/app.rs`),
so the arm is gated to match and **the variant does not exist on Windows or Linux** — there is no code
there to gate off. This is a platform claim rather than a scope concession, and it has two
consequences, stated rather than implied:

- **The Linux "only way back" row is UNCHANGED, and its stakes FALL rather than rise.** Linux has no
  `Reopen` analogue, so nothing here touches that row; and because the chosen hidden-launch scope is
  macOS/Windows-only, Linux never hides in the first place. A row whose stakes were raised by "the tray
  is the ONLY way back" describes a state Linux will not be in — the bullet's stakes-raising clause was
  about the macOS gap, and on Linux it was always inert.
- **Nothing here is evidence about macOS behaviour.** There is no macOS host and no tray daemon in this
  repo's checks. What is verified is that the arm compiles, is `cfg`-gated off Windows
  (`cargo check --target x86_64-pc-windows-gnu --all-targets`), and that the pin's source assertions
  hold. The Dock behaviour itself is unobserved and is recorded as such.

### The stale tray label is an accepted consequence, not an oversight

After a Dock reveal the tray menu item can still read "Show window" over a window that is up. This is
**deliberate**, and the reason is a pin rather than a preference:

- The reveal does **not** route through `commands::tray::restore_window`. That helper is private, has
  no callers outside `tray.rs`, and reaching it would mean widening visibility into a module whose
  source text is pinned by six `include_str!("tray.rs")` tests. It would also relabel the item, and
  `every_path_that_moves_the_window_moves_the_label_with_it` counts `set_toggle_label` calls in that
  file's production half at **exactly two** — the menu toggle and the left-click restore. A third call
  would redden the pin that exists precisely to keep the label in step with the window.
- Calling `raise_attention_window` directly leaves that count at two and leaves the label untouched.
  The label is therefore stale after a Dock reveal until the next tray click rewrites it. **The label
  swap is cosmetic and the reveal is not**, so the trade is a stale string against a dead Dock icon. A
  future change that wants both must widen that pin's contract deliberately, not incidentally.

### Why this arm does not re-open the key-focus question

The arm does **not** call `grab_webview_key_focus`, and the pin forbids it. The live macOS hazard is
carried by **ADR 0057** and **ADR 0061** — not by ADR 0056: 0056 is superseded twice, by 0057 and then
by 0061, and §*ADR 0056 — the "no tray" premise, amended* above is correct only as far as it goes.
Tauri's macOS `Webview::focus()` runs `self.webview.window().unwrap()` before `makeFirstResponder`, so
a webview ever detached from its window turns a grab inside this event-loop callback into a **panic**.
This arm is a restore without a preceding hide, so it creates no hide-then-restore
map-without-a-focus-widget path; that residual risk stays where ADR 0056's own amendment put it, beside
`commands::tray::restore_window`, and is not restated here as settled.

### Instrument

Amendments remain the only sanctioned instrument for changing a merged body; **this ADR carries that
rule and credits ADR 0140 for it.** ⚠ ADR 0140's file is **on `main`** — it landed with the ADR-archive condensation, PR #272, as
`0140-the-adr-archive-is-condensed-in-place-and-slug-preserved-replacing-the-append-only-convention.md`
— so cite this file for the rule and 0140 for the credit. The credit is still correct even though that
file superficially reads as a contradiction, because its supersession is scoped: ADR 0140 retires the
append-only convention **for the files its fold touched, and only for that pass** — its own
*Consequences* section says *"outside this pass, the rule stands, `0125`'s carve-out is unchanged, and
amendments remain the only sanctioned instrument for changing a merged body."* **ADR 0141 is not one of
the files that fold touched**: main's copy of this file is **58546** bytes, the pre-amendment body with
no amendment stack folded in, and neither the condensation commit nor that file's text names `0141`
anywhere. ADR 0140 is therefore no licence to rewrite ADR 0141's body in place. This is the form `0113`'s
and `0056`'s existing amendments already use, and
the body above is unmodified by it.

## Amendment (2026-12-12) — the "the arm compiles" claim above was false when written, and the arm is now cfg-free

The bullet this amends, quoted verbatim **before** the correction, for the same reason §*Amendment
(2026-12-12)* quotes its own: so the claim survives the object it is being retracted from. It is
`:772-775` (this file's 0-based line labels, matching `:756` and `:773` above), byte-identical and
unmodified — this amendment deletes nothing, and `:773` is still there saying what it said:

> - **Nothing here is evidence about macOS behaviour.** There is no macOS host and no tray daemon in this
>   repo's checks. What is verified is that the arm compiles, is `cfg`-gated off Windows
>   (`cargo check --target x86_64-pc-windows-gnu --all-targets`), and that the pin's source assertions
>   hold. The Dock behaviour itself is unobserved and is recorded as such.

`:773` is the only claim in this file that the **Reopen arm** compiles. The other four `compil*`
hits are about something else and are untouched by it: `:79` (the key-focus builder's generated code),
`:212`, `:522` and `:725`.

### The claim was false at the moment it was written, and the evidence is PR #277

Not "later falsified" — **false when written**. PR #277's `macos-latest` leg was red at
**`cargo clippy` on both of its runs**, `48912806302` (push) and `48912824283` (pull_request), both
`failure`, on the macOS leg alone — ubuntu, windows and Shell scripts all green. Four errors, all on
PR-added lines: **E0638 ×1, E0308 ×2, E0277 ×1**. So the arm had not compiled *anywhere* — not on
macOS, which is where it was meant to run, and not anywhere else, which is what "compiles" in `:773`
would have to mean.

And because `cargo clippy` was step 10 and it failed, **every step after it reported `skipped`**:
`cargo test` never ran, so **this ADR's own pin test never executed on the one platform the arm was
gated to**. The claim was therefore not merely unproven; the one instrument named as its backing had
never reached the assertion.

⚠ The fix commit is **not citable**: `4285e516` is squash-merge-orphaned —
`git merge-base --is-ancestor 4285e516 main` returns **1** — and its content reached `main` inside
`9e8f6aa9`. Per ADR 0125, cite **PR #277** and the run ids, never the hash. The hash is named here
only as orphaned, which is the one use a hash may still have in this directory.

### The mechanism: a claim no instrument in this repository can verify

Generalise it, or it gets re-made. **A `#[cfg(target_os = "macos")]` block is not type-checked on this
Linux host.** The host bar compiles the `linux` and `unix` arms; `cargo check --target
x86_64-pc-windows-gnu --all-targets` compiles the Windows arm *and* sets `unix = false`, which strips
the `#[cfg(unix)]` arms too — so it proves something real, just not about this block. **No instrument
in this repository's local build bar can verify that a macOS-gated block compiles.**

So `:773`'s sentence is not a small overstatement about one arm; it is an **instrument claim about a
verification the named instrument cannot perform**. That is this whole card's thesis in one sentence,
written by the card it indicts: a claim of compilation verification was made by an instrument that
cannot compile the thing. The measurements behind this paragraph are in
`docs/features/macos-cfg-known-gaps.md` §*1. The negative claim, as a rule* — and the rule the next
macOS change should inherit is there in §*4. The seam rule that replaces the blind spot*.

### What changed

Card #112, on PR #278:

- **The decision moved out from behind the cfg.** It now lives in
  `src-tauri/src/commands/window_state.rs::reopen_action(has_visible_windows: bool) -> ReopenAction` —
  which takes **no platform at all**, and is compiled and unit-tested **on every host**. The
  `#[cfg(target_os = "macos")]` survives on the two lines that are unavoidable: the `if let` naming a
  variant that genuinely does not exist off-platform, and the irrefutable two-line match on
  `ReopenAction` whose exhaustiveness the compiler checks on every host.
- **The pin test is no longer macOS-gated.** `run_event_callback_handles_reopen_and_does_not_move_the_exit_arm`
  is a plain `#[test]` in `lib.rs`'s `mod tests` (`#[cfg(test)]` only), so it executes on Linux today.
- **`Lint, test, and build (macos-latest)` is a required status check** — verified live against ruleset
  `23875921` at `2026-12-12`: `required_status_checks` carries exactly that one context, with
  `strict_required_status_checks_policy: false` and `do_not_enforce_on_create: true`. CI on `bf7ba63d`
  is green on all four legs. Before this the macOS leg could be merged past — the residue note in
  `docs/features/macos-cfg-known-gaps.md` §*6 records 9 of 42 mergeable merged PRs merging with a red
  run on their head SHA — so this is the first gate that makes the blind spot a merge block rather
  than a footnote.
- **One thing the plan claimed and measurement refuted, recorded here rather than repeated.** The same
  card added a `concurrency:` block to `ci.yml` expecting it to collapse the duplicate `push` +
  `pull_request` runs. It did **not**: `github.ref` differs per event — `refs/heads/…` against
  `refs/pull/278/merge` — so both halves of the group key differ and both runs still happen.
  `docs/features/macos-cfg-known-gaps.md` §*7.2. The double-trigger fix in `ci.yml` — and the claim it
  did NOT deliver* carries the measurement.

### The pin test kept its name, and why that is worth writing down

`:756` cites `run_event_callback_handles_reopen_and_does_not_move_the_exit_arm` verbatim. Task 1
deliberately did **not** rename it: `docs/decisions/` line anchors are unrecoverable once orphaned —
AGENTS.md counts 3,976 lines outside `docs/decisions/` citing an `ADR NNNN` and 16 `:LINE` anchors,
with **no test, script or CI step reading the directory** — so a rename would orphan that citation
silently and forever. The citation at `:756` therefore stays valid.

**But the name now under-describes the test**, and a reader taking it literally will under-read what
is pinned. It no longer pins only the macOS arm: it pins the cfg-free seam too — that
`reopen_action` is what the arm dispatches to, and that the arm's two forbidden helpers
(`grab_webview_key_focus`, `set_toggle_label`) are still absent. The name is a citation target now,
not a description, and that is a deliberate trade rather than an oversight. It is recorded here rather
than repaired in the ADR, because this ADR's body is append-only and the name is load-bearing.

### What is STILL not verified — unchanged by any of this

- **The Dock behaviour itself is unobserved.** `reopen_action` makes the *decision* testable
  everywhere and the *event* testable nowhere: `has_visible_windows` is a field of a macOS-gated
  variant, so on any other platform its value cannot be produced by the real event at all — only
  chosen by a test. No test in this repository, on any OS, observes whether a Dock click surfaces the
  window.
- **The macOS app has never been confirmed to launch** (card #99). Type-checking is not launching.
- **The `if let` pattern is still macOS-gated, and must be** — the variant genuinely does not exist on
  Windows or Linux at tauri 2.12.2. What the seam recovered is the decision's type-checking and
  testability, not the arm's reachability.

`:773`'s last clause was right all along and this amendment does not disturb it: **the Dock behaviour
itself is unobserved and is recorded as such.** What was false was only the middle of the sentence —
"the arm compiles" — and the instrument it named.

## Amendment (2026-12-12, review round 1) — three claims the amendment above made that this branch's own thesis forbids

Card #112's review round 1 found the amendment above writing NEW unverifiable claims while removing
old ones. That is this ADR's whole thesis committed inside the file that records it, so all three
are corrected here — appended, not edited. The amendment above is left byte-identical and each
offending sentence is quoted verbatim **before** its correction, for the same reason the earlier
amendments quote their own: the claim survives the object it is retracted from. This amendment
deletes nothing.

### 1. "It pins the cfg-free seam too" is false — no needle in the pin test sees the seam

Quoted verbatim from §*The pin test kept its name, and why that is worth writing down*, unmodified:

> It no longer pins only the macOS arm: it pins the cfg-free seam too — that `reopen_action` is what
> the arm dispatches to, and that the arm's two forbidden helpers (`grab_webview_key_focus`,
> `set_toggle_label`) are still absent.

**Measured at this tree: zero occurrences of `reopen_action` or `ReopenAction` in the pin test's
body.** Counted by symbol, so it does not rot when a line above it moves:
`awk '/fn run_event_callback_handles_reopen_and_does_not_move_the_exit_arm/,/^    }$/'
src-tauri/src/lib.rs | grep -c 'reopen_action\|ReopenAction'` → **`0`** (the `grep -c` exits 1 on a
zero count, which is the expected outcome, not a failure).
The five needles are what they were before the refactor: the literal `if let tauri::RunEvent::Reopen`;
a `despace`-normalised `RunEvent::Reopen{has_visible_windows,..}=&event` bind;
`contains("crate::commands::window_state::raise_attention_window")`; the ordering check
`CloseRequested < Reopen < Exit`; and the forbidden-helper absence check. Not one of them names
`reopen_action`.

Worse, the sentence's own justification does not hold. Needle 3 is a `String::contains` for
`…::raise_attention_window`, which is a **strict substring** of `…::raise_attention_window_inner`,
and `_inner` is what the arm actually calls (`lib.rs:1076`). So needle 3 is satisfied identically by
the old in-arm decision and by the new dispatch, and a mutant reverting the arm to the old
`if !*has_visible_windows` leaves **all five green**. The one clause that was true — the two
forbidden helpers are still absent — pins their absence and says nothing about the join.

**What is true instead:**

- The pin test pins the **arm's source text and its position between its neighbours**. That is all
  five needles are, and it is worth exactly that much.
- The **seam** is pinned by `window_state.rs`'s **four ungated tests** —
  `a_dock_reopen_with_no_visible_window_reveals_it`,
  `a_dock_reopen_that_already_has_a_visible_window_is_ignored`,
  `the_reopen_decision_maps_the_two_answers_to_different_arms` and
  `the_reopen_decision_has_no_third_state`. They cover the **function**: its truth table, that the
  two answers land on different variants, and that no third variant arrives without the match being
  updated.
- **NOTHING IN THE REPOSITORY PINS THE JOIN BETWEEN THEM.** A call-site change to
  `reopen_action(!*has_visible_windows)` — the negation moved out of the function and onto the call —
  is **green on all three platforms**: the four tests still exercise the function directly and never
  see the call site, and none of the five needles matches the token `reopen_action` at all. The gap
  is **documented here rather than closed with a sixth needle**, because a needle costs a code line
  in `lib.rs`, and `lib.rs` is at exactly its 795-of-795 baseline: `scripts/check-file-size.sh`
  refuses `measured > baseline`, and moving that baseline is not this card's to make.

**The disagreement between the two files is resolved in favour of the accurate one.**
`window_state.rs`'s `reopen_action` doc already said the five needles "all … match text appearing
nowhere in this file", which correctly denies that they see the decision. The amendment above sided
with the weaker claim; this paragraph sides with the stronger one, and the weaker sentence above is
therefore retracted.

### 2. "The irrefutable two-line match whose exhaustiveness the compiler checks on every host" is false twice

Quoted verbatim from §*What changed*, unmodified:

> The `#[cfg(target_os = "macos")]` survives on the two lines that are unavoidable: the `if let`
> naming a variant that genuinely does not exist off-platform, and the irrefutable two-line match on
> `ReopenAction` whose exhaustiveness the compiler checks on every host.

Two errors in one sentence.

**(a) An `if let` has no exhaustiveness to check.** `if let` is the *non-exhaustive* form by
definition; a pattern that does not bind every case is exactly what it is for. Nothing about it is
checked for coverage on any platform.

**(b) The `match` is not on "two lines", it is not irrefutable, and it is not compiled off macOS.**
It is **six lines** — `match … {`, two arms, the closing `}` — and both of its arms are **refutable**
(enum-variant patterns), which is what makes it exhaustive rather than irrefutable. More important,
the structure at this tree is `#[cfg(target_os = "macos")] if let … { match … }` (`lib.rs:1045-1080`,
the `cfg` at `:1045` and the block's closing brace at `:1080`): the `match` sits **inside** the gated
block, so on Linux and Windows the whole thing — pattern and match alike — is stripped before the
compiler sees it. Nothing inside that arm is compiled off macOS. That is not a small imprecision; it
is the exact shape of the claim the amendment above exists to retract, re-made three paragraphs later
in the same file.

**What is actually true, and it is still the argument the card's `done-when` needs:**

- The **DECISION** lives in `window_state.rs` as an ungated `pub(crate) fn reopen_action` plus an
  ungated `pub(crate) enum ReopenAction`. It **is** type-checked and unit-tested on **every host** —
  that is the whole point of the seam, and it is what satisfies the card.
- `the_reopen_decision_has_no_third_state` carries an exhaustive `match` with **no `_` arm** that
  runs on every platform, so adding a third variant reddens **that** match (and would also redden the
  arm's own match on macOS, where the block is compiled).

**MEASURED, this tree, `rustc` 1.99.0 — the pinned toolchain — four probes, each with a copy of this
repo's `rust-toolchain.toml` beside it so the probe uses the pinned compiler. Branching on exit
codes, never on a grep of the output:**

| Probe | Shape | `rustc --edition 2021` exit |
|---|---|---|
| A | two variants, exhaustive `match`, no `_` arm — **ungated** | **0** |
| A2 | A plus a **third** variant | **1** — `error[E0004]: non-exhaustive patterns: \`ReopenAction::Minimize\` not covered` |
| B | enum and exhaustive `match` both **inside `#[cfg(target_os = "macos")]`**, two variants | **0** |
| B2 | B plus a **third** variant | **0** — no `E0004`, `stderr` 0 bytes |
| control | B2 with `--cfg 'target_os="macos"'`, so the predicate is true | **1** — `E0004`, confirming B2's silence is the strip and not a lax compiler |

So: the ungated exhaustive match is the instrument that catches a third state **on every platform**,
and the same construct inside a false `cfg` is no instrument at all. Both figures are re-measured
here, not cited.

### 3. `reopen_action`'s doc names a mutant the refactor deleted

Quoted verbatim from `src-tauri/src/commands/window_state.rs`, unmodified:

> Inverting the branch is a one-token change — `!*has_visible_windows` to `*has_visible_windows` —
> that leaves the arm type-correct AND leaves the source pin green […] no needle can see it either.
> These four can.

The named mutant **no longer exists in the source**. `git show 08b07269 --
src-tauri/src/commands/window_state.rs` shows the function was ADDED as
`if has_visible_windows { Ignore } else { Reveal }` with no `!` anywhere in it, so there is no
in-function negation left to invert. Its equivalent today is a negation at the **call site** —
`reopen_action(!*has_visible_windows)` in `lib.rs` — and that is caught by **none of the four and
none of the five**, for the reason §1 gives: nothing reads the call site. The function's own doc and
the test-module banner both still describe the deleted shape, and `docs/features/macos-cfg-known-gaps.md`
§4 still asserts the exhaustiveness the match cannot supply.

**The credit is kept, not withdrawn.** The four genuinely do catch inversions *inside* the function,
and the reviewer built those mutants and confirmed it: swapping the two bodies reddens
`the_reopen_decision_maps_the_two_answers_to_different_arms`, and flipping either branch reddens its
own test. What the four do **not** catch is the join, and the doc now says so in the same breath
instead of leaving it implied.

All three corrections are comment-only. No code line changed in any file, `lib.rs` is still at
**795 of 795**, and the gap §1 describes is now recorded rather than papered over with a needle.

## Amendment — review round 2 of card #112: five more unverifiable claims, including three inside the round-1 amendment above

Five claims of the class this branch exists to remove survived round 1. Three of the five are in
**this file's own round-1 amendment**, above, unmodified — the amendment that corrected three such
claims introduced three more. They are corrected here rather than edited in place, because
`docs/decisions/` is append-only: the offending sentences are quoted verbatim first, so each claim
survives the correction retracted from it, exactly as the two amendments above do. The round-1
amendment is left byte-identical. This amendment deletes nothing.

### 1. Four of the five `lib.rs` line citations in the round-1 amendment are unsymbol-anchored

Quoted verbatim from §1, unmodified:

> and `_inner` is what the arm actually calls (`lib.rs:1076`).

And from §2, unmodified — two citations in one sentence:

> the structure at this tree is `#[cfg(target_os = "macos")] if let … { match … }` (`lib.rs:1045-1080`,
> the `cfg` at `:1045` and the block's closing brace at `:1080`)

All four resolve at the tree that wrote them. None of them should exist. `lib.rs` is at exactly its
**795-of-795** baseline, so a single code line added above the arm shifts every one of them at once —
and the subject of this branch is that file, which is the file most likely to grow. AGENTS.md's rule
is that a `file:line` citation is dead within one branch; this amendment violated it four times while
citing the rule, three paragraphs below a `file:line`-free `awk` command that finds the pin test
**by symbol** and does not rot.

**Replaced, in every file, with the symbol anchors:**

| Was | Now |
|---|---|
| `` `lib.rs:1076` `` | the `raise_attention_window_inner` call inside `run_event_callback`'s `ReopenAction::Reveal` arm |
| `` `lib.rs:1045-1080` `` | the `#[cfg(target_os = "macos")]` directly above the `if let tauri::RunEvent::Reopen` in `run_event_callback`, and that block's closing brace |
| `` `:1045` `` | that same `#[cfg(target_os = "macos")]` |
| `` `:1080` `` | that same block's closing brace |

The same substitution was made at `docs/features/macos-cfg-known-gaps.md` §4's `lib.rs:1045-1080`,
which is the fifth and last. **No `lib.rs` line-number citation remains anywhere in either file** —
the only `lib.rs:<n>` strings left in this ADR are `lib.rs:353`, which names a site in a
*dependency-free* reading of this crate's own tray wiring, and the vendored-crate paths
(`tray-icon-0.25.1/src/lib.rs:527-531`, `tauri-plugin-window-state-2.4.0/src/lib.rs:56`), which are
citations to third-party sources at a pinned version and do not move when this repo does.

### 2. §2's "four probes" is five rows, and every row's exit code is quoted

Quoted verbatim from §2's lead-in, unmodified:

> **MEASURED, this tree, `rustc` 1.99.0 — the pinned toolchain — four probes, each with a copy of this
> repo's `rust-toolchain.toml` beside it so the probe uses the pinned compiler.

The table directly beneath it has **five** rows: A, A2, B, B2, and `control`. The count in the prose
is wrong, and it is the third copy of the same wrong count — `docs/features/macos-cfg-known-gaps.md`
front matter said "the four `rustc` probes §4 names" over the same five-row table, and §4's own
table is the five rows both prose passages were summarising.

**Corrected: five probes.** The `control` row is not decoration and is not foldable into the other
four. B2's **0** is only meaningful because the control prints **1**: B2 and the control differ in
exactly one token (`--cfg 'target_os="macos"'`), so the control is what distinguishes "the compiler
stripped the block" from "the compiler is lax". Dropping it from the count while keeping it in the
table is what made the prose and the tables disagree.

**All five exit codes are quoted** — A → 0, A2 → 1, B → 0, B2 → 0, control → 1. The round-1 claim
that "two of those four exit codes are quoted" understated even its own table, which quotes five.

### 3. `window_state.rs`'s test-module comment claimed a guarantee the arm cannot give

Quoted verbatim from `src-tauri/src/commands/window_state.rs`, inside
`the_reopen_decision_has_no_third_state`'s `match`, unmodified:

> // NO `_` arm: adding a variant reddens THIS match, which is a
> // compile-time assertion that a third state cannot arrive without the
> // call site in `lib.rs`'s `Reopen` arm being updated to answer it.

**It does not reach the arm.** MEASURED at this tree,
`grep -rn "reopen_action" src-tauri/ --include=*.rs` returns 15 lines, of which **7 are code** once
comment lines are excluded: the definition, **five** in this file's own tests, and **exactly one** in
`lib.rs` — the `match` in `run_event_callback`'s `Reopen` arm. Nothing else in the tree reads the
symbol, so there is no second instrument that would notice a third variant arriving.

And that one arm cannot redden anyway, for the reason §2(b) of the amendment above already
established: the arm's `match` is **inside** `run_event_callback`'s `#[cfg(target_os = "macos")]`, so
it is stripped on Linux and Windows. On macOS the reddened site is the *test's* match, not the arm's,
and nothing in the error points a reader at the arm. So the comment described an assertion that
exists on no platform: not on Linux or Windows, where the arm is not compiled, and not on macOS,
where what reddens is a test.

**This is the same claim the round-1 amendment retracts in §3 of that amendment**, and `a1909828`
retracted it in two other places in the same change — `reopen_action`'s own doc, which now says the
call-site join is "caught by none of the four and none of the five", and `lib.rs`'s pin-test banner.
Two of the three corrections landed. This fourth copy, sixty lines below the doc that retracted it,
survived the commit that was correcting the class.

**Corrected** to claim only what the instrument verifies: adding a variant reddens **that** match on
every platform; it does **not** reach the arm, because the arm is inside the `cfg` and stripped
elsewhere and nothing else in the crate reads the symbol; the join gap is pointed at
`reopen_action`'s doc.

### 4. Two `MEASURED` sentences in `reopen_action`'s doc quoted commands whose figures they did not print

This is the **second** correction to these two sentences, and the first correction is itself part of
the finding. `0ec2f485` is titled "correct two wrong citations" and its body claims "all nine
`attention/sound.rs` sites" — the file carries ten, and its message is the same kind of unanchored
figure this amendment is correcting. (Its companion claim, "of the 18 real `allow(dead_code)`
attributes exactly THREE are `cfg_attr(not(test), …)`", does hold at that tree: 18 non-comment
occurrences tree-wide, and 3 of the quoted pattern — re-measured here rather than taken on trust.)
So the commit that exists to make these counts right left one wrong count standing in the same
paragraph. The rule adopted here is therefore: **no figure is written down unless the exact command
that produces it is written next to it, and the figure is whatever that command prints.**

Quoted verbatim from `src-tauri/src/commands/window_state.rs`, unmodified:

> MEASURED, `grep -rn 'cfg_attr(not(test), allow(dead_code))'
> src-tauri/src --include=*.rs`: 3 sites — two here, `history.rs`'s
> `session_recency_rows` the only other; `linux_env.rs`'s is the
> `not(any(target_os = "linux", test))` hybrid.

The command quoted, run verbatim, prints **4** lines. It prints 4 because the doc comment
quoting the pattern is itself a hit: one of the four is this very sentence. The doc's own figure of
3 is right about *attributes* and wrong about *what it commanded* — the command does not count
attributes. The `linux_env.rs` clause is also ungrounded by the command it sits under: that file
carries `not(any(target_os = "linux", test))`, which the quoted pattern does not match **at all**, so
`linux_env.rs` is not one of the 4 and was never a candidate for the 3.

> The CLOSER precedent is the "caller exists but is platform-gated" family: 14 `not(target_os = "linux")`
> sites — `attention/sound.rs`'s fallback-sound-cache helpers (9) and
> `update.rs`'s relaunch four (4) are all but one; the last is
> `key_focus.rs`'s `worker_program_from`.

Run with comment lines excluded the pattern gives **18**, not 14. `attention/sound.rs` carries **10**
matches, not 9. `key_focus.rs` carries **2**, not the 1 the "the last is" phrasing implies. And the
enumeration omits two files entirely — `commands/settings.rs` and `commands/tray.rs`, one site each —
so 9 + 4 + 1 does not close against any total, real or quoted.

**Corrected**, both sentences now anchored on symbols rather than line lists, each figure named as
MEASURED with its command and the date it was re-run (2026-12-12), and the arithmetic restated only
in the form that closes: the `not(target_os = "linux")` family is **19 lines raw / 18 with comment
lines excluded**, splitting by form into **14** `#[cfg_attr(…, allow(dead_code))]` attributes and
**4** `#[cfg(…)]` sites, the 14 being `attention/sound.rs` 9, `update.rs` 4 and `key_focus.rs` 1.
Where an enumeration would not close, the enumeration was dropped rather than adjusted to fit a
total.

### 5. What this round did not touch, and why that is a limit rather than an oversight

The call-site join gap §1 of the round-1 amendment records is **still open**. It is not closed here
because closing it needs a sixth needle in `lib.rs`, a needle costs a code line, and `lib.rs` is at
exactly its **795-of-795** baseline, which `scripts/check-file-size.sh` refuses to let
`measured` exceed. Moving that baseline is not this card's to make. Every correction in this
amendment is comment-only, and `lib.rs` measured **795** code lines before and **795** after.

## Amendment (2026-12-12, review round 3) — §4's corrected figure went stale on the commit that corrected it

This amendment is a re-measurement, not a correction of the prose above. Nothing in this file is
edited; the two findings of review round 3 are recorded here and in the sources they concern.

### 1. The `not(target_os = "linux")` family is 21 raw / 18 filtered, not 19 / 18

§4 of the round-2 amendment above ends by adopting a rule: **no figure is written down unless the
exact command that produces it is written next to it, and the figure is whatever that command
prints.** The figure that rule produced — **19 lines raw / 18 with comment lines excluded** — was
wrong at the moment it was written, and it was wrong in the one way the rule cannot prevent.

Run verbatim, from the repository root. Measured at `8e423d8a` BEFORE this round's edits, and
re-run AFTER them — the two figures do not move, because the doc comment that was corrected quotes
the pattern on comment lines, which is exactly what the second command drops:

    grep -rn 'not(target_os = "linux")' src-tauri/src --include=*.rs | wc -l
    grep -rn 'not(target_os = "linux")' src-tauri/src --include=*.rs \
      | grep -vE ':[0-9]+:[[:space:]]*(//|///|\*)' | wc -l

The first prints **21**; the second prints **18**. §4's 18 is right. §4's 19 is not: the raw figure
is 21. And `src-tauri/src/commands/window_state.rs`'s `ReopenAction` doc quoted 19 with the gloss
"19 because this doc quotes the pattern once" — it quotes the pattern **three** times, not once, and
21 − 18 = 3 closes the arithmetic exactly.

The 19 was not invented. At `a1909828` the command printed **19** with exactly **one** comment line,
so 19 = 18 + 1 was true when it was measured. The edit that put the figure into the doc then added
two further self-referencing lines — the command line and the `#[cfg_attr(…)]` form line — and the
figure moved stale without a single character of it changing. The correction of one stale figure
produced the next, on the same commit.

That is the mechanism worth recording, because it is not the one §4 of the round-2 amendment
guards against. §4's rule fixes the *command*: write it down and use its output. It does nothing
about a *self-referential* figure, where the act of documenting the count changes the count, and
the guard that would catch it is not a better command but a stamp naming the commit the figure was
read AT. Both `window_state.rs`'s doc and the corrected sentence below now do that.

**Corrected**, and re-stamped with the commit as well as the date: the `not(target_os = "linux")`
family is **21 lines raw / 18 with comment lines excluded** (both re-measured 2026-12-12, before and
after this round's edits at `8e423d8a`, by the two commands above), splitting by form into **15**
`#[cfg_attr(…, allow(dead_code))]` lines and **5** `#[cfg(…)]` lines, of which **3 + 2** are this
file's own doc comment and so fall out of the filtered figure: **14** attributes and **4** sites.
Per file, comment lines excluded: `attention/sound.rs` **10**, `commands/update.rs` **4**,
`commands/key_focus.rs` **2**, `commands/tray.rs` **1**, `commands/settings.rs` **1** — 10 + 4 +
2 + 1 + 1 = 18, which closes. §4 of the round-2 amendment was right about the filtered figure,
about `attention/sound.rs` carrying 10, and about `commands/settings.rs` and `commands/tray.rs`
being missing from the enumeration; its raw figure and its 14 + 4 = 18 split were the parts that
did not hold.

### 2. The `%b` justification in `scripts/check-lib-size.sh` was false, and the hoist regressed operator output

The round-2 commit that hoisted the leading-zero prose into `PLAIN_INT_WHY` replaced three
`echo` calls with `printf '%b\n'` and justified it: *"`printf '%b\n'` and NOT a bare `echo`: the
text carries a literal backslash before the backticks around `08`, and `%s` would hand that
backslash to the operator while `%b` resolves it."*

Both halves of that sentence are false, and the second half describes a regression rather than a
fix.

- **The stated distinction does not exist.** `%b` expands `\n`, `\t`, `\\`, `\0` and `\e`; it does
  not expand `` \` ``. Measured on the exact string, `printf '%b\n'` and `printf '%s\n'` emit
  **identical** bytes. The choice of `%b` over `%s` changed nothing.
- **The hoist nonetheless regressed the output.** The old form was a *double-quoted* `echo`
  carrying `` \`08\` ``, and inside double quotes the shell strips the backslash before each
  backtick. The hoist moved the text into a *single-quoted* variable, where a backslash is literal,
  and then printed it — so every operator saw `` \`08\` `` where they used to see `` `08` ``, on all
  **three** refusal paths (the two `--code-lines` flag arms and the malformed-ledger-row refusal).
  The figure was restored but the rendering was not, and nothing in the suite could have told.
- **Nothing guarded it.** `scripts/check-lib-size.test.sh` asserted exit codes on every case and
  prose on none, so a green suite sat on top of a user-facing regression. This is the same class as
  the round-2 finding about unasserted claims, one layer out: the instrument whose absence let it
  through was an `assert_contains` on the rendered refusal, and it is added now.

`PLAIN_INT_WHY` is unchanged in shape — hoisting three copies of one sentence into one is still
right, and the copies were byte-identical when hoisted — and its body is now the plain form with no
escapes, printed with `printf '%s\n'`. The false `%b` rationale is deleted rather than corrected,
because there is no true version of it to leave behind.

### 3. What this round did not touch

`src-tauri/src/lib.rs` is not edited. It measured **795** code lines before this round and
**795** after, by `grep -vcE '^[[:space:]]*(//|\*|/\*|$)' src-tauri/src/lib.rs`, and it needs no
edit: the stale figure it would have been implicated in lived in `window_state.rs`'s doc and in
this file, and both are now corrected where they are. The call-site join gap §1 of the round-1
amendment records remains open, for the same reason §5 of the round-2 amendment gives: a needle
costs a code line and `lib.rs` is at its 795-of-795 baseline.

Cross-references in this amendment are prefixed by their own section rather than written as a bare
`§N`. Bare `§2` is scope-ambiguous once amendments stack: it can mean the round-1 amendment's §2,
the round-2 amendment's §2, the section of this one, or a `§2` of
`docs/features/macos-cfg-known-gaps.md`. Every bare `§N` written before this amendment is left
exactly as it stands — this file is append-only, and renumbering an existing reference would be an
edit dressed as a clarification.

## Amendment (2026-12-12, review round 4) — the split that does not close, and a stamp that called itself a fixed point

Two findings, both of them arithmetic rather than intent. Nothing above is edited. Every figure in
this amendment was run by hand at `abd6dc59`, before this amendment's own text existed; the
commands are printed beside their figures, per the rule §4 of the round-2 amendment adopted and
the round-3 amendment's §1 both rely on.

### 1. The raw split does not close: 21 = 15 + 5 + 1, and the subtraction is 1 + 1, not 3 + 2

Retracted verbatim, from §1 of the round-3 amendment above, unmodified:

> splitting by form into **15** `#[cfg_attr(…, allow(dead_code))]` lines and **5** `#[cfg(…)]`
> lines, of which **3 + 2** are this file's own doc comment and so fall out of the filtered
> figure: **14** attributes and **4** sites.

Three things are wrong with it, and they are three different errors.

**The split does not close.** 15 + 5 = 20 against a raw figure of 21. One line is missing from the
enumeration. It is `src-tauri/src/commands/window_state.rs:168`, which quotes the `grep` command
itself; it carries the pattern and is neither a `#[cfg_attr(…)]` attribute nor a `#[cfg(…)]` site.

    grep -rn 'not(target_os = "linux")' src-tauri/src --include=*.rs | wc -l                                  -> 21
    grep -rn 'not(target_os = "linux")' src-tauri/src --include=*.rs | grep -c 'cfg_attr'                       -> 15
    grep -rn 'not(target_os = "linux")' src-tauri/src --include=*.rs | grep -v 'cfg_attr' | grep -c '#\[cfg('   -> 5
    grep -rn 'not(target_os = "linux")' src-tauri/src --include=*.rs | grep -v 'cfg_attr' | grep -vc '#\[cfg('  -> 1

21 − 15 − 5 = **1**. That residual is the line, and it is the whole of it.

**The subtraction is 1 + 1, not 3 + 2.** The retracted sentence reaches 14 from 15 and 4 from 5, so
it subtracts 1 on each side; "3 + 2" sums to 5, and no subtraction in the sentence equals 5. What
is actually dropped is the three comment lines `window_state.rs` carries — but they are not all
attribute lines, and only the ones that are can be subtracted from a form count:

    grep -rn 'not(target_os = "linux")' src-tauri/src --include=*.rs | grep -E ':[0-9]+:[[:space:]]*(//|///|\*)' | wc -l   -> 3

Of those **3** comment lines, exactly **1** carries `#[cfg_attr(` and exactly **1** carries
`#[cfg(`; the third carries the command and is the residual above.

    grep -rn 'not(target_os = "linux")' src-tauri/src --include=*.rs | grep 'cfg_attr' \
      | grep -cE ':[0-9]+:[[:space:]]*(//|///|\*)'                                                                  -> 1
    grep -rn 'not(target_os = "linux")' src-tauri/src --include=*.rs | grep -v 'cfg_attr' | grep '#\[cfg(' \
      | grep -cE ':[0-9]+:[[:space:]]*(//|///|\*)'                                                                  -> 1
    grep -rn 'not(target_os = "linux")' src-tauri/src --include=*.rs | grep -v 'cfg_attr' | grep -v '#\[cfg(' \
      | grep -cE ':[0-9]+:[[:space:]]*(//|///|\*)'                                                                  -> 1

1 + 1 + 1 = **3**, which closes.

**Corrected**, and stamped with the commit as well as the date. At `abd6dc59` the
`not(target_os = "linux")` family is **21 lines raw = 15 `#[cfg_attr(…, allow(dead_code))]` + 5
`#[cfg(…)]` + 1 line carrying the command itself (neither form)** — 15 + 5 + 1 = 21, closing. The
filtered figure is **18** — `grep -rn 'not(target_os = "linux")' src-tauri/src --include=*.rs |
grep -vE ':[0-9]+:[[:space:]]*(//|///|\*)' | wc -l` prints **18** — reached by dropping this
file's **3** comment lines, of which **1 + 1 = 2** are attribute lines and the third carries the
command; so **14** attributes and **4** sites, 14 + 4 = **18**, closing. Per file, comment lines
excluded, `attention/sound.rs` **10**, `commands/update.rs` **4**, `commands/key_focus.rs` **2**,
`commands/tray.rs` **1**, `commands/settings.rs` **1** — 10 + 4 + 2 + 1 + 1 = 18, closing — by:

    grep -rn 'not(target_os = "linux")' src-tauri/src --include=*.rs \
      | grep -vE ':[0-9]+:[[:space:]]*(//|///|\*)' | cut -d: -f1 | sort | uniq -c

**The filtered figures were never wrong.** 18, 14, 4, 10, 4, 2, 1, 1 all hold; the per-file
enumeration closes; §4 of the round-2 amendment's 18 and its 14 + 4 = 18 split were right, and
round 3's retraction of that split — calling it one of the parts that "did not hold" — was itself
mistaken and is retracted here. The error is confined to the raw split and to the subtraction
narrated beside it.

The rule violation is separable from the arithmetic error and is the more interesting half: **the
retracted section gave no command for 15, 5, 3 + 2, 14 or 4 at all.** It gave two commands, both
producing raw-21 and filtered-18, and then wrote five further figures with nothing beside them.
That is §4's rule of the round-2 amendment breached three paragraphs after §4 of the round-3
amendment adopted it, in the same amendment that quotes the rule approvingly. §4's rule says the
figure is whatever the command prints; a figure with no command beside it has no such constraint on
it, which is exactly how 3 + 2 got written next to a split that summed to 20. Both faults have the
same root: the split was checked at the level of whether the sentences *meant* 14 and 4, rather
than at the level of whether the numbers added.

### 2. `scripts/check-lib-size.sh` called its `wc -l` stamp "a fixed point of the process"

The header's size paragraph — quoted verbatim, unmodified, from `abd6dc59` — ended:

> This one is set to the
> count AFTER the stamp — a fixed point of the process, not a snapshot of it.

The paragraph's own preceding sentence had already proved the claim false:

> the act of stamping is itself an edit, so a figure true of the file
> before the stamp is false of the file the stamp lands in.

Both sentences cannot hold. If stamping is an edit, and a figure true before the stamp is false of
the file the stamp lands in, then there is no count that is a fixed point *of the process* — every
further edit falsifies it. "A fixed point of the process" is a fixed point of *this one edit*: the
edit that chose 478 was byte-neutral, so it left the file at 478.

The measurement, at `abd6dc59`:

    grep -vcE '^[[:space:]]*(#|$)' scripts/check-lib-size.sh   -> 175   (non-blank, non-comment: the load-bearing figure)
    wc -l scripts/check-lib-size.sh                            -> 478   (comment-inclusive, the stamp)

Adding one comment line moves the second and not the first:

    printf '# probe line\n' >> scripts/check-lib-size.sh
    wc -l scripts/check-lib-size.sh                            -> 479   (moved)
    grep -vcE '^[[:space:]]*(#|$)' scripts/check-lib-size.sh   -> 175   (held)

`wc -l` counts comment lines, so every edit to a comment in this file moves it. There is no terminal
state for a comment-inclusive self-reference: the process has no fixed point.

**What is true, and what the paragraph now says.** The stamp is kept rather than deleted — a
figure known-false is worse than a true one, and the load-bearing figure is genuinely stable, so
naming that instability as a defect of the stamp would throw away the one sound figure it carries.
The claim is corrected instead: **a self-referential figure can never be commit-addressable,
because the commit that records the figure changes the file it measures.** That paradox is exactly
why the comment-exclusive figure is the only sound one to stamp — a comment edit cannot move it, so
`175` is exact at `abd6dc59` and stayed exact under every comment-only edit made while writing this
amendment — and why the comment-inclusive one is sound only as a *dated observation*, true of the
file as it stood at `abd6dc59` and nothing more. The paragraph also names the commit the figure was
read AT, which §1 of the round-3 amendment above argues a stamp must do and which the script's own
stamp did not do.

The stamp paragraph in `scripts/check-lib-size.sh` is rewritten accordingly. **Comments only** —
`grep -vcE '^[[:space:]]*(#|$)'` on it printed 175 before the rewrite and 175 after, and stripping
comments and blanks from both trees gives a byte-identical body, so no executable line changes and
the guard's behaviour is untouched.

### 3. What this round did not touch

`src-tauri/src/lib.rs` is not edited, and `window_state.rs` is not edited. `lib.rs` measured
**795** code lines at `abd6dc59` and **795** after, by
`grep -vcE '^[[:space:]]*(//|\*|/\*|$)' src-tauri/src/lib.rs`, and needs no edit: neither finding
touches it.

Two disagreements with the review, recorded rather than smoothed over.

**The first is that the retracted stamp was not false on arrival.** The review reports that the
comment-exclusive figure "holds at 175" against a stamp of 478, implying the comment-inclusive
figure was already wrong. It was not. **478 was a true fixed point at `abd6dc59`** — the round-3
edit that re-stamped it was line-neutral, so the count it stamped is the count it left — and
re-running `wc -l` on the committed tree prints exactly 478. The paradox is not that the stamp
arrives false; it is that nothing can keep it true. 479 appears on the first comment edit after the
stamp, which is what the experiment above shows. The retraction stands, but on the ground the
review's own quoted sentence gives: a fixed point of *this one edit*, mislabelled a fixed point of
*the process*.

**The second is about the corrected `wc -l` figure itself.** Rewriting that paragraph is a comment
edit, so it moved the very figure it stamps: the stamp read **478**, the rewrite took the file to
**487**, and re-stamping to 487 in turn took it to **488**. The stamp in the file is therefore
**488**, re-stamped last by a line-neutral substitution so that the figure and the file agree, and
the file's `wc -l` prints 488 against a stamp of 488. Nothing about that sequence is a mistake to
be apologised for — it is the paradox doing exactly what §2 above says it does, and it is the third
time on this card that a figure moved because the edit correcting it was itself an edit. The
comment-exclusive figure is the one that never moved, which is the whole argument for stamping it.

## Amendment (2026-12-12) — the tray asset was regenerated; the glyph figures above describe the old one

`fc5a4e34` replaced `src-tauri/icons/tray-icon.png`. Every figure in §*The tray asset*, §*The
deviations* item 2 and §*Verification* describes the asset that commit deleted. This file is
append-only, so nothing above is edited; the stale text is quoted **verbatim, before** each
correction, so the claim survives even if the object moves.

The stale command, quoted exactly as §*The tray asset* carries it:

```text
magick src-tauri/icons/icon.png -colorspace Gray -threshold 50% \
       -bordercolor none -border 6 -resize 36x36 \
       -channel RGB -fill white -colorize 100 PNG32:src-tauri/icons/tray-icon.png
```

And the stale figures, quoted exactly as §*Verification* carries them:

```text
  `colors=143`, `alpha_mean=0.119284`, `corner=srgba(0,0,0,0)`, `centre=srgba(255,255,255,1)`;
  `magick src-tauri/icons/tray-icon.png -alpha extract -threshold 0 -format '%[fx:mean]' info:` →
  `0.220679` (the any-alpha fraction, `0.2207`), and the first fully-opaque pixel at `x=17`.
```

**What ships now**, and what `src-tauri/src/commands/tray.rs`'s doc comment on `TRAY_ICON_PNG`
records. The two commands below were both run at this HEAD, and each reproduces a real file exactly:
`magick compare -metric AE <repro> src-tauri/icons/tray-icon.png null:` prints `0`, so the recorded
command *is* the shipped asset rather than a command that resembles it.

```text
magick src-tauri/icons/icon.png -colorspace Gray -threshold 50% \
       -crop 357x268+79+124 +repage -resize 30x \
       -background none -gravity center -extent 36x36 \
       -channel RGB -fill white -colorize 100 PNG32:src-tauri/icons/tray-icon.png
```

### 1. The figures, each with the command that produces it

Per the rule §4 of the round-2 amendment above adopted, no figure is written down without the exact
command beside it. Every figure below was run at this HEAD against the two instruments —
`src-tauri/icons/tray-icon.png` and `src-tauri/src/commands/tray.rs` — and the old asset's figures
were re-measured the same way from `git show fc5a4e34^:src-tauri/icons/tray-icon.png`, not read off
any handoff.

    magick identify -format '%wx%h colors=%k alpha_mean=%[fx:mean.a] corner=%[pixel:p{0,0}] centre=%[pixel:p{18,18}]\n' src-tauri/icons/tray-icon.png
      -> 36x36 colors=142 alpha_mean=0.183654 corner=srgba(0,0,0,0) centre=srgba(255,255,255,1)

    magick src-tauri/icons/tray-icon.png -alpha extract -threshold 0 -format '%[fx:mean]' info:
      -> 0.283951

    magick src-tauri/icons/tray-icon.png -alpha extract -format '%@' info:
      -> 30x23+3+6

    magick src-tauri/icons/tray-icon.png -alpha extract -fx 'u==1?1:0' -format '%@' info:
      -> 27x23+4+6        (the fully-OPAQUE box; its +6 is the topmost opaque row)

    magick src-tauri/icons/tray-icon.png -alpha extract -crop 36x1+0+6 +repage -fx 'u==1?1:0' -format '%@' info:
      -> 3x2+11+0         (that row's opaque pixels start at x=11)

    magick src-tauri/icons/tray-icon.png -alpha extract -format '%[fx:round(255*u.p{17,12})]' info:
      -> 134

| Figure | The old asset | The shipped asset |
| --- | --- | --- |
| `colors` | 143 | **142** |
| `alpha_mean` | 0.119284 | **0.183654** |
| any-alpha fraction | 0.220679 (`0.2207`) | **0.283951** (`0.2840`) |
| inked bounding box | 26x20+5+8 | **30x23+3+6** |
| glyph height / canvas | 0.556 | **0.639** |
| first fully-opaque pixel's `x` (`stroke % 36`) | 17 | **11** |
| alpha at (17, 12) | 172 | **134** |
| fully-transparent / fully-opaque pixels | 1010 / 44 | **928 / 81** |
| corner, centre | `srgba(0,0,0,0)`, `srgba(255,255,255,1)` | **unchanged** |

The two ratios are arithmetic on the bounding box, not separate measurements: `23/36 = 0.639` where
the old asset's `20/36 = 0.556`, and `30/36 = 0.833` against `26/36 = 0.722`. The old asset's
`26x20+5+8`, `0.119284`, `0.220679` and `x=17` all re-measure exactly from
`git show fc5a4e34^:src-tauri/icons/tray-icon.png`, so this table is not a substitution of one
unverified figure for another.

### 2. The root cause, which is not the numbers

**The mark is WIDE, so fitting the badge bound on its width.** Measured from the 512×512 master
`src-tauri/icons/icon.png`:

    magick src-tauri/icons/icon.png -colorspace Gray -threshold 50% -alpha extract -format '%@' info:
      -> 357x268+79+124          (aspect 357/268 = 1.332)

The old command scaled the whole 512 canvas to 36 wide. A wide mark inside a square canvas binds on
**width**, so the mark's height fell out of the aspect ratio: 20 of 36 rows, 0.556. Height is the
figure that matters, because macOS forces the square mask to 18 px (`tray-icon-0.25.1/src/platform_impl/macos/mod.rs`,
`icon_height: f64 = 18.0`, re-read at this HEAD) — 0.556 × 18 is about 10 px of glyph in an 18 px
mask. The new command crops to the mark's own box first, so `-resize` binds on the mark and the
height fraction rises to 0.639, about 11.5 px at 18.

**`-border 6` was measured INERT, and that is the finding a reader is most likely to get wrong.**
The old comment credited the border for the clear margin, which invites the next person to fix the
border. It does nothing. Sweeping the border on the old command:

    for B in 0 2 6 20; do
      magick src-tauri/icons/icon.png -colorspace Gray -threshold 50% \
             -bordercolor none -border $B -resize 36x36 \
             -channel RGB -fill white -colorize 100 PNG32:/tmp/b$B.png
      magick /tmp/b$B.png -alpha extract -format "border $B -> %@\n" info:
    done
      -> border 0 -> 26x20+5+8
         border 2 -> 26x20+5+8
         border 6 -> 26x20+5+8
         border 20 -> 24x19+6+9

The inked box is **identical at 0, 2 and 6**, because `-resize 36x36` normalises the padding away:
the canvas is always 36×36 whatever the border, so the border only re-scales the same content. What
the border *does* move is `alpha_mean` — 0.125067 at border 0, 0.123085 at border 2, 0.119284 at
border 6, by `magick /tmp/b$B.png -format '%[fx:mean.a]' info:` on each output above — and border 6's
figure is **exactly the old asset's `alpha_mean`**, which is the same sweep closing the loop on the
shipped file. That is why the old figure looked like it was tracking the padding when it was not: the
border moves the *density* figure by re-sampling the edge, and never the *extent* figure at all. Only
at border 20 does the box finally move, and it moves **smaller**, because the mark is now the smaller
of the two things being fitted. A border is a divisor here, never a margin.

**So the fix was the CROP, not the border.** Isolating it — crop, scale the mark to 30, no border at
all — reproduces the new bounding box exactly:

    magick src-tauri/icons/icon.png -colorspace Gray -threshold 50% \
           -crop 357x268+79+124 +repage -resize 30x \
           -channel RGB -fill white -colorize 100 PNG32:/tmp/crop.png
    magick /tmp/crop.png -alpha extract -format '%@' info:
      -> 30x23+0+0               (a 30x23 canvas: the mark IS the image once cropped)

The `-gravity center -extent 36x36` that follows re-centres that 30×23 mark on a 36×36 transparent
canvas, and **that** — not `-border 6` — is what produces the 3/3/6/7-pixel clear margin the pin
asserts. The `-border 6` in the old command was doing no part of that work.

**Why 30, and not wider** — the reason the pin's ranges barely move. Growing the mark past 30 pushes
the any-alpha fraction out of the range the pin already asserts:

    for W in 30 32 34; do
      magick src-tauri/icons/icon.png -colorspace Gray -threshold 50% \
             -crop 357x268+79+124 +repage -resize ${W}x \
             -background none -gravity center -extent 36x36 \
             -channel RGB -fill white -colorize 100 PNG32:/tmp/w$W.png
      magick /tmp/w$W.png -alpha extract -threshold 0 -format "W=$W -> %[fx:mean]\n" info:
    done
      -> W=30 -> 0.283951     inside (0.15..0.30)
         W=32 -> 0.323302     OUTSIDE
         W=34 -> 0.344907     OUTSIDE

30 is the widest mark that leaves `inked_frac`'s existing `0.15..0.30` untouched. That is deliberate:
a wider mark would grow the glyph further and redden nothing, but it would move **both** asserted
ranges at once.

### 3. The master's alpha is full-bleed; `-threshold 50%` is what creates the transparency

`fc5a4e34` also corrected a claim in `src-tauri/src/commands/tray.rs`'s doc comment, and it is worth
recording here because the corrected sentence is load-bearing for anyone who regenerates the asset.
That comment described the master as "a WHITE-ON-DARK badge — transparent margin, opaque white mark",
and attributed the trick to the margin. **There is no margin.** The master's alpha is full-bleed:

    magick identify -format '%wx%h colors=%k alpha_mean=%[fx:mean.a]\n' src-tauri/icons/icon.png
      -> 512x512 colors=332 alpha_mean=0.785392

    magick src-tauri/icons/icon.png -format '%wx%h%O' info:
      -> 512x512+0+0            (nothing to trim: ink reaches all four edges)

Mean alpha 0.785 over a 512×512 canvas is a nearly opaque image. What makes the glyph is
`-threshold 50%`, which turns the white mark opaque and the dark background clear — measured on that
intermediate, alpha mean 0.785392 → 0.124660, bounding box `357x268+79+124`:

    magick src-tauri/icons/icon.png -colorspace Gray -threshold 50% -format '%[fx:mean.a]' info:
      -> 0.124660

The transparency is **created** by the threshold. It is not a property of the master that the command
happens to preserve, and a later badge edit that changes the master's background will move the glyph
whether or not anyone intended it to.

⚠ **A correction to the correction, since this ADR's own prose is the thing being checked.** The
"transparent margin" sentence never appeared in **this file** before this amendment: on the pre-task
bytes — `git show HEAD:<this file> | grep -ci 'transparent margin'`, and on the working copy before
this section was written — the count is **0**. It lived only in `tray.rs`'s doc comment (lines **114**
and **2130** at `fc5a4e34^`, both re-read here), where `fc5a4e34` removed the first and reworded the
second. This ADR says only that the master "is a white-on-dark badge" (§*The tray asset*), which is
true and needs no retraction. The count is **3** in the working copy now — `grep -ci 'transparent
margin'` on this file — and all three are inside this amendment, which is the quoting this section
exists to do. Recording the claim here anyway is deliberate rather than pedantic: the stale figure and
the stale *explanation* sat in different files, so a reader who found this ADR corrected would have had
no way to learn that the explanation was wrong too, and the explanation is the half that would send
someone looking for a margin that does not exist.

### 4. What did NOT change, and is still pinned

`the_tray_asset_decodes_to_a_36_by_36_rgba_glyph_on_transparency` keeps its **name** — the test is
the same test, and a rename would break every cross-reference to it above. Still asserted, still
passing on the new asset:

- **36×36**, and `rgba.len() == 36 * 36 * 4`.
- **The transparent corner**, `alpha_at(0, 0) == 0` — the assertion that catches a blank square.
- **The clear-edge assertions**: rows 0 and 35 and columns 0 and 35 are all clear. Measured directly,
  all four hold on the new asset.
- **`inked_frac`'s range `(0.15..0.30)`, deliberately untouched** — §2 above is the reason. The new
  asset's 0.2840 lands inside the range the old asset's 0.2207 already sat in, so growing the glyph
  costs this pin nothing.
- **The corner and centre pixel values**, `srgba(0,0,0,0)` and `srgba(255,255,255,1)`, unchanged.

Two figures in the pin DID move, and both had to: the stroke column's `stroke % 36` from **17 to 11**
(the first fully-opaque pixel is now at index 227, row 6), and the mean-alpha band from `0.10..0.14`
to `0.16..0.21` around the measured 0.183654. Two sentences describing that band were wrong when
written, and §6 corrects both. The band's floor sits **above** the old asset's 0.119284 — the band was
raised to clear it, so a regression to the un-cropped badge falls out of the floor rather than passing
as "a bit lighter" — and it is the any-alpha range, not the band's ceiling, that rejects a wider mark.

### 5. What this amendment is NOT evidence about

**This is not evidence about macOS behaviour.** Nothing above observes a rendered menu bar. No tray
daemon and no macOS host exist in this repository's checks, and the macOS app **has never been
confirmed to launch** (card #99, §*Known gaps*) — type-checking is not launching. The claim this
amendment makes is about **the asset's pixels**, measured by `magick` and by the decode pin, and it
is the user's screenshot that motivated the change rather than any measurement of a menu bar. The
arithmetic from a 0.639 height fraction to "about 11.5 px at 18" is an **inference** from
`icon_height: f64 = 18.0` read out of the vendored source, in the same class as the macOS and
Windows click chains §*Verification* already labels as read rather than driven. Whether the menu bar
actually looks better is unverified, and the only evidence for it is one screenshot.

Two further notes on instruments, because both nearly produced a wrong figure here.

**`-alpha extract` rescales alpha into the grey channel, and `-threshold 0` after it is NOT a no-op
on the count.** `magick <asset> -alpha extract -format '%[fx:mean]' info:` prints **0.183654**, while
the same image with `-threshold 0` prints **0.283951** — the threshold binarises, so it counts every
non-zero alpha pixel as 1 and the mean becomes the any-alpha *fraction*. Both figures are correct and
they answer different questions, exactly the distinction §*The tray asset* draws. The ADR's recorded
command is the `-threshold 0` form, and it yields **0.283951**, so the any-alpha fraction quoted above
is the one that command produces. Do not read `%[fx:mean.a]` off an `-alpha extract` output at all:
that image has no alpha channel, and `mean.a` prints **0**.

**`grep -vcE '^[[:space:]]*(//|\*|/\*|$)' src-tauri/src/commands/tray.rs` prints 905**, unchanged by
`fc5a4e34`, because every line that commit added to `tray.rs` is a `//` or `///` comment. Contra the
brief this amendment was written from, `commands/tray.rs` **is** on the size ledger —
`scripts/file-size-baseline.txt` row **15** reads `909	src-tauri/src/commands/tray.rs` — so the
ratchet covers the file; it is the measured code-line count that is 905 and that did not move.

## Amendment (2026-12-12, review round 6) — two sentences in §4 named the wrong instrument, and one of them named it backwards

Both findings are documentation defects in §4 of the tray-asset amendment above, reported by the
`greptile-apps` review on PR #278. Neither changes a pixel, a range, or a conclusion; both change
which assertion a future maintainer would go and edit. They are recorded here rather than patched
silently because `docs/decisions/` is the citation target and §4's prose is quoted from.

### 1. "`0.16` sits below the old asset's `0.119284`" is backwards

§4 read:

> The band's floor sits below the old asset's 0.119284 so a regression to the un-cropped badge fails
> there rather than passing as "a bit lighter", and its ceiling is the `-resize 32x` variant's
> 0.203798, so a wider mark still reddens.

The first clause has the comparison reversed. **`0.16` is ABOVE `0.119284`** — by 0.0407, a factor of
1.34. That is the whole point of moving the floor: the old asset's figure is now *below* the band, so
a regression to the un-cropped badge reddens the floor assertion. The sentence as written describes a
floor that admits the old asset, which is the opposite of what the band does and would have licensed
exactly the regression it claims to block. `src-tauri/src/commands/tray.rs`'s comment on the same band
carried the same inversion ("The floor is the old asset's 0.119284 with room"), which reads as though
0.119284 were headroom *under* the floor rather than the figure the floor was raised above. Both are
corrected.

### 2. The mean-alpha band is not what rejects a wider mark

The second clause attributes width enforcement to the `(0.16..0.21)` band. It does not have it.
`0.203798` — the `-resize 32x` variant's mean alpha, quoted correctly — is **inside** `0.16..0.21`,
with 0.0062 to spare, so that variant **passes** the mean-alpha assertion. What reddens it is the
separate `(0.15..0.30)` assertion on the any-alpha `fraction`, where 32x measures **0.323302**.

**MEASURED at this tree, ImageMagick 7.1.2-36 Q16-HDRI**, regenerating from `src-tauri/icons/icon.png`
with the amendment's own command at each width and then applying the two formulas the pin test uses
(sum of alpha ÷ `36*36*255`, and count of `alpha > 0` ÷ `36*36`):

| `-resize` | mean alpha | in `0.16..0.21`? | any-alpha fraction | in `0.15..0.30`? |
|---|---|---|---|---|
| **30x** (shipped) | 0.183654 | yes | 0.283951 | yes |
| **32x** | 0.203798 | **yes — passes** | 0.323302 | **no — reddens here** |
| **34x** | 0.234683 | no — reddens | 0.344907 | no |

So the division of labour is: the fraction range is the width guard, and the mean-alpha band's job is
to stop the coverage figure drifting upward. 34x is caught by both; 32x by the fraction alone. §4's
other claim survives this measurement untouched — §2's "WHY 30 AND NOT LARGER" already said the
fraction is what pushes 32x and 34x outside `0.15..0.30`, and the figures it quotes (0.323, 0.345)
re-measure exactly. The defect was §4 attributing the rejection to the band while §2 of the same
amendment had it right, and `tray.rs`'s comment repeating §4's version.

**No range moved, no asset changed, and the wider image still fails the test** — which is why this is
a correction of the explanation rather than of the guard. Both source comments and §4 now name the
`(0.15..0.30)` fraction assertion as the one that reddens a wider mark.

### 3. What this round also corrected, in the same review

The same review raised a second documentation defect on the `ReopenAction` seam, and it is recorded
here because §3 of the review-round-2 amendment is one of the four places it touches: that amendment
wrote that on macOS "the reddened site is the *test's* match, not the arm's". **On macOS the arm's own
`match` reddens too.** It covers the same two variants with no `_` arm, exactly like the test's, so a
third variant gives E0004 at both sites.

**MEASURED, `rustc` 1.99.0 with this repo's `rust-toolchain.toml` copied beside each probe, branching
on exit codes and not on a grep of the output** — the §4 probe table of the review-round-1 amendment,
re-run at this tree, reproduces exactly:

| Probe | Shape | exit | E0004 |
|---|---|---|---|
| A | two variants, exhaustive `match`, no `_` arm, **ungated** | **0** | none |
| A2 | A plus a **third** variant | **1** | `non-exhaustive patterns: \`A::Minimize\` not covered` |
| B | enum and `match` both inside a false `#[cfg(target_os = "macos")]` | **0** | none |
| B2 | B plus a **third** variant | **0** | none — the strip, not a lax compiler |
| control | B2 with `--cfg 'target_os="macos"'` | **1** | `non-exhaustive patterns: \`&A::Minimize\` not covered` |

The control row is also the shape difference worth recording: the arm's pattern sits behind a `&`
(`= &event`, which ADR 0056/0057's E0382 lesson requires), so its error names `&ReopenAction::New`
where the ungated test match's names `ReopenAction::New`. A reader chasing a third variant on macOS
therefore sees two errors, one of them prefixed.

What does **not** change: the arm contributes no *cross-platform* coverage, because off macOS it is
still stripped along with the `if let` that names the variant. The cross-platform instrument remains
`the_reopen_decision_has_no_third_state`'s exhaustive match. The correction is narrower than the
sentence it fixes — "not the arm" was false on the one platform where the arm compiles.

Corrected in four places, all comment-only: §4 and §3 above, `docs/features/macos-cfg-known-gaps.md`
§5's re-attribution bullet, the banner on `lib.rs`'s `run_event_callback` pin test, and the comment
inside `the_reopen_decision_has_no_third_state`'s `match`.

### 4. The `assert_ne!` doc, and why the reviewer's framing needed one more clause

The review also noted that `the_reopen_decision_maps_the_two_answers_to_different_arms`'s doc implied
`assert_ne!` was what catches a swapped pair of return values. It is not, on its own: swapped values
remain different from each other, so `ne` between them passes whatever the mapping is. The assertion
reddens a swap for a different reason — both calls then yield the *same* variant — and the two
`assert_eq!` tests are what pin the mapping, though they are blind to a swap taken together because
each still reads as written under a swapped pair of names. The doc now says all three of those, since
"the inverted-boolean catcher" on its own invites the next reader to believe a `ne` inspects a mapping.

All findings in this amendment are comment- and prose-only. No Rust code line changed, so `lib.rs`
stays at its 795-of-795 baseline and `commands/tray.rs` stays at the 905 code lines §*Instruments*
above recorded.

## Amendment (2026-12-13) — the `concurrency:` bullet in the required-check amendment is still true as history, but the defect it records is closed, and a reader must not carry it forward as live

One bullet in the amendment above — the one recording that `Lint, test, and build (macos-latest)` is a
required status check — closes with a paragraph beginning *"One thing the plan claimed and measurement
refuted, recorded here rather than repeated."* It says that card (#112) added a `concurrency:` block
to `ci.yml` expecting it to collapse the duplicate `push` + `pull_request` runs, that it did **not**,
and why: `github.ref` differs per event, so both halves of the group key differ and both runs still
happen. It points at `docs/features/macos-cfg-known-gaps.md` §*7.2* for the measurement.

**Every clause of that bullet is still true, and none of it is edited here.** `docs/decisions/` is
append-only under **ADR 0093**'s Consequences clause — *"`docs/decisions/` is **append-only — never
edit a merged decision's body**"* — and ADR 0140's counter-pressure (the archive is condensed in
place, slug-preserved) overrides that only for files the fold actually touches; the fold is settled
and under way (AGENTS.md's `## ADR archive` section), but 0141 has not been folded, so the append-only
convention governs this file and this is an amendment, not a correction. The bullet is left
byte-for-byte as written, and the amendment below it says what has since happened.

**What has changed is the second half of the sentence, not the first.** The duplicate is now closed,
by the trigger filter rather than by the concurrency key: card (#113) narrowed `on.push.branches` from
`[main, feature/*]` to **`[main]`**, so a push to a `feature/*` branch no longer matches `on.push` at
all and `pull_request` is the only trigger left that can fire for it. The `main` half is kept — it is
the post-merge net on the branch this amendment's own required check protects, and a squash-merge
creates a commit on `main` that no `pull_request` event ever reports on. The `concurrency:` block is
kept too, keys and all, for its `cancel-in-progress: ${{ github.event_name == 'pull_request' }}` arm:
cancelling a superseded commit's PR run is a real win and has nothing to do with the duplicate.

**Three corrections a reader of the bullet above should carry with it**, because each one is a way the
old paragraph can be misread as a live defect or as a stronger claim than it makes:

1. **The duplicate is gone, so the bullet must not be read as "two runs still happen."** It records
   what card (#112) shipped and what that shipment did not achieve. As of 2026-12-13 there is no
   second run to have.
2. **The cost the bullet's neighbours assumed was never real.** Card (#112)'s framing was that "the
   merge waits on both" runs. Measured: **0 of 25** duplicated merged PRs merged while the later leg
   was still in flight. The reason is the load-bearing finding of the follow-up research — both legs
   report on the **same** commit (the PR head SHA) under the **same** check-run name, eight
   identically named check runs on `4f4733a1`, so GitHub evaluates **one** required context. The
   required check this amendment records was never at risk from the duplicate, which is why the
   narrowing could be made without touching it. The real cost was 413 runner-min/day of occupancy and
   22.9 % of duplicate pairs emitting contradictory verdicts on the one context named above.
3. **The `concurrency:` mechanism the bullet describes is why no key could have worked, and that part
   is worth keeping.** A concurrency group can only cancel or queue runs *inside itself*; nothing in
   GitHub Actions suppresses a run. A key that *does* unify the two legs
   (`ci-${{ github.head_ref || github.ref_name }}`) is therefore strictly worse: it cancels one leg
   nondeterministically, and `cancelled` sits outside the success set, so it blocks the merge.

**Not measured, and named as such rather than closed:** what GitHub does when two same-named check
runs on one commit disagree — the tie-break is undocumented, and this repo never exercised it while
the ruleset was live (0 of 13 post-ruleset pairs disagreed, all 22 disagreements predating it). No
design here depends on which leg wins, and a future reintroduction of a second trigger must run the
probe first. The observed run ids that would close the acceptance criterion are **not recorded yet**:
the post-merge `main` observation needs a human with merge rights on ruleset `23875921`, and nothing
authorises an agent to merge.

The durable record — the decision, its date and its one-line reason, the four shapes that do not work
(job-level `if:`, unified concurrency key, `paths:` filter, `merge_group:`/merge queue), the
cache-writer argument, and the placeholder for the observation — is
`docs/agents/ci-trigger-deduplication.md`. The full measurement is
`docs/research/ci-duplicate-runs-the-merge-gate-hazard-is-untested-not-present.md`, on branch
`feature/ci-duplicate-runs-research`, unmerged at the time of writing.

This amendment is append-only and changes no line above it: `git diff --numstat` on this file shows
**0 deletions**. It is not renumbered and the file is not renamed, so every `:LINE` anchor and every
`ADR 0141` citation into it still resolves.
