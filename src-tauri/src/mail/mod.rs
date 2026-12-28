//! Provider-agnostic email domain types, error vocabulary, and provider seam.

pub mod ai_actions;
pub mod auth;
mod blobs;
pub mod classify;
pub mod compose_ai;
pub mod db;
pub mod drafts;
pub mod error;
mod fulcrum_sessions;
pub mod jmap;
mod local_mutate;
pub mod provider;
pub mod quoted;
pub mod sanitize;
pub mod service;
pub mod smart_views;
pub mod smart_views_ai;
pub mod snooze;
pub mod sync;
#[cfg(test)]
mod tests;
pub mod types;
pub mod voice;
pub mod workspace;

pub use error::MailError;
pub use provider::{ChangeSignal, MailProvider, SyncChangesOutcome, SyncDelta};
pub use service::MailService;
pub use types::*;
