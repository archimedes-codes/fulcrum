---
status: current
last-verified: 2026-12-11
verified-by: six dispatched researcher angles (source-read + web), 2026-12-11, at fc160cf9; Linux click claim CORRECTED same day from an owner counterexample
task: tsk_90a02ebb-8792-42e6-97ae-ff8c8da5a1f5
---

# Tray presence: feasibility, and the three findings that shape the card

**The settled question.** Can this app ship a tray icon, close-to-tray, and start-at-login-into-tray
on the six targets it bundles (`nsis, app, dmg, appimage, deb, rpm` — `src-tauri/tauri.conf.json:30`),
and what must be true for each to be safe?

**The user's decisions, taken 2026-12-11 and treated as settled throughout:**

1. Autostart means **launch at login, window hidden, tray icon present** — not a normal launch that
   later hides.
2. Close-to-tray is a **setting in the Settings → General section** ("close to tray"), remembering the
   user's choice. Not a hard default.
3. The tray's interaction model is **open** — this report is meant to inform it.

Everything below is measured at `fc160cf9` in the `feature/tray-presence` worktree
(`/home/daniel/Coding/Fulcrum/archimedes-tray-presence`), against the pinned engine
`tauri 2.12.2` / `tray-icon 0.25.1` / `muda 0.20.0` / `tauri-plugin-window-state 2.4.0`
(`Cargo.lock`). Nothing was built, run, or committed; **no macOS or Windows host exists here**, so
every macOS/Windows claim is source-read, not runtime-observed — the same caveat this repo already
writes for its own raise sequence (`src-tauri/src/commands/window_state.rs:176-180`).

---

## Executive summary

**Yes, all three parts are shippable — but they are not one feature, and two of the three carry a
finding that should change the card's plan.**

1. **The build is free; the runtime is not.** `Cargo.lock` *already* resolves `tray-icon 0.25.1`,
   `libappindicator 0.9.0`, `libappindicator-sys 0.9.0` and `libloading` — and `libappindicator-sys`
   ships **no `build.rs`**, resolving the `.so` through `libloading` at *runtime*
   (`libappindicator-sys-0.9.0/src/lib.rs:13-55`). Enabling the feature compiles nothing new. But a
   missing `libappindicator3.so.1` on the user's machine is a **hard `panic!` inside a `Lazy`
   initialiser**, exit 101, not a graceful degradation. Tray creation must be wrapped and must never
   be fatal.

