# Fulcrum — build & validation entry points.
#
# The project validates from TWO roots (see AGENTS.md): the frontend from
# the repo root (`pnpm`) and the Rust workspace from the repo root too
# (`cargo`) — the root `Cargo.toml` carries the `[workspace]` since T4.
# A branch is ready to merge when `make check` is green.
#
# One-time setup (system packages, NOT done by `setup`):
#   - Rust: pinned in rust-toolchain.toml at the repo root (rustup honours it
#     automatically in the workspace; `make` reads it for the root recipes)
#   - Node >= 22.19
#   - Linux: libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev
#
# `build` (release) signs the updater artifacts: it needs
# TAURI_SIGNING_PRIVATE_KEY_PATH pointing at the secret key (a clean
# single-line base64 file — no trailing newline) and prompts for the
# key password. On Fedora (41+) it also auto-sets NO_STRIP=1 — the
# AppImage bundling step (linuxdeploy) fails there because the old
# `strip` frozen inside the linuxdeploy AppImage can't parse the newer
# `.relr.dyn` ELF sections in Fedora's system libraries (see README);
# override with `make build NO_STRIP=` (force off) or `NO_STRIP=1` (force on).
#
# `appimage` + `install-appimage` are the local counterparts: they build only
# the AppImage, deliberately without the updater signing step, and install it
# under the name this machine actually launches (`~/AppImages/fulcrum.appimage`),
# so an OS notification can be attributed to a real installed app.

PNPM     := pnpm
# The Tauri member package: where the app's own files live (its icons, its
# manifest). NOT the cargo root anymore — the repo root is, since the root
# `Cargo.toml` gained the `[workspace]` table (T4).
RUST_DIR := src-tauri

# The Rust toolchain is pinned by the repo-root `rust-toolchain.toml`, but rustup
# resolves that file from the CWD and the recipes below run from the repo root
# (`--manifest-path`), which would silently use whatever `rustup default` is —
# exactly the local/CI drift the pin exists to prevent. Read the channel out of
# the file and name it, so `make check` lints and tests on the compiler CI does.
# The file moved here from `$(RUST_DIR)/` when the workspace root moved up; keep
# these two paths distinct — the pin is at the root, the package is in `src-tauri/`.
RUST_CHANNEL := $(shell sed -n 's/^channel *= *"\([^"]*\)".*/\1/p' rust-toolchain.toml)
CARGO        := $(if $(RUST_CHANNEL),cargo +$(RUST_CHANNEL),cargo)

# The Fedora AppImage workaround (see header): auto-detected from
# /etc/os-release. A command-line `NO_STRIP=…` always wins (GNU make
# gives command-line variables precedence over this `?=`), and the var
# is only exported when NON-EMPTY — a non-Fedora build is untouched
# regardless of how Tauri interprets an empty value.
NO_STRIP ?= $(shell grep -q '^ID=fedora' /etc/os-release 2>/dev/null && echo 1)

# The host OS, resolved once when this file is READ: `install` refuses off
# Linux before any prerequisite is scheduled, which a recipe line cannot do.
IS_LINUX := $(filter Linux,$(shell uname -s))

# The AppImage bundle Tauri writes, and where `install-appimage` puts it. The
# destination is unversioned and spelled with a lowercase `.appimage` because
# that is the file this machine already runs: a rebuild is then an in-place
# upgrade rather than a second app beside it, and the desktop entry survives a
# version bump without being rewritten. The bundle path is hardcoded like
# `build`'s help text, so a non-default CARGO_TARGET_DIR needs `APPIMAGE_DIST=…`
# (a command line value wins over either of these, as it does for NO_STRIP).
# It hangs off the repo-root `target/` now, not `src-tauri/target/`: the shared
# workspace target dir sits at the cargo root (T4).
APPIMAGE_DIST := target/release/bundle/appimage
APPIMAGE      ?= $(HOME)/AppImages/fulcrum.appimage

# What the desktop entry's `Exec=` runs. Empty = decide at install time (see
# `install-desktop`); set it to pin the value, e.g. `make install-desktop
# DESKTOP_EXEC=fulcrum`.
DESKTOP_EXEC ?=

