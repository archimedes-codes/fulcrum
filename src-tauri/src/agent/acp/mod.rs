//! External Agent Client Protocol (ACP) harness client.
//!
//! Supervises external ACP-speaking agent binaries (e.g. `agy acp`) over
//! newline-delimited JSON-RPC 2.0 on stdio, allowing Fulcrum to drive
//! external harnesses through the same unified model picker and UI contract as
//! the native `archimedes-codes-harness-worker` crate's worker.

pub mod client;
pub mod discovery;
pub mod handoff;
pub mod manager;
pub mod protocol;
pub mod translate;
pub mod usage;
