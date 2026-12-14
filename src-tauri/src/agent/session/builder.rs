//! Builder for constructing [`SessionManager`] and [`WorkerManager`] pairs
//! via [`Arc::new_cyclic`] to break strong reference cycles.

use std::path::PathBuf;
use std::sync::Arc;

use crate::agent::events::EventSink;
use crate::agent::harness::ModelCatalog;
use crate::agent::persist::TranscriptPersister;
use crate::agent::worker::client::WorkerInboundEvent;
use crate::agent::worker::manager::{
    WorkerFactory, WorkerHooks, WorkerManager, DEFAULT_SUBAGENT_DEAD_BOUND,
};
use crate::mail::MailService;
use crate::storage::Db;

use super::SessionManager;

/// `WorkerHooks` implementation bridging `WorkerManager` callbacks
/// to `SessionManager` via a `Weak<SessionManager>` reference.
struct SessionWorkerHooks {
    manager: std::sync::Weak<SessionManager>,
}

impl WorkerHooks for SessionWorkerHooks {
    fn on_event(&self, session_id: &str, is_subagent: bool, evt: WorkerInboundEvent) {
        if let Some(sm) = self.manager.upgrade() {
            sm.on_worker_event(session_id, is_subagent, evt);
        } else {
            crate::agent::debuglog::log("SessionWorkerHooks::on_event: SessionManager dropped");
        }
    }

    fn on_crash(&self, session_id: &str, code: Option<i32>, pid: Option<u32>) {
        if let Some(sm) = self.manager.upgrade() {
            sm.on_worker_crash(session_id, code, pid);
        } else {
            crate::agent::debuglog::log("SessionWorkerHooks::on_crash: SessionManager dropped");
        }
    }

    fn sink_for(&self, parent_session_id: &str) -> Option<Arc<dyn EventSink>> {
        let sm = self.manager.upgrade()?;
        sm.sink_for_subagent(parent_session_id)
    }

    fn register_child_cwd(&self, session_id: &str, cwd: &str) {
        if let Some(sm) = self.manager.upgrade() {
            sm.register_child_cwd(session_id, cwd);
        }
    }
}

/// A builder for constructing [`SessionManager`] and [`WorkerManager`] pairs
/// via [`Arc::new_cyclic`] to break strong reference cycles.
pub struct SessionManagerBuilder {
    config_dir: PathBuf,
    db: Arc<Db>,
    catalog: ModelCatalog,
    sink: Arc<dyn EventSink>,
    crash_log_dir: Option<PathBuf>,
    /// The Worker's diagnostics directory (the app data dir — the SAME value
    /// `crash_log_dir` gets in production, for the reason the manager's field
    /// documents). Mirror of `crash_log_dir`'s shape, deliberately a SEPARATE
    /// field: two owners, two reasons, one directory.
    diagnostics_dir: Option<PathBuf>,
    subagent_manager: Option<Arc<crate::agent::subagent::SubagentSessionManager>>,
    app_handle: Option<tauri::AppHandle>,
    worker_factory: Option<Arc<dyn WorkerFactory>>,
    dead_bound: std::time::Duration,
    persister: Arc<TranscriptPersister>,
    /// The batching decorator `persister` wraps (#155, Task 3). `None` when the
    /// caller supplied a persister built straight on the `Db` (the test call
    /// sites in `tests/mod.rs` and `tests/worker_e2e.rs` do exactly that) — and
    /// then there is no buffer, so every flush point is a no-op.
    batched: Option<Arc<crate::storage::BatchingPersistence>>,
    /// The desktop's `MailService` facade for Supervisor-side mail host tools.
    mail_service: Option<Arc<MailService>>,
}

impl SessionManagerBuilder {
    pub fn new(
        config_dir: PathBuf,
        db: Arc<Db>,
        sink: Arc<dyn EventSink>,
        persister: Arc<TranscriptPersister>,
    ) -> Self {
        Self {
            config_dir,
            db,
            catalog: ModelCatalog::default(),
            sink,
            crash_log_dir: None,
            diagnostics_dir: None,
            subagent_manager: None,
            app_handle: None,
            worker_factory: None,
            dead_bound: DEFAULT_SUBAGENT_DEAD_BOUND,
            persister,
            batched: None,
            mail_service: None,
        }
    }