# `install-desktop` preserves an existing `~/.local/share/applications/fulcrum.desktop`
# so custom edits (e.g. env vars or flags) survive `make install`. Set
# `FORCE_DESKTOP=1` to overwrite it.
FORCE_DESKTOP ?=

# The 512x512 PNG `install-desktop` installs, spelled RELATIVE to $HOME so both
# consumers below resolve the identical absolute path from the shell's own
# `$HOME` at recipe time — the entry then belongs to whoever ran the install, not
# to the home directory of whoever wrote it. Shared because `Icon=` and the
# Nautilus file metadata must name one file, and two copies of the path drift.
HICOLOR_ICON_REL := .local/share/icons/hicolor/512x512/apps/fulcrum.png

# The palette preview: a dev-only generator that renders every Palette reading from the
# real compiled stylesheet (see the header of the script for why it exists). The script
# regenerates `dist/` itself and refuses to trust a stale one, so `dist/` being
# gitignored costs nothing here.
#
# `PREVIEW_ARGS` stays EMPTY on purpose — never give it a `#`-bearing default. A `#`
# written into a variable ASSIGNMENT in this file is stripped to end-of-line as a comment
# when make parses it, so a default like `--accent rose-pine light #d7827e` would ship
# silently truncated (measured: the value arrives as `--accent rose-pine light `).
# A `#` arriving via the COMMAND LINE is a different story and the distinction matters,
# because the usual explanation for the loss below is the wrong one: make does not
# re-parse command-line values for comments, so the `#` reaches the recipe INTACT
# (measured: `make -n` shows the full string, hex included). The truncation happens in
# the SHELL that runs the recipe — this recipe expands `$(PREVIEW_ARGS)` UNQUOTED, and a
# shell reading an unquoted `#` starts a comment there and drops the rest of the line.
# Hence: quote ONLY THE HEX, or backslash-escape it.
#   make palette-preview PREVIEW_ARGS="--accent rose-pine light '#d7827e'"   correct
#   make palette-preview PREVIEW_ARGS="--accent rose-pine light \#d7827e"    correct
#   make palette-preview PREVIEW_ARGS='--accent rose-pine light #d7827e'     hex GONE —
#     your shell eats the outer single quotes before make ever sees them, so the bare
#     `#` lands in the recipe line unquoted and the SHELL drops the hex. The reflex
#     answer — blaming make and quoting the whole value — is the one that fails.
PREVIEW_SCRIPT := scripts/palette-preview.mjs
PREVIEW_ARGS ?=

.DEFAULT_GOAL := help

# ── Setup / dev ───────────────────────────────────────────────────────

