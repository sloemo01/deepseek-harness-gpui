//! Rust migration crate for `packages/session/session-persistence`.
//!
//! Provides backend-shared persistence traits, errors, revision tokens, and
//! validation contracts outside generated `units`.

pub mod units;

pub mod contract;
pub mod errors;
pub mod runtime;
pub mod traits;

/// Run `work`, which keeps a CPU busy for the length of a Session log, without
/// holding up the other tasks of this runtime thread: on a multi-thread
/// runtime they move to another thread meanwhile. The desktop runs its whole
/// backend on two threads, so two long logs would otherwise stop everything.
pub fn off_worker<T>(work: impl FnOnce() -> T) -> T {
    use dsh_prelude::tokio::{runtime, task};
    match runtime::Handle::try_current() {
        Ok(handle) if handle.runtime_flavor() == runtime::RuntimeFlavor::MultiThread => {
            task::block_in_place(work)
        }
        _ => work(),
    }
}

pub use contract::{
    assert_contiguous, assert_stored_id, assert_version, validate_create_header,
    validate_stored_events,
};
pub use errors::{SessionLocation, SessionPersistenceError, session_format_version_refusal};
pub use runtime::{
    SessionPersistenceRuntime, SessionPersistenceRuntimeError, SessionPersistenceService,
};
pub use traits::{
    ClosedLog, ParentForkSource, SessionAccess, SessionFormatStatus, SessionHandle, SessionHandleReadResult,
    SessionInspection, SessionPersistence, SessionPersistenceCreateOptions,
    SessionPersistenceRevision, SessionPersistenceSnapshot,
};

#[cfg(test)]
mod tests {
    use super::off_worker;
    use dsh_prelude::tokio;
    use std::{sync::mpsc, time::Duration};

    #[test]
    fn off_worker_lets_the_other_tasks_of_its_thread_run() {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .build()
            .unwrap();
        let (sender, receiver) = mpsc::channel();
        let answered = runtime.block_on(async {
            let long = tokio::spawn(async move {
                tokio::spawn(async move { sender.send(()).unwrap() });
                off_worker(|| receiver.recv_timeout(Duration::from_secs(10)).is_ok())
            });
            long.await.unwrap()
        });
        assert!(answered);
    }

    #[tokio::test]
    async fn off_worker_runs_on_a_single_thread_runtime() {
        assert_eq!(off_worker(|| 7), 7);
    }
}