    /// Hand the builder the decorator that `persister` wraps (#155, Task 3).
    ///
    /// REQUIRED for batching to be reachable at all on this path: `attach_db`
    /// deliberately does NOT build a second decorator when a persister is
    /// already installed (a second buffer nobody writes to would be flushed by
    /// every flush point while the real one filled up and was never drained), so
    /// a caller that wraps the `Db` itself must hand over the handle. `lib.rs`
    /// does; the persister-shaped test call sites do not, and get the unbatched
    /// behaviour they were written against.
    pub fn with_batched(mut self, batched: Arc<crate::storage::BatchingPersistence>) -> Self {
        self.batched = Some(batched);
        self
    }

    pub fn with_crash_log_dir(mut self, dir: PathBuf) -> Self {
        self.crash_log_dir = Some(dir);
        self
    }

    /// The Worker's diagnostics directory (see the field). `lib.rs` passes the
    /// SAME `app_data_dir` it passes to `with_crash_log_dir`, and that
    /// sameness is what the tests pin.
    pub fn with_diagnostics_dir(mut self, dir: PathBuf) -> Self {
        self.diagnostics_dir = Some(dir);
        self
    }

    pub fn with_subagent_manager(
        mut self,
        subagent: Arc<crate::agent::subagent::SubagentSessionManager>,
    ) -> Self {
        self.subagent_manager = Some(subagent);
        self
    }

    pub fn with_app_handle(mut self, app_handle: tauri::AppHandle) -> Self {
        self.app_handle = Some(app_handle);
        self
    }

    pub fn with_worker_factory(mut self, factory: Arc<dyn WorkerFactory>) -> Self {
        self.worker_factory = Some(factory);
        self
    }

    pub fn with_dead_bound(mut self, bound: std::time::Duration) -> Self {
        self.dead_bound = bound;
        self
    }

    pub fn with_dead_bound_secs(mut self, secs: u64) -> Self {
        self.dead_bound = std::time::Duration::from_secs(secs);
        self
    }

    /// Wire the desktop's [`MailService`] so Supervisor-side mail host tools can
    /// read `mail.db` and invoke active mail providers.
    pub fn with_mail_service(mut self, mail: Arc<MailService>) -> Self {
        self.mail_service = Some(mail);
        self
    }

    pub fn build(self) -> (Arc<SessionManager>, Arc<WorkerManager>) {
        let factory = self
            .worker_factory
            .unwrap_or_else(|| Arc::new(crate::ProductionWorkerFactory));

        let mut wm_holder = None;

        let manager = Arc::new_cyclic(|weak_sm| {
            let hooks = Arc::new(SessionWorkerHooks {
                manager: weak_sm.clone(),
            });

            let wm = Arc::new(
                WorkerManager::with_hooks(factory, hooks).with_dead_bound(self.dead_bound),
            );

            let mut sm = SessionManager::new(self.config_dir);
            if let Some(batched) = self.batched {
                let _ = sm.batched.set(batched);
            }
            let _ = sm.persister.set(self.persister);
            sm.attach_db(self.db);
            sm.set_catalog(self.catalog);
            sm.set_sink(self.sink);

            if let Some(subagent) = self.subagent_manager {
                sm.set_subagent_manager(subagent);
            }
            if let Some(app_handle) = self.app_handle {
                sm.attach_app_handle(app_handle);
            }
            if let Some(dir) = self.crash_log_dir {
                sm.set_crash_log_dir(dir);
            }
            if let Some(dir) = self.diagnostics_dir {
                sm.set_diagnostics_dir(dir);
            }
            if let Some(mail) = self.mail_service {
                let _ = sm.mail_service.set(mail);
            }

            let _ = sm.worker_manager.set(wm.clone());
            if let Some(m) = sm.subagent_manager.get() {
                m.set_dispatcher(wm.clone());
            }

            wm_holder = Some(wm);
            sm
        });

        let wm = wm_holder.expect("WorkerManager was constructed inside cyclic closure");
        (manager, wm)
    }
}