2. **On Linux at this pin, `TrayIcon` gives the app no click event and no tooltip — but that is a
   limit of *this library stack*, not of Linux trays.** `TrayIconEvent` is documented "Unsupported"
   on Linux (`tauri-2.12.2/src/tray/mod.rs:63-67`), `show_menu_on_left_click` is unsupported, and
   the GTK backend's `set_tooltip` discards its argument
   (`tray-icon-0.25.1/src/platform_impl/gtk/mod.rs:82-84`). The cause is three layers down and it is
   **not** a protocol gap: the SNI spec has had `Activate` since forever
   ([spec](https://specifications.freedesktop.org/status-notifier-item/latest-single) §3.2.2 —
   "typically a consequence of user input, such as mouse left click"), KDE Plasma and Waybar send it,
   and **Electron apps implement StatusNotifierItem themselves and get click-to-restore** — which is
   exactly what the user observes in Discord and Karere (see the correction below). The gap is that
   `tray-icon`'s GTK backend goes through **libappindicator-rs**, whose FFI table loads only
   `…secondary_activate_target` symbols (`libappindicator-sys-0.9.0/src/lib.rs:1049`, `:1205`) and
   has **no `activate` symbol at all** (`grep -c activate` over the safe crate: 0) — so there is
   nothing for a left-click to land on, and `tray-icon`'s GTK backend connects **zero signals**
   (`platform_impl/gtk/mod.rs` is 159 lines with no `connect`). Click-to-toggle therefore needs
   tauri 2.13's `linux-ksni` (which drags `gtk` 0.18→0.19 and `tray-icon` 0.25→0.27) or a direct
   `tray-icon = { features = ["ksni"] }` edge that turns every predefined menu item into a
   permanently-disabled row. **A right-click menu is the only way back *for this stack* — say it
   that way, never as "Linux can't do it".**

3. **`IsStatusNotifierHostRegistered` is a lie, and three shipped apps found out.** KDE Plasma and
   GNOME's AppIndicator extension both hardcode it to `true`. The correct probe is
   `name_has_owner("org.kde.StatusNotifierWatcher")` — which is what cinny-desktop actually does.
   And **the answer must be re-read at close time, never cached at boot**: a watcher can appear
   later (Chromium #580998950, "apps started at login have no tray icon"; tray-icon #372 fixed
   exactly this for KSNI).

4. **Close-to-tray breaks ADR 0021's guarantee in a way the ADR does not mention.** Geometry
   survives a hide→quit→relaunch cycle (verified: a hidden window reports its real geometry on all
   three platforms), but `StateFlags::all()` includes `VISIBLE`, so the saved `visible: false` makes
   the app **come back hidden**. ADR 0021's "reliably shown on first run" guarantee is
   **first-run-only** from that point on. This is the card's biggest interaction with existing
   decisions and it needs stating, not assuming.

5. **A tray invalidates a documented safety argument in ADR 0056.** `docs/decisions/0056-…md:27`
   states the key-focus arm is safe *because* "this app has exactly one [focusable widget]
   (`decorations: false`, no native menu bar, **no tray**)". Adding a tray menu is precisely the
   change that sentence says would break the arm. Needs an amendment.

**The one-sentence answer:** ship the tray as a **menu-bearing status item gated on a live
StatusNotifierWatcher probe**, make close-to-tray a **default-OFF General-section setting that
degrades to a normal quit when no tray is provably there**, and treat autostart-into-tray as a
**separate, later change** — it is the only part with an irreversible OS side effect *and* it is the
part whose "hidden at launch" mechanism has no first-party support at tauri 2.12.2.

---

## Findings

### Q7 (Linux) — the angle that can change the deliverable

**The dependency graph is already resolved. The build is a non-event.**

| Fact | Source |
|---|---|
| `tauri = { version = "2", features = [] }` | `src-tauri/Cargo.toml:216` |
| `tray-icon 0.25.1` already in the lock | `Cargo.lock:6267` |
| `libappindicator 0.9.0` → `libappindicator-sys 0.9.0` → `libloading 0.7.4` | `Cargo.lock:2940`, `:2953`, `:2989` |
| `gtk`/`gtk-sys 0.18.2`/`muda 0.20.0` already resolved; `gtk` is a **direct** dep | `Cargo.lock:2142`, `:3224`; `src-tauri/Cargo.toml:346-347` |
| `ksni` and `libxdo` are **absent** from the lock | `grep -c 'name = "ksni"' Cargo.lock` → 0 |
| `libappindicator-sys` has **no `build.rs`** — 100% `libloading` | registry dir listing; `src/lib.rs:13-55` |
| It tries ayatana first, then legacy, then **panics** | `libappindicator-sys-0.9.0/src/lib.rs:14`, `:19`, `:41-54` |

**The build-time gate is tauri-cli's pkg-config probe, not cargo's.** `rust.rs`
(`get_appindicator_library_path`) shells `pkg-config --libs-only-L` for `ayatana-appindicator3-0.1`,
then `appindicator3-0.1`, then `panic!("Can't detect any appindicator library")`. Both workflows
already install exactly that package: `.github/workflows/ci.yml:110` and
`.github/workflows/release.yml:300` (`libappindicator3-dev`). **Zero new apt packages, zero new lock
entries.**

**Packaging is mostly free too** — tauri-cli, once the feature is on, writes
`Depends: libappindicator3-1` into the `.deb`, `Requires: libappindicator3.so.1()(64bit)` into the
`.rpm`, and **copies the `.so` into the AppImage at `/usr/lib/`**. So the AppImage — this repo's
primary Linux path (`Makefile:337-338`) — is the one target that is self-sufficient. This matches
tauri#14234's empirical report exactly: AppImage → tray appears; `tauri dev` and `.deb` → does not.

**The tray is transport-independent.** Neither `tray-icon-0.25.1/src/` nor `libappindicator-0.9.0/src/`
contains `x11`, `X11` or `xembed` (grep: empty). libappindicator speaks D-Bus, so a native-Wayland GTK
process and an XWayland one behave identically, and this repo's `display_backend` setting
(`src-tauri/src/config/settings_types.rs:229,246-248`) is irrelevant to the tray. The X11-vs-Wayland
split in tauri#14234 is a *library-presence* difference, not a display-server one.

**Per-desktop reality — this is the answer to "documented Linux requires X":**

| Environment | What the user sees |
|---|---|
| Stock GNOME (Wayland or X11), Fedora/Debian | **Nothing. No icon, no error, no log line.** No SNI host exists (GNOME dropped the legacy tray in 3.26), and `tray-icon`'s error enum has four variants — `OsError`, `PngEncodingError`, `NotMainThread`, `Ksni` — **none of which can express "no host"**. |
| Ubuntu GNOME | Also nothing, until `gnome-shell-extension-appindicator` is installed **and the user logs out and back in** (Wayland does not honour Alt+F2 `r`). `libayatana-appindicator3-1` ships on Ubuntu by default, so the library is not the blocker there. |
| KDE Plasma | Icon appears. Plasma 6/Wayland has an open registration bug (tray-icon#336, reported on 0.21.3 — unverified at 0.25.1). |
| XFCE | Appears via `xfce4-panel`'s systray plugin (an SNI host); a known parsing regression in 4.20+. |
| i3bar / dwm / wlroots / bare Xvfb | **Silently invisible.** XEmbed-only or no host at all. |
| Any of the above | **Icon inert to left-click through `tray-icon`, no tooltip** — a property of this stack, not of the desktop. Electron's own docs are explicit that the Linux tray "uses StatusNotifierItem by default" and emits `click` on activation; Discord and Karere (which uses `ksni`) both click-to-restore. See the correction in *Unresolved contradictions*. |

**The ksni alternative is reachable, but it is a one-way door at this pin.** tauri 2.12.2 has **no
ksni passthrough whatsoever** (`grep -rn "ksni"` over the whole crate: empty) and its `tray-icon`
feature is a bare `["dep:tray-icon"]` (`tauri-2.12.2/Cargo.toml:129`). Adding
`tray-icon = { version = "0.25", features = ["ksni"] }` as a *direct* dep is legal and ksni **wins**
when both are on (`tray-icon-0.25.1/src/platform_impl/mod.rs:8-32`), so no fork is needed. What it
buys: `activate()` → `Click{Left}` (`ksni/mod.rs:166-172`), a real tooltip, and no temp PNG on disk.
What it costs, verbatim from `ksni/menu.rs:76-84`:

```rust
// TODO: support some predefined items like "Quit" or "About"
MenuItemKindSnapshot::Predefined(item) => Some(
    ksni::menu::StandardItem { label: …, enabled: false, ..Default::default() }.into()),
```

**Every predefined non-separator item renders permanently disabled.** A `PredefinedMenuItem::quit()`
would be dead text. The upstream fix already exists one minor later: tauri **2.13.0** added a
`linux-ksni` feature (commit `7d4c45824`, PR #16385) — but it moves `tray-icon` 0.25→0.27 and `gtk`
0.18→0.19, and `src-tauri/Cargo.toml:344-347` pins `gtk = "0.18"` deliberately to match tao/wry.
**Unmapped cascade; do not take it inside this card.**

**`x11` and `dbus` are not load-bearing for the tray.** Both are already in tauri's defaults
(`tauri-2.12.2/Cargo.toml:86-91`) and both are used only for the XDG portal theme path
(`tao-0.37.1/src/platform_impl/linux/portal.rs`, `window.rs:212-215`). Leave them alone.

---

### Q2 (interaction model) — the per-platform cost, and what is actually cheap

**The single fact that decides it:** at this pin the app gets the **AppIndicator backend, through
which `tray-icon` emits no click events at all.** `TrayIconEvent::send(` appears in exactly three
platform impls — `ksni/mod.rs:151`, `macos/mod.rs:561`, `windows/mod.rs:499,529` — and **nowhere in
`platform_impl/gtk/`**. Structural, not documentary. **This is a property of `tray-icon`'s GTK
backend, not of Linux:** the same protocol delivers `Activate` to Electron apps and to anything
built on `ksni`, and both click-to-restore in practice.

| Model | macOS | Windows | Linux (this stack) | Code cost |
|---|---|---|---|---|
| (i) left-click toggles; right-click menu | ⚠ needs `show_menu_on_left_click(false)` or you get toggle **+** menu on one click | ⚠ left-click fires **Down *and* Up** — must filter to `Up` or the window flickers (tauri#8869) | ❌ **not reachable without `ksni`** — reachable on Linux, just not through libappindicator | most: a `cfg` fork + an up-filter |
| (ii) every click opens a menu | ✅ the default | ✅ both buttons open it | ✅ **the only option that works here** | **least** |
| (iii) icon only | ✅ | ✅ | ❌ no click, no tooltip, may not even render | least, but worthless on Linux |

**Recommendation: (ii) as the baseline.** It is the only model that is uniform across all three
platforms *and* the least code. Prior art agrees: Electron's own tutorial, Deno's docs and Wails'
canonical example are all menu-only; zebra-launcher documented the same Linux constraint
("On Linux the icon only has a menu … clicking it does nothing else"). A hybrid worth considering:
(ii) plus left-click-toggle behind `#[cfg(any(target_os = "macos", windows))]` — (ii)'s uniformity
with (i)'s convenience where it is reachable, at the cost of one `cfg` block.

**Recent Spaces in a tray menu: no shipped app does this.** Zero found. Qt's own systray example
offers only "minimize, maximize, restore and quit". Drop it from scope.

**Menu contents the prior art converged on:** Show / Quit, optionally with Settings. That is it.

Four API facts that shape the implementation:

- **A `TrayIcon` does not require a menu** (`tray-icon-0.25.1/src/lib.rs:182`, `:250`), **but on
  Linux the icon "won't be visible unless a menu is set"** (`tauri-2.12.2/src/tray/mod.rs:214-215`).
  So a menu is mandatory in practice. Separators are a known ayatana-dbusmenu trouble spot (bulwark's
  AGENTS.md reports the whole menu rendering empty/truncated).
- **The tray must be created inside `setup()`**, not before `Builder::run` — tray-icon's docs
  require the event loop already running, and tauri#11462 reports an `async` command producing an
  icon that "does not react to mouse at all". This repo's `setup` hook is `src-tauri/src/lib.rs:805`.
- **Do NOT `app.manage(tray)`.** `TrayIconBuilder::build` already registers an owning clone in the
  resource table (`tauri-2.12.2/src/tray/mod.rs:445-450`), so the classic "icon vanishes when the
  local drops" trap **does not apply** — the real risk is failing to remove it.
- **Do NOT add `app.trayIcon` to `tauri.conf.json`** if you build in Rust: tauri's autobuild creates
  a *second*, useless tray from that key (`tauri-2.12.2/src/app.rs:2586-2605`), which is tauri#8982
  ("two tray icons will appear").

**Runtime menu mutation is live on all three** (`muda`: `set_text` → `SetMenuItemInfoW` /
`setTitle:` / `set_label`), so a Show↔Hide label swap is cheap. On Linux a menu, once set, **cannot be
removed or replaced** (`tauri-2.12.2/src/tray/mod.rs:240`) — set `None` is a silent no-op.

**TS-side tray exists** (`@tauri-apps/api` 2.12.3 ships `tray.d.ts`; `core:tray:default` is in the
generated schema) — but the repo's conventions point Rust: `src/lib/tauri.ts` is a barrel over
per-command wrappers with zero-arg wire pins, the window-raise logic already lives in Rust
(`commands/window_state.rs:182`), and a Rust tray handler calls it with no IPC hop. ADR 0053's rule
applies: register Rust-side, own the `#[tauri::command]`s, and `capabilities/default.json` need not
change.

---

### Q1 (assets) — new art is needed, and it is not a bundle-surface change

**The derive route fails, for three measured reasons.** `default_window_icon()` *is* populated on
macOS and Linux, not Windows-only (`tauri-codegen-2.7.2/src/context.rs:211-225` has a non-Windows
branch that `include_bytes!`s a PNG) — but on this repo it resolves to `icons/32x32.png`, the first
`.png` in `bundle.icon`, which is a full-bleed, zero-padding, white-on-`#1a1a1b` badge. At macOS's
**forced 18px fit** (`tray-icon-0.25.1/src/platform_impl/macos/mod.rs:281-283`) it is illegible;
`Image.rgba` is private so it cannot be resampled; and a template flag would invert a white glyph on
a dark ground.

**Recommendation: one new 36×36 alpha-only black glyph PNG at `src-tauri/icons/tray-icon.png`, wired
via `app.tray_icon`, and deliberately NOT added to `bundle.icon`.**

Bundle impact — **it touches neither ADR 0128 nor ADR 0129**: the asset is `include_bytes!`d at
compile time, not read at runtime, so it needs **no `bundle.resources` entry** (that key is absent
today), and every `scripts/check-*.sh` is blind to it (`check-file-size.sh`'s walk is filtered to
`src-tauri/src`, `src-tauri/tests`, `src` with `.rs/.ts/.tsx` only). The *one* way to make it a
bundle change is adding it to `bundle.icon`, which would also emit a spurious hicolor grid entry on
Linux.

Two caveats for the plan: the route needs `features = ["tray-icon"]` at `Cargo.toml:216` — a
feature-set edit in the same file whose `[[bin]]` logic ADR 0129 governs; and a glyph-only layer may
already exist in `app-icon.xcf`, which would make this a 10-minute export rather than a design task.
**That file's layers were not inspected — check before budgeting art time.**

**The declarative `app.tray_icon` route is the only one that can set `icon_as_template`**, because
`tray-icon`'s own `set_icon` hardcodes `icon_is_template = false`
(`tray-icon-0.25.1/src/platform_impl/macos/mod.rs:106-114`). That single hardcoded literal is a trap
for any future badge work: `TrayIcon::set_icon` routes straight into it, so a badge implementation
would silently destroy template rendering. Use `set_icon_with_as_template`.

**The gap this closes (angle 1's load-bearing unknown).** Angle 1 could not verify whether
`app.trayIcon` alone auto-enables the cargo feature, and called it "the single most important
unverified link". It does. The chain, every hop read:

- `tauri-utils-2.10.1/src/config.rs:3512-3520` — `AppConfig::all_features()` lists `"tray-icon"`,
  i.e. it is **CLI-managed**.
- `:3523-3527` — `AppConfig::features()` pushes `"tray-icon"` **iff `self.tray_icon.is_some()`**.
- `tauri-cli-v2.12.2/crates/tauri-cli/src/interface/rust/manifest.rs:301-310` — `rewrite_manifest`
  builds a `DependencyAllowlist` for `tauri` from `config.app.features()`, and `inject_features`
  (`:214-220`) **inserts missing features into the manifest's `features` array**.
- `:307` filters `tray-icon` out of `all_cli_managed_features` only, so the CLI *owns* it rather than
  rejecting it; `tauri-build-2.7.2/src/manifest.rs:48,54` filters it out of the *check* on both
  sides, so a hand-written `features = []` does not trip the allowlist error.

**So writing `app.trayIcon` in `tauri.conf.json` is sufficient to enable the feature at build time** —
no hand-edit of `Cargo.toml` is required for the CLI path. (A plain `cargo build`/`cargo test`
without the CLI would still see `features = []`; that is expected, and it is also why
`cargo check --features tauri/tray-icon` is the right local confirmation.)

---

### Q4 (autostart-into-tray) — the part with no first-party mechanism

**`tauri-plugin-autostart` 2.7.0 is the right pick, and the tag must be pinned.** Its workspace
requires `tauri = "2.12"` / `rust-version = "1.90"` (compatible), while the `v2` **branch** has moved
to `tauri = "2.13"` / `rust-version = "1.94"` — so a caret `"2"` would drag tauri off 2.12.2. Same
for `tauri-plugin-single-instance`: tag `single-instance-v2.5.5`, not the branch.

**The plugin's `enable()` does nothing about visibility.** I read the whole file; there is no window,
no activation-policy call, nothing. `enable()` just registers an OS entry. **There is no
first-party "start hidden" mechanism in tauri 2.12.2**: `CommandLineEvent` does not exist (grep:
zero files across tauri, tauri-runtime, tauri-runtime-wry, tauri-utils, tauri-plugin), and
`tauri::Env` exposes only `appimage`, `appdir` and `args_os` (`tauri-utils-2.10.1/src/lib.rs:273-283`).

**The only workable shape is a self-minted argv flag, plus a consumed relaunch marker.** Unsloth
Studio shipped exactly this (PR #8033) and wrote down why the marker is not optional:

> "tauri's restart re-execs with the original argv (`process.rs: Command::new(path).args(env
> .args_os.iter().skip(1))`), so a login start's `--hidden` survived an update installed from the
> tray. The restarted app then took every hidden path again and went back to the tray with no window,
> and no Dock icon on macOS."

**Verified against this repo — the hazard is already present.** Both relaunch paths forward
`argv[1..]`: `src-tauri/src/commands/update.rs:381` (`restart_target` returns `args.get(1..)`) and
`:592` (the owned Linux spawn), plus tauri's own `process.rs:83,119,144`. Unsloth's failure
direction is the one to copy: *"It fails toward showing: a marker that cannot be written or removed at
worst shows a window that would have stayed hidden."*

**`"visible": false` alone is rejected** — it expresses "hidden always", which is exactly what
ADR 0021 exists to prevent, and this repo has *already* been bitten by the window-state plugin
revealing a deliberately hidden window (issue #91; `src-tauri/src/lib.rs:497-512`,
`navigation_guard.rs:160-174`, pinned by a textual test at `lib.rs:1348`). A second
"deliberately hidden window" case walks straight back into it.

**The OS mechanisms, and where each one leaks:**

| | Artefact | Removed by `disable()`? |
|---|---|---|
| Windows | `HKCU`/`HKLM …\CurrentVersion\Run` value named `Fulcrum`, plus `Explorer\StartupApproved\Run` = `02 00…` | **Mostly.** The plugin never sets `WindowsEnableMode`, so it gets `Dynamic`: an elevated `enable()` writes HKLM and a later *unelevated* `disable()` swallows the access-denied and **leaves the value behind while reporting success**. |
| macOS | `~/Library/LaunchAgents/Fulcrum.plist`, `RunAtLoad=true`, **no `launchctl` call** | Yes, **iff `app_name` is unchanged** — a `productName` rename orphans it forever. And LaunchAgent plists carry no app identity, so Login Items shows the **signing cert's team name** (Handy #337, screenpipe #3298) and it never appears under "Open at Login". |
| Linux | `~/.config/autostart/Fulcrum.desktop`, `Exec=` the `$APPIMAGE` path | Yes (file removed) — but the `Exec` **breaks when the user moves the AppImage** (HushMic documents this as a caveat), and `is_enabled()` is literally `file.exists()`, so a **DE-disabled entry reads as ON**. |

macOS **SMAppService** is the clean answer (bundle-attributed, clean unregister) and it exists in
`auto-launch` 0.6 — but `tauri-plugin-autostart` 2.7.0's `MacosLauncher` has only `LaunchAgent` and
`AppleScript`, with no builder method for it. Two shipped apps hand-rolled it.
**There is no `AutoStartTheme` in this plugin** — if a card cites one, it is citing a name that does
not exist.

**Uninstall cleanup covers NSIS only.** Tauri's bundler gained an uninstaller hook
(`2b960dfd`) that deletes the HKCU Run value — **NSIS + `currentUser` + HKCU only**. Every macOS and
Linux artefact, and every other Windows install mode, survives uninstall. That is the card's
"leftover login item" failure mode, unfixed upstream.

**Consent shape — the card's ADR 0123 citation does not support it.** ADR 0123 resolves to exactly
one file and is about **user-supplied tool code**, not registration side effects. It contributes two
transferable rules ("a registration-shaped side effect needs an explicit, answerable question";
"if the app cannot verify the state, announce it per row rather than silently") and no ruling on
default-on/off. **The in-repo precedent to copy instead** is `mail_mode_enabled`
(`src-tauri/src/config/settings_types.rs:488-514`) — the repo's fullest written argument for
default-OFF, including *"OFF IS STABLE PERMANENTLY"* and why a serde default can never override a
stored `true`. ADR 0032 is the canonical default-OFF pattern; ADR 0137:106 has the principle
("a fail-safe-off default is protection against a trigger the user did not ask for"). The UI shape
already exists (`SettingsRow` + `Switch`, `GeneralSection.tsx:78-90`), and three mechanical
follow-ons are mandatory: the field must go **LAST** in `AppSettings` (key order is contractual,
`settings_types.rs:544-547`), it must be enumerated in `config.rs:1440-1470`'s round-trip test, and
`scripts/check-commands.sh` reddens on a command with no literal `invoke()` consumer.

---

### Q3/the Close decision — the mechanics, and what breaks

**The `CloseRequested` shape is settled and simple.** `tauri::WindowEvent::CloseRequested { api, .. }`
with `api.prevent_close()` (`tauri-2.12.2/src/app.rs:97-106`, `:115-121`). There is no newer shape —
no `CloseRequestResponse` exists anywhere in 2.12 or 2.13. **The renderer needs no change**:
`WindowControls.tsx:99` calls `win.close()`, whose own doc says it emits `CloseRequested` first, so
the pin in `WindowControls.test.tsx` stays green while the button's *meaning* changes. Tauri
auto-prevents close only if the JS side has a `tauri://window-close-requested` listener; this repo
has none, so there is no competing auto-prevent.

**The tray's Quit must be `app.exit(0)`**, and the reasons are load-bearing: it runs the full
teardown in order — plugin geometry save → this repo's `RunEvent::Exit` flush/reap/mail-shutdown
(`lib.rs:947-975`) → `cleanup_before_exit` (tray icons cleared) → exit. The alternatives are all
wrong: `window.close()` re-enters the hide handler; `destroy()` bypasses `CloseRequested` *and* only
quits when the window store empties (unreliable here — the app spawns `web-fetch-render-*` windows,
`agent/web/render.rs:135`); `std::process::exit` skips `RunEvent::Exit` entirely, losing the flush,
the reap, the save and the tray cleanup — the exact data loss this repo documents twice
(`lib.rs:949-957`, `update.rs:494-500`).

**Geometry survives hide→quit→relaunch. Visibility does not.** This is the finding that needs an ADR:

- **Size/position/maximized: preserved.** A hidden window reports its *real* last geometry on all
  three platforms — macOS `orderOut:` leaves the `NSView` frame intact; Windows `GetClientRect` /
  `GetWindowRect` are valid on a hidden HWND and `IsIconic` is false; Linux tao caches geometry in
  atomics written only by `connect_configure_event`, which `hide()` does not generate (the Linux half
  is **inference** from source, not measured).
- **The app then relaunches HIDDEN.** `StateFlags::all()` includes `VISIBLE` (`:56`, `:62-67`),
  the plugin registers with default flags (`lib.rs:510-512`), `should_show = state.visible`
  (`:227`), and `show()` is gated on it (`:262-265`). ADR 0021's `:13` guarantee — *"a `visible:
  false` window is reliably shown on first run"* — is **first-run-only** from that point.
- **Flag surgery is the wrong fix.** Dropping `VISIBLE` would make the plugin **never** `show()` on
  restore, and the config ships `"visible": false`, so "always visible on relaunch" needs an
  app-side show.

**ADR 0038's exemption: a tray click is neither attention nor exempt, and that is fine.** The
listener is window-level capture-phase `pointerdown`/`keydown`/`wheel`
(`src/hooks/useAttentionAlert.ts:424-447`) with the `[data-window-control]` escape at
`WindowControls.tsx:75`. A tray click produces **no DOM event**, so it never reaches that listener —
it can neither disarm a pending alert nor count as attention. **A hidden window reports not-focused
on every platform** (the probe is `is_focused()` only, `lib.rs:285-293`), so **alerts fire while
hidden** — which is intended (`lib.rs:268-271`: "a hidden window is this feature's whole customer")
but ADR 0038 never says it in visibility terms. One sentence closes the card's open question 5.

**The macOS Dock door is dead today.** Dock-click on a hidden app emits `RunEvent::Reopen`, which
this repo does not handle (`grep "RunEvent::Reopen" src-tauri/src` → 0). A product decision is owed.

**The relaunch path already tears the tray down correctly.** `cleanup_before_exit` clears
`manager.tray.icons` (`tauri-2.12.2/src/app.rs:1128-1140` — verified, that is exactly what is there),
and both this repo's relaunch branches run it before spawning. **No new ordering work** — but the
constraint must be stated: after `cleanup_before_exit()` no Tauri API may be used, so the geometry
save, the flush and the reap all stay *before* it.

**Single-instance and the updater: compatible on Linux and Windows, a plausible race on macOS.** The
2.5.x lock is released in `cleanup_before_exit` (PR #3482), *before* either relaunch path spawns.
But macOS's `restart_macos_app` prefers `open -n <bundle>` (`tauri-2.12.2/src/process.rs:91-131`),
which starts a **new** instance — one that would find the old process's socket, hand over its args,
and exit, making the update look installed while doing nothing. OpenUsage hit the same class from the
other direction. **Flagged, not solved.**

---

### Q5/Q6 (attention + badge) — defer, and here is why the cheap version is the right one

**No first-party tray badge exists.** Zero badge/overlay/counter concept in the tray API.
`Window::set_badge_count` is a Dock/taskbar badge and is "Unsupported" on Windows;
`TrayIconBuilder::title` is the closest thing and is **Windows: Unsupported**, Linux-only-with-an-
icon, and documented as something that "shouldn't be shown unless a user requests it".

**The churn hazard kills the composited-badge idea at this pin.** tauri#12060 is open since 2.1.1:
the tray "appears and disappears unpredictably … **No errors or panics are logged**". Handy #1948
reports the same on macOS and notes frequent icon switching also causes GdkPixbuf errors on Linux.
**Note the upstream repro is a `set_title` call**, so the "just use the title to dodge it" idea does
not work either. The one shipped fix is Handy's diff-and-coalesce applier — a single desired-state
snapshot with one main-thread applier that touches the native tray only for changed parts — which is
real work and belongs on a later card, as the card already says.

**Recommendation: ship a static icon, no badge.** This matches the card's "Not this card" and the
shipped incumbent's choice (Slack uses discrete dot *states*, not counts).

---

## Unresolved contradictions

0. **RESOLVED AGAINST THE FIRST DRAFT — "Linux can't do tray clicks" was wrong, and the reason it
   was written is the lesson.** The first draft of this report said, in three places, that a Linux
   tray has no click event and that click-to-toggle "is not implementable" — reading it as a property
   of Linux. **The owner pushed back with a counterexample from their own desktop: Discord's and
   [Karere](https://github.com/tobagin/karere)'s tray icons both click-to-restore/unminimize.** That
   is correct, and the draft was wrong.

   **What the evidence actually says.** The SNI spec has carried `Activate` since the beginning —
   [§3.2.2](https://specifications.freedesktop.org/status-notifier-item/latest-single): *"VOID
   org.freedesktop.StatusNotifierItem.Activate (INT x, INT y); Asks the status notifier item for
   activation, this is typically a consequence of user input, such as mouse left click."* KDE Plasma
   and Waybar send it. [Electron's own docs](https://electronjs.org/docs/latest/api/tray) say the
   Linux tray *"uses StatusNotifierItem by default"* and emits `click` on activation — Discord is
   Electron, so it implements SNI directly. **Karere is the sharper counterexample**: its CHANGELOG
   records *"System tray (StatusNotifierItem via `ksni`)"* — a Rust/GTK4/libadwaita app that reaches
   `ksni` **directly**, which is the same crate this repo *could* reach. Two apps on two unrelated
   stacks both get left-click, so the capability is plainly in the protocol.

   **Where my claim was actually true, and why I over-scoped it.** The limit is one library deep:
   `tray-icon`'s GTK backend calls into **libappindicator-rs**, whose FFI table loads only
   `app_indicator_set_secondary_activate_target` / `…get_…` (`libappindicator-sys-0.9.0/src/lib.rs:1049`,
   `:1205`) and has **no `activate` symbol whatsoever** — `grep -c activate` over the safe wrapper
   crate returns 0. The GTK backend is **159 lines with no `connect` call at all**. So there is no
   handler for a left-click to reach. `libayatana-appindicator` later added an `activate` signal +
   `Activate` D-Bus method ([`90ce95a6`](https://github.com/AyatanaIndicators/libayatana-appindicator/commit/90ce95a6ba93f4f4b2e777041b77e4e7e7e65284),
   2026-04-28), but the onboard-osk maintainer's note is the honest state of it: *"the 'activate'
   signal only exists with [libayatana-appindicator#4], **not yet in any released lib**"* — and the
   repo is now marked **OBSOLETE** in favour of `libayatana-appindicator-glib`. **So even the
   appindicator route is a dead end upstream, which strengthens the `ksni` conclusion rather than
   weakening it.**

   **The failure mode this is an instance of.** The draft's angle found true, source-verified facts —
   `TrayIconEvent::send` absent from the GTK impl, `set_tooltip` discarding its argument — and then
   attributed them one level too high, to *Linux*, because that was the level the question was asked
   at. It is the same shape as this repo's own recorded trap: *"A grounding report's silence is not a
   measurement of absence."* **A library not supporting something is not the platform not supporting
   it.** The counterexample that caught it came from one person's desktop, which is what a counter-
   example from a human is for.

   **What survives:** the recommendation. Model (ii) — menu on every click — is still the right
   baseline, because it is the only model reachable through *this* stack on all three platforms with
   the least code. But the honest framing is "not reachable through libappindicator, and the
   appindicator route is deprecated upstream", **not** "Linux can't do it". The `ksni` route is real,
   it is what Karere uses, and if left-click-to-restore matters to the owner it is a live option —
   with its known cost (predefined menu items render permanently disabled on `tray-icon` 0.25.1, so
   Quit must be a plain `MenuItem` with a hand-written handler).

1. **Fail-open vs fail-closed on the tray probe.** Atomic-Chat probes at close time and exits on any
   failure or timeout; cinny uses `unwrap_or(false)`; limusic is optimistic then cleared by the
   backend; jellyfin-mpv-shim fails **open** on a read error (`return True`). Both directions are
   shipped and defended. **My reading: fail closed is right for a hide gate** — a false positive
   hides the user into a void, a false negative just quits. But this is a judgement, not a
   measurement, and it is the single decision the Close ADR must state explicitly.

2. **Windows UX guidance says the opposite of what the ask implies.** Microsoft's own
   Notification Area guideline: minimize-to-tray is "no longer recommended", requires that "doing so
   is **optional and users must opt in**", and — decisively — *"**Use the Minimize button on the
   application's title bar, not the Close button.**"* Close-to-tray is a documented *deviation* from
   the Windows guidelines, not an implementation of them. The user's choice (a setting, opt-in)
   satisfies the opt-in half. Users notice the button half: the Spotify mega-thread has a user who
   "was perfectly happy with minimise to tray" but objected that Spotify did it "by clicking the x
   rather than the minimise icon". **This does not overturn the decision; it must be stated in the
   ADR so the deviation is deliberate.**

3. **One app removed a tray outright, with a stated reason.** Seelen-UI #1037 (removed 2025-10-01):
   *"In most cases, tray icons just open the main application — the same functionality you get from
   launching from Start Menu or Taskbar."* That is the same test Microsoft applies ("Is the icon
   primarily to launch a program? … the notification area isn't intended for quick program or command
   access"). **If Fulcrum' tray is mostly a Show button, this is the strongest argument against
   the whole feature and the ADR should answer it explicitly.** No app I found removed a tray
   *because of* a lockout — the lockouts are all bugs against apps that kept it.

---

## Gaps

**Measured-by-nobody (the honest list).** Nothing was built or run. No `cargo check` with the
feature on (both attempts timed out on this box). No `.deb`/`.rpm`/`.AppImage` was produced or
inspected, so the `Depends:`/`Requires:`/`appimage_files` claims are read from tauri-cli source. No
macOS or Windows host exists here. Nobody has run this app with a tray on any desktop.

1. **`cargo check --features tauri/tray-icon` has not been run.** The lock analysis says the Linux
   compile cost is near-zero; it is inference, not measurement. **Cheapest possible confirmation and
   it should be the plan's first task.**
2. **`app-icon.xcf`'s layers were not inspected** — a glyph-only layer may already exist, which
   decides whether the asset is a 10-minute export or a design task. Check before budgeting art.
3. **Transparent frameless hide/show flash is unmeasured on all three platforms.** No repo doc
   covers it (searched `docs/research/` and `docs/decisions/` — no transparency ADR exists), no
   source mechanism predicts it. The adjacent measured fact is that a *webview crash* leaves a
   frameless transparent GTK window alive and completely invisible (`window_state.rs:283-286`), so
   Linux is the platform to test first.
4. **Linux hidden-window geometry at Exit is inference** from tao's configure-cache. A one-line dev
   check settles it: hide, quit, read `~/.local/share/codes.fulcrum.desktop/.window-state.json`.
5. **The macOS `open -n` × single-instance race is flagged, not solved** (see above).
6. **`RunEvent::Reopen` is unhandled**, so the macOS Dock door is dead for a hidden app. Product
   decision owed.
7. **The seam for reading "close to tray" from inside the Rust close handler is unowned.** The
   handler is registered once; the setting is renderer/store-side. Managed state read at event time
   vs. a Rust-side settings value — the plan must pick, because the handler cannot be written
   without it.
8. **Whether niri renders an SNI item is untested** on this very machine (it has a live
   `StatusNotifierWatcher` and `libappindicator3.so.1`, but no `-dev` pkg-config entry — so
   `tauri dev` would very likely show an icon while `tauri build` would panic at
   `Can't detect any appindicator library`. A dev/build asymmetry worth knowing).
9. **The 2.13 bump cascade is unmapped** — `gtk` 0.18→0.19, `tray-icon` 0.25→0.27, plus whatever
   tao/wry move. `linux_env.rs`, `settings_types.rs` and `window_state::install_gtk_bridge` all touch
   GTK directly, and ADR 0116 records `tray-icon 0.25.1` as a `windows-sys`-constraint node.

---

## The card's own claims, re-measured

The card asked to re-verify its baseline. Four corrections, all measured at `fc160cf9`:

1. **"Three stale `tray` citations" → there are TWO, and they are not stale.**
   `grep -rnE '(^|[^A-Za-z])tray' src-tauri/src` returns exactly two lines: `update.rs:582` and
   `update.rs:642`. (A naive `grep -i tray` returns 12, but ten of those are the substring in
   "stray" — `grep -w` also fails here, so the character-class spelling is the one to use.)
   More importantly, **the citations resolve**: `app.rs:1128-1140` is `cleanup_before_exit()` in
   `tauri-2.12.2/src/app.rs` (2,833 lines), verified to contain exactly
   `#[cfg(all(desktop, feature = "tray-icon"))] self.manager.tray.icons…clear();`, and
   `app.rs:1448-1454` is the `RuntimeRunEvent::Exit` arm. `src-tauri/src/app.rs` indeed does not
   exist, but the card read the citations as pointing at *this repo's* file; they point at the
   **crate's**, in the style the surrounding comments already use (`update.rs:46`, `:455`, `:611`,
   `:640`, `lib.rs:876`, `storage/batching.rs:203` all cite `app.rs:NNNN` unqualified).
   **The card's "Not this card" item — "correct the three stale citations" — is therefore
   unnecessary. There is nothing to correct.** The one real gap is that they are unqualified, which
   is a readability nit, not a defect.

2. **ADR 0056 is a fifth interaction the card did not list.** `docs/decisions/0056-…md:27` states
   the key-focus re-assert arm is safe *because* "this app has exactly one [focusable widget]
   (`decorations: false`, no native menu bar, **no tray**)". A tray with a menu is precisely what
   that sentence names as the breaking change. **An amendment is owed** — this is the same class as
   the ADR 0021 and ADR 0038 interactions the card already anticipated, and it is not on its list.

3. **ADR 0123 does not support the consent claim.** See Q4. Use `mail_mode_enabled` / ADR 0032 /
   ADR 0137 instead.

4. **ADR 0021's version citations are stale in the other direction** — it is written against tauri
   2.11.5 and escalates to plugin "2.5.0", while this tree ships tauri 2.12.2 and plugin 2.4.0. Not
   this card's defect to fix, but the amendment should not repeat the numbers.

---

## The next step

**Plan from this report. The order below is load-bearing.**

1. **First task: `cargo check --features tauri/tray-icon`** (gap 1). It is cheap and it either
   confirms the lock analysis or invalidates the whole "the build is free" claim.
2. **Then the tray + close-to-tray, as one ADR** covering: the Close decision (A, per the user, as a
   default-OFF General setting); the tray-liveness gate and its fail direction (contradiction 1);
   what ADR 0021's `Exit`-saves-geometry guarantee becomes (first-run-only); what ADR 0038's
   exemption says about a hidden window and a tray click; **and the ADR 0056 amendment**. The
   Windows-guideline deviation (contradiction 2) and the Seelen-UI argument (contradiction 3) belong
   in the same document, answered rather than omitted.
3. **Autostart is a separate, later change.** It is the only part with an irreversible OS side
   effect, it is the part with no first-party hidden-at-launch mechanism, and it inherits the
   argv-forwarding hazard through both existing relaunch paths. Independently revertable, as the
   card already wants.
4. **`WindowControls.test.tsx` is not touched.** `win.close()` still fires `CloseRequested`; only
   its meaning changes. The card's done-when anticipated an update there — **it does not need one**,
   and that is worth stating so nobody "fixes" a passing test.
5. **Defer:** the badge, recent-Spaces-in-menu, and the tauri 2.13 bump. Each is its own decision
   with its own cost, and none is needed for a working tray. **The `ksni` backend is a different
   case** — it is not "deferred", it is **the live option for left-click-to-restore** (contradiction
   0), and if the owner wants that behaviour it should be decided at `specify` time rather than
   discovered during implementation. Its cost is known and bounded: predefined menu items render
   permanently disabled on `tray-icon` 0.25.1, so Quit becomes a plain `MenuItem` with a
   hand-written handler.