# ONE entry, id `fulcrum` (file name = id + `.desktop`). The entry id is only
# useful while it equals the app id the desktop actually sees, and here that is
# the EXECUTABLE name, not the bundle identifier: Tauri hands the identifier to
# GTK only when `app.enableGtkAppId` is set — `let app_id = if
# manager.config.app.enable_gtk_app_id { Some(identifier) } else { None }`
# (tauri 2.12.2 — the version `Cargo.lock` pins — src/app.rs:2446) — and this
# project never sets it (default `false`), so GTK derives the app id from
# `prgname`, i.e. `fulcrum`. The window's Wayland app_id/WM_CLASS is
# therefore `fulcrum`, which made `StartupWMClass=codes.fulcrum.desktop`
# match no window, and the alerts carry `app_name="fulcrum"` (notify-rust
# defaults it to the executable name), so that entry was never consulted for a
# notification either. The second entry was
# dead weight, and two fulcrum-ish identities in the desktop database is an
# attribution hazard — exactly the mis-crediting the shared `Exec=` below was
# written to manage. Do NOT reach for `identifier` in tauri.conf.json to
# "restore" the second id: that string is the bundle/updater/D-Bus identity,
# while the entry id is a DESKTOP id whose only job is to match the app id and
# `app_name`.
#
# Also know this, because it is live on the machine this recipe was written on:
# AppImageKit's own desktop integration writes THE SAME PATH —
# `~/.local/share/applications/fulcrum.desktop` — and there that file
# currently reads `Exec=env DESKTOPINTEGRATION=1
# /home/daniel/AppImages/fulcrum.appimage` with
# `Icon=/home/daniel/AppImages/.icons/fulcrum`, i.e. AppImageKit's copy, not
# this one. Both writers target one XDG path, so whichever ran last owns the
# file. Escape hatch, not detection: run the AppImage with
# `DESKTOPINTEGRATION=no` (or never accept its "install integration" prompt) and
# this recipe stays authoritative. Detecting or arbitrating that in make is
# deliberately not done: it is machine state this file cannot see, and the
# documented escape hatch is cheaper than a heuristic.
#
# The `Comment=` and `Categories=` below MIRROR `bundle.shortDescription` and
# `bundle.category` in tauri.conf.json — the bundler's own template is
# `Comment={{comment}}` / `Categories={{categories}}`, and AppImageKit
# republishes THAT generated file into this very path on every AppImage launch.
# Left to drift, the app's description and grid category would depend on which
# of the two writers last owned the entry.
#
# `shortDescription` is NOT SET in tauri.conf.json, on purpose: the bundler
# falls back to `package.description` from `src-tauri/Cargo.toml`
# (`settings.rs`'s `short_description()` is `.unwrap_or(&self.package.description)`),
# and the override that used to sit there had drifted to "Fulcrum Coding Agent"
# while Cargo.toml said "an agentic email client" — one product, two identities,
# and the shipped rpm/deb/desktop all carried the stale one. One source is the
# fix; a second copy is the bug. This `Comment=` still mirrors the RESULT, so if
# Cargo.toml's description changes, this line must move with it.
#
# ⚠ NO GUARD PINS THAT MIRROR. It drifted silently for exactly that reason, and
# nothing here would have reddened. Recorded rather than fixed, because a guard
# that reads a Makefile printf format string is a brittle instrument; the
# ownership note above is the cheap alternative.
#
# `Exec=` has one meaning here: the AppImage when one is installed at
# $(APPIMAGE), otherwise the `fulcrum` on PATH. `install-appimage` therefore
# writes no entry of its own — it re-runs this recipe, so there is a single
# writer and the two targets cannot silently fight over `fulcrum.desktop`;
# it also pins DESKTOP_EXEC, so the value cannot depend on the AppImage having
# landed before this recipe reads it. Cost of that choice: a standalone run
# here depends on machine state, so an AppImage you stopped using still wins —
# delete it, or pass `DESKTOP_EXEC=fulcrum`, then re-run.
#
# `Icon=` is an ABSOLUTE PATH to the 512x512 PNG installed just above, not the
# themed name `fulcrum`. Measured on this machine, in that order of evidence:
#
#   - with `Icon=fulcrum` the app had no icon in the grid, the dash, alt-tab
#     or the alert banner, while entries here that spell an absolute path do
#     (`orcaslicer.desktop` -> `/home/daniel/AppImages/.icons/orcaslicer`,
#     `jetbrains-toolbox.desktop`, `install4j_u9hsk6-roomeqwizard.desktop`), and
#     AppImageKit's own copy of this entry — which did show the icon — used
#     `Icon=/home/daniel/AppImages/.icons/fulcrum`;
#   - a FRESH GTK process agrees: `Gtk.IconTheme.has_icon("fulcrum")` is FALSE
#     although the PNG sits in `~/.local/share/icons/hicolor/<size>/apps/`, while
#     it is TRUE for the 9 Chrome PWA names in those SAME directories.
#
# Do NOT take the easy lesson, "GNOME cannot resolve themed names out of
# ~/.local/share" — the Chrome PWAs are the counter-example, and chasing it gets
# the diagnosis wrong. One stale file is the whole story:
# `~/.local/share/icons/hicolor/icon-theme.cache`, last written 2026-10-01,
# ELEVEN DAYS before these PNGs landed. It indexes those 9 Chrome names and
# `zwift`, and not `fulcrum`; delete it and `has_icon("fulcrum")` flips to
# TRUE while Chrome's entries stay FOUND (measured on the live tree, both ways).
# The themed name was never the problem — the index of it was.
#
# So this recipe removes that index after installing, and deliberately does not
# rebuild one. The user hicolor tree has no `index.theme`, which is exactly why
# `gtk-update-icon-cache -f` exits 1 with "No theme index file." — and the
# `|| true` this recipe used to carry hid that, which is how the index went
# stale unnoticed in the first place. Writing an `index.theme` would be the
# wrong cure: it makes the cache authoritative, so any directory it fails to
# list stops resolving, and icons that work today by plain directory scan
# (another app's drop, a `scalable/apps` svg) would go missing. Removing the
# index leaves every consumer on the scan path, which sees what is on disk.
#
# The absolute `Icon=` above is still worth having, for that reason and no
# other: it bypasses theme lookup entirely, so a future stale or absent index
# cannot take the grid tile, the dash or alt-tab down with it.
#
# The alert banner goes through a different door and DOES depend on the index
# being gone: its icon is `notify_rust::Notification::auto_icon()`'s
# `exe_name()` (notify-rust 4.18.2, notification.rs:270) — the literal string
# `fulcrum` on the D-Bus `app_icon`, which the daemon resolves as a THEMED
# NAME without ever reading this entry. If the banner is still iconless after
# this, that is the next suspect, and it is fixed in `attention/delivery.rs`
# (hand it a path), not here.
#
# The hicolor sizes stay installed regardless: the themed name is a public
# surface (that banner, GNOME's own lookups, anything scanning the tree).
.PHONY: install-desktop
# ⚠ AN EXPLICIT `DESKTOP_EXEC` ALWAYS REWRITES THE ENTRY, AND THE THIRD
# CONDITION IS WHY.
#
# `install-appimage` passes `DESKTOP_EXEC='$(APPIMAGE) %U'` precisely so the entry
# points at the artifact it just installed — but this recipe used to refuse to
# overwrite ANY existing entry without `FORCE_DESKTOP=1`, so that path was
# computed and then thrown away. The failure is quiet and expensive to
# diagnose: the entry keeps `Exec=fulcrum %U` from an earlier bare run, `fulcrum`
# is not on PATH, and clicking the launcher's icon does nothing at all while
# `make install` reports success.
#
# So the "keep it" branch is now guarded on `DESKTOP_EXEC` being EMPTY too. A
# caller that names an Exec is asking for this entry to say something specific, and
# "it already exists" is not an answer to that. `make setup` and `make dev` pass no
# `DESKTOP_EXEC`, so they keep the old idempotent behaviour untouched.
install-desktop: ## Install icons and desktop entry to ~/.local/share if absent (Linux only; FORCE_DESKTOP=1 to overwrite)
	@if [ "$$(uname -s)" = "Linux" ]; then \
		mkdir -p "$$HOME/.local/share/icons/hicolor/32x32/apps" "$$HOME/.local/share/icons/hicolor/64x64/apps" "$$HOME/.local/share/icons/hicolor/128x128/apps" "$$HOME/.local/share/icons/hicolor/256x256/apps" "$$HOME/.local/share/icons/hicolor/512x512/apps" "$$HOME/.local/share/applications"; \
		cp $(RUST_DIR)/icons/32x32.png "$$HOME/.local/share/icons/hicolor/32x32/apps/fulcrum.png" 2>/dev/null || true; \
		cp $(RUST_DIR)/icons/64x64.png "$$HOME/.local/share/icons/hicolor/64x64/apps/fulcrum.png" 2>/dev/null || true; \
		cp $(RUST_DIR)/icons/128x128.png "$$HOME/.local/share/icons/hicolor/128x128/apps/fulcrum.png" 2>/dev/null || true; \
		cp $(RUST_DIR)/icons/128x128@2x.png "$$HOME/.local/share/icons/hicolor/256x256/apps/fulcrum.png" 2>/dev/null || true; \
		cp $(RUST_DIR)/icons/icon.png "$$HOME/.local/share/icons/hicolor/512x512/apps/fulcrum.png" 2>/dev/null || true; \
		rm -f "$$HOME/.local/share/icons/hicolor/icon-theme.cache"; \
		desktop="$$HOME/.local/share/applications/fulcrum.desktop"; \
		if [ -e "$$desktop" ] && [ -z "$(FORCE_DESKTOP)" ] && [ -z "$(DESKTOP_EXEC)" ]; then \
			echo "  desktop entry exists, keeping $$desktop (pass FORCE_DESKTOP=1 to overwrite)"; \
		else \
			exec="$(DESKTOP_EXEC)"; \
			if [ -z "$$exec" ]; then \
				if [ -x "$(APPIMAGE)" ]; then exec="$(APPIMAGE) %U"; else exec="fulcrum %U"; fi; \
			fi; \
			icon="$$HOME/$(HICOLOR_ICON_REL)"; \
			echo "  desktop Exec= $$exec"; \
			echo "  desktop Icon= $$icon"; \
			printf '[Desktop Entry]\nName=Fulcrum\nComment=Fulcrum — an agentic email client\nExec=%s\nTerminal=false\nType=Application\nIcon=%s\nCategories=Office;\nStartupWMClass=fulcrum\n' "$$exec" "$$icon" > "$$desktop"; \
			update-desktop-database "$$HOME/.local/share/applications" 2>/dev/null || true; \
		fi; \
	fi

