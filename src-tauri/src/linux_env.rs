//! Linux-only compatibility env vars, driven by Settings (`linux` block).
//!
//! GTK and WebKitGTK read `GDK_BACKEND` / `WEBKIT_*` ONCE, while Tauri builds the
//! app, so they must be in the process env before `tauri::Builder` runs. This is
//! why the saved choice is read straight off `settings.json` at the very top of
//! `run()` (single-threaded, before any GTK call) rather than through the managed
//! settings store, which does not exist yet. A change needs a restart.
//!
//! RULES, each of which is an escape hatch rather than a nicety:
//! * A variable ALREADY in the environment always wins — a shell launch with
//!   `WEBKIT_DISABLE_DMABUF_RENDERER=0` (or `GDK_BACKEND=wayland`) overrides the
//!   saved setting, so a toggle that breaks startup can be undone from a terminal.
//! * The two DMABUF variables are never both set: WebKit checks `DISABLE` first
//!   and returns before reading `FORCE_SHM` (README → Linux Rendering), so the
//!   settings expose ONE renderer choice and `shm` yields to an inherited `DISABLE`.
//! * A missing, unreadable or malformed file applies nothing — startup is never
//!   blocked by it.
//!
//! KNOWN LIMIT: the vars stay in this process's env, so Worker children (and
//! shell tools) inherit them. `GDK_BACKEND=x11` therefore also reaches GUI
//! programs a session launches; the scrub that strips AppImage vars lives in the
//! engine crate and is not extended here.

use std::sync::OnceLock;

use crate::config::LinuxSettings;

/// Env var names that [`apply_saved`] actually exported at startup (never any
/// pre-existing user shell overrides). Read by `commands/update.rs` on in-app
/// relaunch so reverting a Linux compat toggle in Settings takes effect cleanly.
static APPLIED_VARS: OnceLock<Vec<&'static str>> = OnceLock::new();

/// Env var names [`apply_saved`] set on this process, or `&[]` if none were set.
pub fn applied_vars() -> &'static [&'static str] {
    APPLIED_VARS.get().map(Vec::as_slice).unwrap_or(&[])
}

#[cfg_attr(not(any(target_os = "linux", test)), allow(dead_code))]
fn record_applied(slot: &OnceLock<Vec<&'static str>>, planned: &[(&'static str, &'static str)]) {
    let names = planned.iter().map(|(name, _)| *name).collect();
    let _ = slot.set(names);
}

/// The env vars to set, as `(name, value)`. PURE: `is_set` is the environment
/// probe, so every rule above is testable without touching the real env.
pub fn plan(
    settings: &LinuxSettings,
    is_set: &dyn Fn(&str) -> bool,
) -> Vec<(&'static str, &'static str)> {
    let mut out = Vec::new();
    let mut want = |name: &'static str, value: &'static str| {
        if !is_set(name) {
            out.push((name, value));
        }
    };
    if settings.display_backend == "x11" {
        want("GDK_BACKEND", "x11");
    }
    match settings.webkit_renderer.as_str() {
        "shm" => {
            if !is_set("WEBKIT_DISABLE_DMABUF_RENDERER") {
                want("WEBKIT_DMABUF_RENDERER_FORCE_SHM", "1");
            }
        }
        "disable-dmabuf" => want("WEBKIT_DISABLE_DMABUF_RENDERER", "1"),
        _ => {}
    }
    if settings.disable_compositing {
        want("WEBKIT_DISABLE_COMPOSITING_MODE", "1");
    }
    out
}

/// Read the saved `linux` block and export what [`plan`] says. Call once, first
/// thing in `run()`, before any other thread exists.
#[cfg(target_os = "linux")]
pub fn apply_saved() {
    #[derive(serde::Deserialize)]
    struct Doc {
        #[serde(default)]
        linux: LinuxSettings,
    }
    let Some(dir) = dirs::config_dir() else {
        return;
    };
    let Ok(raw) = std::fs::read_to_string(dir.join("fulcrum").join("settings.json")) else {
        return;
    };
    let Ok(doc) = serde_json::from_str::<Doc>(&raw) else {
        return;
    };
    let planned = plan(&doc.linux, &|k| std::env::var_os(k).is_some());
    for &(name, value) in &planned {
        std::env::set_var(name, value);
    }
    record_applied(&APPLIED_VARS, &planned);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn linux(display: &str, renderer: &str, compositing: bool) -> LinuxSettings {
        LinuxSettings {
            display_backend: display.to_string(),
            webkit_renderer: renderer.to_string(),
            disable_compositing: compositing,
        }
    }

    fn none_set(_: &str) -> bool {
        false
    }

    #[test]
    fn defaults_set_nothing() {
        assert!(plan(&LinuxSettings::default(), &none_set).is_empty());
    }

    #[test]
    fn x11_sets_gdk_backend() {
        assert_eq!(
            plan(&linux("x11", "default", false), &none_set),
            vec![("GDK_BACKEND", "x11")]
        );
    }

    #[test]
    fn each_renderer_choice_sets_exactly_one_dmabuf_var() {
        assert_eq!(
            plan(&linux("auto", "shm", false), &none_set),
            vec![("WEBKIT_DMABUF_RENDERER_FORCE_SHM", "1")]
        );
        assert_eq!(
            plan(&linux("auto", "disable-dmabuf", false), &none_set),
            vec![("WEBKIT_DISABLE_DMABUF_RENDERER", "1")]
        );
    }

    #[test]
    fn compositing_switch_is_independent() {
        assert_eq!(
            plan(&linux("x11", "shm", true), &none_set),
            vec![
                ("GDK_BACKEND", "x11"),
                ("WEBKIT_DMABUF_RENDERER_FORCE_SHM", "1"),
                ("WEBKIT_DISABLE_COMPOSITING_MODE", "1"),
            ]
        );
    }

    #[test]
    fn an_inherited_variable_beats_the_saved_setting() {
        let set = |k: &str| k == "GDK_BACKEND";
        assert!(plan(&linux("x11", "default", false), &set).is_empty());
    }

    #[test]
    fn shm_yields_to_an_inherited_disable() {
        // DISABLE makes FORCE_SHM dead code in WebKit, so never add it on top.
        let set = |k: &str| k == "WEBKIT_DISABLE_DMABUF_RENDERER";
        assert!(plan(&linux("auto", "shm", false), &set).is_empty());
    }

    #[test]
    fn unrecognised_values_mean_the_default() {
        assert!(plan(&linux("X11", "bogus", false), &none_set).is_empty());
    }

    #[test]
    fn record_applied_captures_only_app_set_var_names_not_user_overrides() {
        let slot: OnceLock<Vec<&'static str>> = OnceLock::new();
        let set = |k: &str| k == "GDK_BACKEND";
        let planned = plan(&linux("x11", "shm", true), &set);
        record_applied(&slot, &planned);
        assert_eq!(
            slot.get().map(Vec::as_slice).unwrap_or(&[]),
            &[
                "WEBKIT_DMABUF_RENDERER_FORCE_SHM",
                "WEBKIT_DISABLE_COMPOSITING_MODE",
            ]
        );
    }
}
