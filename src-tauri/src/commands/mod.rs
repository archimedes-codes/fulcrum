// The launch-at-login decisions (card #106): the argv marker, the pure
// hide/reveal predicates and the three `AppHandle`-taking functions that act on
// their answers. Alphabetical, below `attention`: the two names share `a`, and
// index 1 decides — `u` (0x75) is above `t` (0x74), so `autostart_launch` sorts
// AFTER `attention`. Same reasoning the `chat`/`clipboard` comment below applies.
pub mod acp;
pub mod agents;
pub mod attention;
pub mod autostart_launch;
pub mod clipboard;
pub mod files;
pub mod git;
pub mod history;
pub mod key_focus;
pub mod mail;
pub mod open;
pub mod scratchpad;
// The desktop-owned Search-provider key (ADR 0121): the read/write pair the Settings
// row uses. Alphabetical, between `open` and `sessions`.
pub mod search_providers;
pub mod sessions;
pub mod settings;
pub mod skill_remotes;
pub mod skills;
// The system-tray icon (left-click-restore on all three platforms). Alphabetical:
// `tasks` (`s`) sorts before `tray` (`r`).
pub mod tray;
pub mod update;
pub mod update_progress;
pub mod update_release_notes;
pub mod window_state;

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub version: String,
    pub platform: String,
}

#[tauri::command]
pub fn app_info() -> AppInfo {
    AppInfo {
        version: env!("CARGO_PKG_VERSION").to_string(),
        platform: std::env::consts::OS.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_info_reports_crate_version_and_platform() {
        let info = app_info();
        assert_eq!(info.version, env!("CARGO_PKG_VERSION"));
        assert!(!info.platform.is_empty());
    }
}