.PHONY: setup
setup: install-desktop ## Install JS dependencies (one-time; system deps are manual)
	$(PNPM) install

# Dev-only Tauri config overlay (`make dev`):
# - `productName`: sets the app name to `FulcrumDev` (macOS menu bar,
#   native window title via `sync_main_window_title` in `src-tauri/src/lib.rs`,
#   and GTK application name on Linux).
# - `identifier` + `app.enableGTKAppId`: on Linux/Wayland, gives the dev
#   process its own app id (`codes.fulcrum.desktop.dev`) distinct from
#   `fulcrum.desktop`, so GNOME separates `FulcrumDev` from an installed
#   production `Fulcrum` AppImage in Alt-Tab, the dash, and the top bar.
# - `app.windows` is deliberately omitted: RFC 7396 JSON merge replaces arrays
#   wholesale (which would drop `decorations`, `transparent`, etc.); Rust syncs
#   the `"main"` window title from `productName` at startup instead.
DEV_APP_ID    := codes.fulcrum.desktop.dev
DEV_TAURI_CFG := {"productName":"FulcrumDev","identifier":"$(DEV_APP_ID)","app":{"enableGTKAppId":true}}

.PHONY: dev
dev: install-desktop ## Run the app in the Tauri shell as FulcrumDev (Vite HMR + cargo build)
	@if [ "$$(uname -s)" = "Linux" ]; then \
		mkdir -p "$$HOME/.local/share/applications"; \
		icon="$$HOME/$(HICOLOR_ICON_REL)"; \
		printf '[Desktop Entry]\nName=FulcrumDev\nComment=Fulcrum — an agentic email client (Dev)\nExec=true\nTerminal=false\nType=Application\nIcon=%s\nNoDisplay=true\nStartupWMClass=%s\n' "$$icon" "$(DEV_APP_ID)" > "$$HOME/.local/share/applications/$(DEV_APP_ID).desktop"; \
		update-desktop-database "$$HOME/.local/share/applications" 2>/dev/null || true; \
	fi
	$(PNPM) tauri dev --config '$(DEV_TAURI_CFG)'

