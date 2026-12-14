//! The crate's seams to the desktop: persistence (`FulcrumPersistence`,
//! `StoreError` re-exported from `fulcrum-harness-core`) and subagent dispatch
//! (`Dispatcher`).

pub use fulcrum_harness_core::seams::{FulcrumPersistence, StoreError};

use crate::subagent_types::SubagentOutcome;
use crate::worker_types::SubagentDispatchWire;

/// The crate's subagent-dispatch seam (plan Step E.2, edge E2).
pub trait Dispatcher: Send + Sync {
    /// Dispatch a child subagent whose outcome resolves `outcome` (a oneshot),
    /// targeting the pre-minted `child_session_id`.
    fn dispatch_subagent_to(
        &self,
        parent_session_id: &str,
        wire: SubagentDispatchWire,
        child_session_id: String,
        outcome: tokio::sync::oneshot::Sender<SubagentOutcome>,
    );

    /// Cancel the dispatch for a child session id. Idempotent.
    fn cancel_subagent(&self, child_session_id: &str);
}
