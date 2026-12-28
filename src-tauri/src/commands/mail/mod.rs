//! Mail IPC commands, split by subject so every file stays compact across all
//! three Mail Mode phases.
//!
//! Deliberately NO `pub use` of `#[tauri::command]` functions here: Tauri 2
//! emits hidden `__cmd__<name>` macros in the defining submodule, so `lib.rs`
//! registers full paths (`commands::mail::accounts::<fn>`,
//! `commands::mail::messages::<fn>`).

pub mod accounts;
pub mod ai;
pub mod compose_ai;
pub mod messages;
pub mod smart_views;
pub mod snooze;

#[cfg(test)]
mod tests;