.PHONY: dev-web
dev-web: ## Vite dev server only (UI in a browser, no Tauri shell)
	$(PNPM) dev

# ── Frontend (repo root) ──────────────────────────────────────────────

.PHONY: build-frontend
build-frontend: ## Type-check (tsc) + build the frontend (vite)
	$(PNPM) build

.PHONY: test-frontend
test-frontend: ## Frontend unit tests (vitest)
	$(PNPM) test

# Bare `node`, NOT `$(PNPM) exec node`. The house style for frontend recipes is
# `$(PNPM)` (`build-frontend`, `test-frontend`) and this is the DELIBERATE exception:
# a dev-only generator importing nothing but node builtins, so routing it through the
# package manager would buy nothing but a version check. Do not treat this recipe as
# the precedent for anything that resolves `node_modules`.
#
# The script builds `dist/` itself (the stylesheet it grades is gitignored, so a fresh
# worktree has none) — hence it is NOT in `check`, which is the fast-fail merge bar and
# must not pay for a build it does not need. Pass `--skip-build` on a re-run; see the
# `PREVIEW_ARGS` note above for how to get a `#` through to the script.
.PHONY: palette-preview
palette-preview: ## Render every Palette reading from the real compiled stylesheet (make palette-preview PREVIEW_ARGS=--serve to serve it)
	node $(PREVIEW_SCRIPT) $(PREVIEW_ARGS)

