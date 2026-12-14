//! Provider-agnostic email domain types, error vocabulary, and provider seam.

pub mod ai_actions;
mod archimedes_sessions;
pub mod auth;
mod blobs;
pub mod classify;
pub mod db;
pub mod drafts;
pub mod error;
pub mod jmap;
pub mod provider;
pub mod sanitize;
pub mod service;
pub mod sync;
#[cfg(test)]
mod tests;
pub mod types;
pub mod workspace;

pub use error::MailError;
pub use provider::{ChangeSignal, MailProvider, SyncChangesOutcome, SyncDelta};
pub use service::MailService;
pub use types::*;