# ── Rust backend (the workspace at the repo root) ─────────────────────

# No `--manifest-path` anywhere below: the repo root IS the cargo root now (the
# `[workspace]` lives in the root `Cargo.toml`), so `Cargo.lock` and `target/` stay
# in one place. Since T8b/S8b.4-part-3 there is exactly ONE member — `src-tauri`;
# `archimedes-codes-harness-*` is a set of crates.io dependencies (six exact pins), so those
# crates are BUILT as dependencies but are not members and cannot be selected with `-p`.

.PHONY: test-rust
test-rust: ## Rust tests
	$(CARGO) test

.PHONY: lint-rust
lint-rust: ## Rust lint (must be 0 warnings)
	$(CARGO) clippy --all-targets

.PHONY: fmt
fmt: ## Format the Rust code
	$(CARGO) fmt --all

.PHONY: fmt-check
fmt-check: ## Rust format check (the CI gate)
	$(CARGO) fmt --all -- --check

# ── Release ───────────────────────────────────────────────────────────

.PHONY: build
build: ## Release build → target/release/bundle/ (signs the updater artifacts; prompts for the key password; auto NO_STRIP=1 on Fedora)
	$(if $(NO_STRIP),NO_STRIP=$(NO_STRIP) ,)$(PNPM) tauri build

# The local AppImage, deliberately NOT the release path.
#
# tauri.conf.json sets `createUpdaterArtifacts` AND ships an updater pubkey, so
# asking for only the AppImage without a signing key builds it and then aborts
# (tauri-cli 2.11.4, measured):
#
#     Finished 1 bundle at: .../bundle/appimage/Fulcrum_0.21.0_amd64.AppImage
#     Error A public key has been found, but no private key. Make sure to set
#           `TAURI_SIGNING_PRIVATE_KEY` environment variable.
#
# i.e. the artifact IS written but the command exits 1, which would leave this
# recipe looking broken on every run. The `--config` overlay turns updater
# artifacts off for THIS invocation only: nothing in the shipped config moves,
# `make build` stays the signed release path, and an unsigned bundle you run
# locally is the point here. (`--no-sign` also exits 0, but it keeps the
# updater-artifact code path alive for a payload nobody publishes from here.)
# See README → Releasing for `pnpm tauri build --no-sign`, the other unsigned build.
.PHONY: appimage
appimage: ## Build ONLY the AppImage → target/release/bundle/appimage/ (unsigned, no updater artifacts)
	$(if $(NO_STRIP),NO_STRIP=$(NO_STRIP) ,)$(PNPM) tauri build --bundles appimage --config '{"bundle":{"createUpdaterArtifacts":false}}'

# Installs the freshly bundled AppImage the way this machine consumes it.
# `install -m 0755` is also the chmod +x — an AppImage that is not executable
# cannot be mounted — and it replaces the destination with a fresh file instead
# of truncating it in place, which matters while the previous copy is mounted.
#
# The icons, the desktop entry, the update-desktop-database refresh and the
# removal of the stale icon index are `install-desktop`'s job, so they are
# delegated here rather than duplicated. The recursive $(MAKE) sits on a line of
# its own because make EXECUTES any recipe line that mentions $(MAKE) even under
# `-n` (the sub-plan is what gets printed): folded into the shell block above it
# would install for real during a dry run — and as a plain prerequisite, `make -j`
# could run the two in either order.
.PHONY: install-appimage
install-appimage: appimage ## Build the AppImage and install it to ~/AppImages + point the desktop entry at it (Linux only)
	@newest="$$(ls -t $(APPIMAGE_DIST)/*.AppImage 2>/dev/null | head -n1)"; \
	if [ ! -f "$$newest" ]; then \
		echo "No .AppImage in $(APPIMAGE_DIST)/ — 'make appimage' produced nothing to install."; exit 1; \
	fi; \
	mkdir -p $$(dirname "$(APPIMAGE)"); \
	install -m 0755 "$$newest" "$(APPIMAGE)"; \
	echo "Installed AppImage: $$newest -> $(APPIMAGE)"
	@$(MAKE) --no-print-directory install-desktop DESKTOP_EXEC='$(APPIMAGE) %U'
# The `.AppImage` FILE's icon in the file manager is a separate mechanism from
# the desktop entry: Nautilus keeps a per-file override for
# `metadata::custom-icon-file-uri` and draws THAT instead of the type's icon, and
# no `.desktop` can supply it — hence a step of its own here rather than a bigger
# entry. Measured here, GIO keeps this metadata in the per-user store
# `~/.local/share/gvfs-metadata/` rather than as an xattr on the file (on a
# filesystem that takes xattrs it writes `user.metadata::*` there instead), so
# read it back with the SAME HOME that wrote it: `gio info $(APPIMAGE)`. Either
# way it is machine-local — it does not travel with the AppImage — which is fine,
# it describes this install, not the artifact. Both guards are load-bearing:
# `command -v gio` for a box without GIO, and `|| true` for one where GIO refuses
# metadata at that path (measured: tmpfs, and this box's /var/tmp, both exit 1);
# an icon on a file-manager row must never fail an install. The `.desktop` above
# still owns the app's identity (grid, dash, alt-tab, notification attribution);
# this only decorates the file.
	@icon="$$HOME/$(HICOLOR_ICON_REL)"; \
	if command -v gio >/dev/null 2>&1; then \
		gio set "$(APPIMAGE)" metadata::custom-icon-file-uri "file://$$icon" >/dev/null 2>&1 || true; \
		echo "  AppImage file icon= $$icon (Nautilus metadata; check with gio info)"; \
	fi
	@echo "Run it:             $(APPIMAGE)"; \
	echo "NVIDIA: if it dies on startup, run 'WEBKIT_DISABLE_DMABUF_RENDERER=1 $(APPIMAGE)' (see README)"

# The verb people type first. `install-appimage` owns the whole procedure —
# build, copy to $(APPIMAGE), re-run `install-desktop` — so this is a name and
# nothing else: a second recipe here would be a second implementation, free to
# drift. Linux-only for the reason its prerequisite is: the artifact is an
# AppImage and the icons and the entry land in ~/.local/share, so there is
# genuinely nothing to do on macOS or Windows.
#
# The platform check is raised while the Makefile is READ, keyed on
# MAKECMDGOALS, rather than from a recipe line, for two reasons: a recipe runs
# AFTER its prerequisites, so guarding there would let `make install` on macOS
# pay for a full release build before it complained; and a recipe line is never
# executed under `-n`, so a dry run would report success on a platform where
# there is nothing to install. Gating on MAKECMDGOALS is what keeps the refusal
# tied to asking for `install` — an unconditional or prerequisite-position
# $(error) is evaluated when the file is read and would break every other goal.
# Cost of refusing only for `install`: `make install-appimage` stays reachable
# off Linux and fails in someone else's voice — tauri on the bundle step, or the
# "produced nothing to install" line above — neither of which says "wrong OS".
# Guarding it too would state the same rule in two places to keep in sync.
ifeq ($(IS_LINUX),)
ifneq ($(filter install,$(MAKECMDGOALS)),)
$(error install: needs Linux — this path installs an AppImage to $(APPIMAGE) plus an entry in ~/.local/share/applications; elsewhere run 'make build' and use the bundle under target/release/bundle/)
endif
endif

.PHONY: install
install: install-appimage ## Install on this machine — builds the AppImage first, then installs it + the desktop entry (Linux only)

.PHONY: clean
clean: ## Remove build artifacts (cargo target + dist)
	$(CARGO) clean
	rm -rf dist

# ── Aggregates ────────────────────────────────────────────────────────

.PHONY: test
test: test-frontend test-rust ## All unit tests (both roots)

.PHONY: check
check: ## Full AGENTS.md validation bar (the merge gate) — sequential, fast-fail
	$(CARGO) fmt --all -- --check
	$(CARGO) clippy --all-targets
	$(CARGO) test
	$(PNPM) build
	$(PNPM) test

# ── Help ──────────────────────────────────────────────────────────────

.PHONY: help
help: ## Show this help
	@grep -E '^[a-zA-Z_-]+:.*?## .*$$' $(MAKEFILE_LIST) \
		| awk 'BEGIN {FS = ":.*?## "}; {printf "  \033[36m%-17s\033[0m %s\n", $$1, $$2}'
